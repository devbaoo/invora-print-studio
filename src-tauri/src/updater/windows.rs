//! In-process Windows handoff. No script, helper executable, CLI copy mode or elevation.
use sha2::{Digest, Sha256};
use std::{
    ffi::OsStr,
    fs::{self, File, OpenOptions},
    io,
    os::windows::{
        ffi::OsStrExt,
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};
use tempfile::TempPath;
use windows_sys::Win32::{
    Foundation::{GetLastError, ERROR_ALREADY_EXISTS, WAIT_OBJECT_0, WAIT_TIMEOUT},
    Storage::FileSystem::{MoveFileW, FILE_SHARE_READ},
    System::Threading::{
        CreateEventW, OpenEventW, SetEvent, WaitForMultipleObjects, WaitForSingleObject,
        EVENT_MODIFY_STATE, SYNCHRONIZATION_SYNCHRONIZE,
    },
};

const SESSION: &str = "INVORA_UPDATE_SESSION";
// A static, path-free marker prevents descendants that inherited the environment
// from being mistaken for an unconfirmed candidate on a later normal start.
const CANDIDATE: &str = "--invora-update-launch";

fn wide(value: &OsStr) -> Vec<u16> {
    value.encode_wide().chain([0]).collect()
}

// No MOVEFILE_REPLACE_EXISTING: never clobber an unexpected target during rollback.
fn move_new(src: &Path, dst: &Path) -> io::Result<()> {
    let (src, dst) = (wide(src.as_os_str()), wide(dst.as_os_str()));
    // SAFETY: both buffers remain valid and NUL-terminated for this call.
    if unsafe { MoveFileW(src.as_ptr(), dst.as_ptr()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn event(token: &str, version: &str, phase: &str, create: bool) -> io::Result<OwnedHandle> {
    let name = wide(OsStr::new(&format!(
        "Local\\Invora.{token}.{version}.{phase}"
    )));
    // SAFETY: the OS owns the named event; each successful call returns one owned handle.
    unsafe {
        let handle = if create {
            CreateEventW(std::ptr::null(), 0, 0, name.as_ptr())
        } else {
            OpenEventW(
                EVENT_MODIFY_STATE | SYNCHRONIZATION_SYNCHRONIZE,
                0,
                name.as_ptr(),
            )
        };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        let owned = OwnedHandle::from_raw_handle(handle);
        if create && GetLastError() == ERROR_ALREADY_EXISTS {
            return Err(io::Error::from(io::ErrorKind::AlreadyExists));
        }
        Ok(owned)
    }
}

/// Only the new process can acknowledge its own compiled version, once the UI has mounted.
pub(super) fn acknowledge(version: &str) -> Option<bool> {
    if std::env::args_os().nth(1).as_deref() != Some(OsStr::new(CANDIDATE)) {
        return None;
    }
    let token = std::env::var(SESSION).ok()?;
    if token.len() != 32 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let (Ok(ready), Ok(commit)) = (
        event(&token, version, "ready", false),
        event(&token, version, "commit", false),
    ) else {
        return Some(false);
    };
    // SAFETY: the owned event handles remain alive for both operations.
    Some(unsafe {
        SetEvent(ready.as_raw_handle()) != 0
            && WaitForSingleObject(commit.as_raw_handle(), 10_000) == WAIT_OBJECT_0
    })
}

fn verify_and_hold(path: &Path, expected: &str) -> io::Result<File> {
    if !fs::symlink_metadata(path)?.file_type().is_file() {
        return Err(io::Error::other("Not a regular executable"));
    }
    let mut file = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(path)?;
    let mut sha = Sha256::new();
    let mut chunk = [0u8; 64 * 1024];
    loop {
        let n = io::Read::read(&mut file, &mut chunk)?;
        if n == 0 {
            break;
        }
        sha.update(&chunk[..n]);
    }
    let actual: String = sha.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if actual != expected {
        return Err(io::Error::other("SHA-256 mismatch"));
    }
    Ok(file)
}

pub(super) fn replace_and_wait(
    dst: &Path,
    staged: TempPath,
    version: &str,
    digest: &str,
    timeout: Duration,
) -> Result<PathBuf, String> {
    if staged.parent() != dst.parent()
        || !fs::symlink_metadata(dst).is_ok_and(|m| m.file_type().is_file())
    {
        return Err("Không thể xác nhận vị trí ứng dụng.".into());
    }
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
    let token = format!("{:032x}", u128::from_le_bytes(bytes));
    let ready = event(&token, version, "ready", true).map_err(|e| e.to_string())?;
    let commit = event(&token, version, "commit", true).map_err(|e| e.to_string())?;
    let backup = dst.with_extension(format!(
        "previous-{}-{}.bak",
        env!("CARGO_PKG_VERSION"),
        &token[..12]
    ));
    let failed = dst.with_extension(format!("failed-{}.tmp", &token[..12]));
    verify_and_hold(&staged, digest).map_err(|e| format!("Tệp cập nhật không hợp lệ: {e}"))?;
    move_new(dst, &backup).map_err(|e| {
        format!("Không thể đổi tên ứng dụng. Đóng các bản khác và kiểm tra quyền ghi: {e}")
    })?;
    let mut moved = false;
    let result = (|| -> Result<(), String> {
        staged
            .persist_noclobber(dst)
            .map_err(|e| format!("Không thể đặt bản mới: {e}"))?;
        moved = true;
        // Hold a deny-write/deny-delete handle across hash verification and launch.
        let _verified = verify_and_hold(dst, digest).map_err(|e| e.to_string())?;
        let child = Command::new(dst)
            .arg(CANDIDATE)
            .env(SESSION, &token)
            .spawn()
            .map_err(|e| format!("Không chạy được bản mới: {e}"))?;
        let handles = [child.as_raw_handle(), ready.as_raw_handle()];
        // SAFETY: process and both events remain owned until the wait completes.
        let signaled = unsafe {
            WaitForMultipleObjects(
                2,
                handles.as_ptr(),
                0,
                timeout.as_millis().min(u32::MAX as u128 - 1) as u32,
            )
        };
        if signaled == WAIT_TIMEOUT {
            return Err(format!("Bản {version} không xác nhận khởi động đúng hạn."));
        }
        if signaled != WAIT_OBJECT_0 + 1 {
            return Err(format!("Bản {version} không khởi động thành công."));
        }
        // SAFETY: commit is a valid owned event and the command never takes a handle from IPC.
        if unsafe { SetEvent(commit.as_raw_handle()) } == 0 {
            return Err(io::Error::last_os_error().to_string());
        }
        Ok(())
    })();
    if let Err(reason) = result {
        let rollback = (|| -> io::Result<()> {
            if moved {
                move_new(dst, &failed)?;
            }
            move_new(&backup, dst)
        })();
        return Err(match rollback {
            Ok(()) => {
                if moved {
                    let _ = fs::remove_file(&failed);
                }
                format!("{reason} Đã khôi phục bản cũ.")
            }
            Err(e) => format!(
                "{reason} Không thể khôi phục tự động ({e}). Bản sao lưu: {}",
                backup.display()
            ),
        });
    }
    Ok(backup)
}
