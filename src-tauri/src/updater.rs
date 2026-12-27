//! Portable Windows updates. Only an executable from the official stable release
//! can be staged; the renderer never supplies a URL, digest, or filesystem path.
use super::ActionOutcomeDto;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tauri::{ipc::Channel, AppHandle, Manager};

#[cfg(test)]
mod tests;
#[cfg(windows)]
mod windows;

const REPO: &str = "devbaoo/invora-print-studio";
const EXE: &str = "invora-print-studio.exe";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const SUPPORTED: bool = cfg!(all(
    windows,
    not(debug_assertions),
    feature = "custom-protocol"
));
const BUSY: &str = "Đang cập nhật. Hãy chờ thao tác hiện tại kết thúc.";
const STALE: &str = "Bản cập nhật đã thay đổi. Hãy kiểm tra lại.";
const MAX_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Debug, Clone, Serialize)]
pub(crate) struct UpdateInfoDto {
    current_version: String,
    latest_version: String,
    has_update: bool,
    release_url: String,
    download_url: Option<String>,
    asset_name: Option<String>,
    asset_size: Option<u64>,
    sha256: Option<String>,
    release_notes: String,
    published_at: String,
    repo_used: String,
    exe_path: String,
    log_path: String,
    supported: bool,
}

#[derive(Serialize)]
pub(crate) struct UpdateProgress {
    phase: &'static str,
    downloaded: u64,
    total: Option<u64>,
}

#[derive(Deserialize, Serialize)]
pub(crate) struct UpdateResult {
    ok: bool,
    version: String,
    message: String,
    log_path: String,
}

struct Pending {
    path: tempfile::TempPath,
    version: String,
    digest: String,
}

pub(crate) struct Updater {
    // An earlier copy may still be running after a different instance updated this path.
    original: Option<same_file::Handle>,
    pending: Mutex<Option<Pending>>,
    result_read: AtomicBool,
    restarting: AtomicBool,
}

impl Updater {
    pub(crate) fn new() -> Self {
        Self {
            original: std::env::current_exe()
                .ok()
                .and_then(|p| same_file::Handle::from_path(p).ok()),
            pending: Mutex::new(None),
            result_read: AtomicBool::new(false),
            restarting: AtomicBool::new(false),
        }
    }

    fn destination(&self) -> Result<PathBuf, String> {
        if !SUPPORTED {
            return Err("Chỉ bản phát hành Windows hỗ trợ cập nhật tự động.".into());
        }
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let current = same_file::Handle::from_path(&exe).map_err(|e| e.to_string())?;
        if self.original.as_ref() != Some(&current)
            || !fs::symlink_metadata(&exe).is_ok_and(|m| m.file_type().is_file())
        {
            return Err(
                "Tệp ứng dụng đã thay đổi. Mở lại đúng bản Invora trước khi cập nhật.".into(),
            );
        }
        Ok(exe)
    }

    pub(crate) fn restarting(&self) -> bool {
        self.restarting.load(Ordering::Acquire)
    }
}

pub(crate) fn exe_path() -> String {
    std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_default()
}

pub(crate) fn log_path() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("Invora")
        .join("update.log")
}

fn log(message: &str) {
    let file = log_path();
    if let Some(parent) = file.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(file) {
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let _ = writeln!(f, "{time} v{VERSION} {}: {message}", exe_path());
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn receipt(exe: &Path) -> PathBuf {
    let key = Sha256::digest(exe.as_os_str().as_encoded_bytes());
    log_path().with_file_name(format!("update-{}.json", hex(&key)))
}

fn save_failure(path: &Path, version: &str, message: &str) -> Result<(), String> {
    let result = UpdateResult {
        ok: false,
        version: version.into(),
        message: message.into(),
        log_path: log_path().display().to_string(),
    };
    let dir = path.parent().ok_or("Không có thư mục ghi nhật ký.")?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    serde_json::to_writer(&mut tmp, &result).map_err(|e| e.to_string())?;
    tmp.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}

fn version_tuple(v: &str) -> Option<(u64, u64, u64)> {
    let mut parts = v.split('.');
    let tuple = (
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    );
    (v == format!("{}.{}.{}", tuple.0, tuple.1, tuple.2)).then_some(tuple)
}

fn release_info(release: &serde_json::Value) -> Result<UpdateInfoDto, String> {
    let tag = release["tag_name"].as_str().ok_or(STALE)?;
    let version = tag.strip_prefix('v').ok_or(STALE)?;
    let latest = version_tuple(version).ok_or(STALE)?;
    if release["draft"] != false || release["prerelease"] != false {
        return Err(STALE.into());
    }
    let expected = format!("https://github.com/{REPO}/releases/download/{tag}/{EXE}");
    let asset = release["assets"].as_array().and_then(|items| {
        items.iter().find(|a| {
            a["name"] == EXE && a["state"] == "uploaded" && a["browser_download_url"] == expected
        })
    });
    let size = asset
        .and_then(|a| a["size"].as_u64())
        .filter(|n| (102400..=MAX_BYTES).contains(n));
    let digest = asset
        .and_then(|a| a["digest"].as_str()?.strip_prefix("sha256:"))
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(str::to_ascii_lowercase);
    Ok(UpdateInfoDto {
        current_version: VERSION.into(),
        latest_version: version.into(),
        has_update: latest > version_tuple(VERSION).ok_or(STALE)?,
        release_url: format!("https://github.com/{REPO}/releases/tag/{tag}"),
        download_url: (size.is_some() && digest.is_some()).then_some(expected),
        asset_name: asset.map(|_| EXE.into()),
        asset_size: size,
        sha256: digest,
        release_notes: release["body"].as_str().unwrap_or_default().into(),
        published_at: release["published_at"].as_str().unwrap_or_default().into(),
        repo_used: REPO.into(),
        exe_path: exe_path(),
        log_path: log_path().display().to_string(),
        supported: SUPPORTED,
    })
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .user_agent(concat!("invora-print-studio/", env!("CARGO_PKG_VERSION")))
        .redirects(0)
        .timeout(Duration::from_secs(120))
        .build()
}

// Signed GitHub asset links contain credentials in their query. Never log a URL or transport body.
fn http_error(error: ureq::Error) -> String {
    match error {
        ureq::Error::Status(code, _) => format!("GitHub HTTP {code}."),
        ureq::Error::Transport(e) => format!("Không kết nối được với GitHub ({:?}).", e.kind()),
    }
}

fn latest_release() -> Result<UpdateInfoDto, String> {
    let response = agent()
        .get(&format!(
            "https://api.github.com/repos/{REPO}/releases/latest"
        ))
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(http_error)?;
    if response.status() != 200 {
        return Err(STALE.into());
    }
    let release = serde_json::from_reader(response.into_reader().take(2 * 1024 * 1024))
        .map_err(|_| "Phản hồi GitHub không hợp lệ.")?;
    release_info(&release)
}

fn trusted_redirect(url: &str) -> bool {
    url.starts_with("https://release-assets.githubusercontent.com/github-production-release-asset/")
}

fn transfer(
    mut body: impl Read,
    mut dest: impl Write,
    info: &UpdateInfoDto,
    mut send: impl FnMut(UpdateProgress) -> Result<(), String>,
) -> Result<(), String> {
    let expected = info.asset_size.ok_or(STALE)?;
    let progress = |phase, downloaded| UpdateProgress {
        phase,
        downloaded,
        total: Some(expected),
    };
    let mut n = 0;
    let mut notified = 0;
    let mut hash = Sha256::new();
    let mut chunk = [0u8; 64 * 1024];
    let mut signature = Vec::with_capacity(2);
    send(progress("downloading", 0))?;
    loop {
        let len = body
            .read(&mut chunk)
            .map_err(|_| "Tải bị gián đoạn. Vui lòng thử lại.")?;
        if len == 0 {
            break;
        }
        n += len as u64;
        if n > expected {
            return Err("Kích thước tải về vượt quá bản phát hành.".into());
        }
        let bytes = &chunk[..len];
        signature.extend_from_slice(&bytes[..len.min(2 - signature.len())]);
        hash.update(bytes);
        dest.write_all(bytes)
            .map_err(|e| format!("Không ghi được bản cập nhật: {e}"))?;
        if n == expected || n - notified >= 64 * 1024 {
            send(progress("downloading", n))?;
            notified = n;
        }
    }
    send(progress("verifying", n))?;
    if n != expected || signature != b"MZ" || Some(hex(&hash.finalize())) != info.sha256 {
        return Err("Sai kích thước, định dạng hoặc SHA-256. Đã hủy bản tải về.".into());
    }
    Ok(())
}

fn stage(
    updater: &Updater,
    expected: &str,
    channel: &Channel<UpdateProgress>,
) -> Result<ActionOutcomeDto, String> {
    let mut slot = updater.pending.try_lock().map_err(|_| BUSY)?;
    if slot.is_some() || updater.restarting() {
        return Err(BUSY.into());
    }
    let exe = updater.destination()?;
    let send = |p| {
        channel
            .send(p)
            .map_err(|_| "Mất kết nối với giao diện cập nhật.".to_string())
    };
    send(UpdateProgress {
        phase: "checking",
        downloaded: 0,
        total: None,
    })?;
    let info = latest_release()?;
    if !info.has_update || info.latest_version != expected {
        return Err(STALE.into());
    }
    let url = info
        .download_url
        .as_deref()
        .ok_or("Bản phát hành không có tệp Windows và SHA-256 hợp lệ.")?;
    let mut tmp = tempfile::Builder::new()
        .prefix(".invora-")
        .suffix(".part")
        .tempfile_in(exe.parent().ok_or(STALE)?)
        .map_err(|e| {
            format!(
                "Không ghi được bên cạnh ứng dụng. Chuyển Invora sang thư mục có quyền ghi: {e}"
            )
        })?;
    let agent = agent();
    let mut response = agent.get(url).call().map_err(http_error)?;
    if matches!(response.status(), 301 | 302 | 303 | 307 | 308) {
        let location = response
            .header("Location")
            .filter(|s| trusted_redirect(s))
            .ok_or("Địa chỉ tải không thuộc GitHub Releases.")?;
        response = agent.get(location).call().map_err(http_error)?;
    }
    if response.status() != 200 {
        return Err("Không nhận được tệp cập nhật đầy đủ.".into());
    }
    transfer(response.into_reader(), &mut tmp, &info, send)?;
    send(UpdateProgress {
        phase: "preparing",
        downloaded: info.asset_size.unwrap_or_default(),
        total: info.asset_size,
    })?;
    tmp.as_file()
        .sync_all()
        .map_err(|e| format!("Không lưu được bản cập nhật: {e}"))?;
    let pending = Pending {
        path: tmp.into_temp_path(),
        version: info.latest_version,
        digest: info.sha256.ok_or(STALE)?,
    };
    send(UpdateProgress {
        phase: "ready",
        downloaded: info.asset_size.unwrap_or_default(),
        total: info.asset_size,
    })?;
    *slot = Some(pending);
    Ok(ActionOutcomeDto {
        ok: true,
        message: "Đã tải và xác minh.".into(),
        paths: vec![],
    })
}

#[tauri::command]
pub(crate) fn open_update_page() -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
        let url: Vec<_> = format!("https://github.com/{REPO}/releases/latest")
            .encode_utf16()
            .chain([0])
            .collect();
        // SAFETY: fixed HTTPS page, no command or arguments supplied by the webview.
        let status = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                std::ptr::null(),
                url.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        if status as usize > 32 {
            return Ok(());
        }
    }
    Err("Không mở được trình duyệt. Hãy sao chép liên kết tải thủ công.".into())
}

#[tauri::command]
pub(crate) async fn check_for_updates() -> Result<UpdateInfoDto, String> {
    tauri::async_runtime::spawn_blocking(latest_release)
        .await
        .map_err(|_| "Không thể kiểm tra bản cập nhật.")?
}

#[tauri::command]
pub(crate) async fn apply_update(
    app: AppHandle,
    expected_version: String,
    on_progress: Channel<UpdateProgress>,
) -> Result<ActionOutcomeDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let result = stage(&app.state::<Updater>(), &expected_version, &on_progress);
        match &result {
            Ok(_) => log(&format!(
                "Verified v{expected_version}; awaiting confirmation."
            )),
            Err(e) => log(e),
        }
        result
    })
    .await
    .map_err(|_| "Không tải được bản cập nhật.")?
}

#[cfg(windows)]
fn restart(updater: &Updater, expected: &str) -> Result<PathBuf, String> {
    let mut slot = updater.pending.try_lock().map_err(|_| BUSY)?;
    let staged = slot.take().filter(|s| s.version == expected).ok_or(STALE)?;
    let dst = updater.destination()?;
    let path = receipt(&dst);
    let lock_file = path.with_extension("lock");
    fs::create_dir_all(path.parent().ok_or(STALE)?).map_err(|e| e.to_string())?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(lock_file)
        .map_err(|e| e.to_string())?;
    lock.try_lock().map_err(|_| BUSY)?;
    updater.destination()?;
    save_failure(
        &path,
        expected,
        "Lần cập nhật trước bị gián đoạn. Kiểm tra vị trí và phiên bản trước khi thử lại.",
    )?;
    log(&format!("Starting verified v{expected}"));
    let outcome = windows::replace_and_wait(
        &dst,
        staged.path,
        expected,
        &staged.digest,
        Duration::from_secs(45),
    );
    match &outcome {
        Ok(backup) => {
            let _ = fs::remove_file(path);
            log(&format!(
                "Confirmed v{expected}; backup: {}",
                backup.display()
            ));
        }
        Err(e) => {
            let _ = save_failure(&path, expected, e);
        }
    }
    outcome
}

#[tauri::command]
pub(crate) async fn restart_update(
    app: AppHandle,
    expected_version: String,
) -> Result<ActionOutcomeDto, String> {
    #[cfg(not(windows))]
    {
        let _ = (app, expected_version);
        Err("Chỉ hỗ trợ Windows.".into())
    }
    #[cfg(windows)]
    {
        let updater = app.state::<Updater>();
        if updater.restarting.swap(true, Ordering::AcqRel) {
            return Err(BUSY.into());
        }
        let handle = app.clone();
        let result = tauri::async_runtime::spawn_blocking(move || {
            restart(&handle.state::<Updater>(), &expected_version)
        })
        .await
        .unwrap_or_else(|_| Err("Không thể khởi động lại.".into()));
        match result {
            Ok(_) => {
                app.exit(0);
                Ok(ActionOutcomeDto {
                    ok: true,
                    message: "Đã cập nhật.".into(),
                    paths: vec![],
                })
            }
            Err(e) => {
                updater.restarting.store(false, Ordering::Release);
                log(&e);
                Err(e)
            }
        }
    }
}

#[tauri::command]
pub(crate) fn get_update_result(
    app: AppHandle,
    state: tauri::State<'_, Updater>,
) -> Result<Option<UpdateResult>, String> {
    if state.result_read.swap(true, Ordering::AcqRel) {
        return Ok(None);
    }
    #[cfg(windows)]
    if let Some(ok) = windows::acknowledge(VERSION) {
        if !ok {
            // A late or wrong-version child must not present itself as the replacement.
            // Only this unconfirmed child exits; its parent is still running.
            log("Replacement not confirmed. Closing this candidate only.");
            app.exit(1);
            return Ok(None);
        }
        return Ok(Some(UpdateResult {
            ok: true,
            version: VERSION.into(),
            log_path: log_path().display().to_string(),
            message: "Đã cập nhật thành công.".into(),
        }));
    }
    let path = receipt(&std::env::current_exe().map_err(|e| e.to_string())?);
    read_failure(&path, SystemTime::now())
}

fn read_failure(path: &Path, now: SystemTime) -> Result<Option<UpdateResult>, String> {
    let file = match fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let modified = file
        .metadata()
        .and_then(|m| m.modified())
        .map_err(|e| e.to_string())?;
    let expired = now
        .duration_since(modified)
        .is_ok_and(|age| age > Duration::from_secs(7 * 86400));
    let result: Result<UpdateResult, _> = serde_json::from_reader(file.take(16 * 1024));
    let _ = fs::remove_file(path);
    let mut result = result.map_err(|e| e.to_string())?;
    result.log_path = log_path().display().to_string();
    Ok(
        (!result.ok && !expired && version_tuple(&result.version) > version_tuple(VERSION))
            .then_some(result),
    )
}
