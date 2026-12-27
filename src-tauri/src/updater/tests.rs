use super::*;
use serde_json::json;
use std::io::Cursor;

fn release() -> serde_json::Value {
    json!({"tag_name":"v1.2.3", "prerelease":false,"draft":false,
      "assets":[{"name":"installer.exe"}, {"name":"invora-print-studio.exe","state":"uploaded",
        "browser_download_url":"https://github.com/devbaoo/invora-print-studio/releases/download/v1.2.3/invora-print-studio.exe",
        "size":13316096, "digest":format!("sha256:{}", "aa".repeat(32))}]})
}

#[test]
fn metadata_only_accepts_official_executable_with_exact_integrity_fields() {
    let dto = release_info(&release()).unwrap();
    assert_eq!(dto.asset_size, Some(13316096));
    assert_eq!(dto.asset_name.as_deref(), Some("invora-print-studio.exe"));
    assert_eq!(dto.sha256, Some("aa".repeat(32)));
    for (field, bad) in [
        ("name", json!("another.exe")),
        ("size", json!(0)),
        ("size", json!(1073741824)),
        ("digest", json!(null)),
        ("digest", json!("sha256:abcd")),
        ("digest", json!(format!("sha256:{}", "zz".repeat(32)))),
        ("state", json!("pending")),
        (
            "browser_download_url",
            json!("https://example.org/invora-print-studio.exe"),
        ),
    ] {
        let mut r = release();
        r["assets"][1][field] = bad;
        assert!(release_info(&r).unwrap().download_url.is_none(), "{field}");
    }
    for bad in ["v1.2.3-alpha", "v1..3", "v1.2.3.4", "../nightly", "v2.1"] {
        let mut r = release();
        r["tag_name"] = json!(bad);
        assert!(release_info(&r).is_err());
    }
    let mut r = release();
    r["draft"] = json!(true);
    assert!(release_info(&r).is_err());
    assert!(trusted_redirect("https://release-assets.githubusercontent.com/github-production-release-asset/123/asset?sig=x"));
    for url in [
        "http://release-assets.githubusercontent.com/x",
        "https://release-assets.githubusercontent.com.evil.invalid/x",
        "https://release-assets.githubusercontent.com@invalid.test/file",
        "https://example.org/file",
    ] {
        assert!(!trusted_redirect(url));
    }
}

#[test]
fn progress_is_streamed_and_invalid_downloads_never_stage() {
    let mut body = vec![7; 300_000];
    body[..2].copy_from_slice(b"MZ");
    let mut artifact = release_info(&release()).unwrap();
    artifact.asset_size = Some(body.len() as u64);
    artifact.sha256 = Some(hex(&Sha256::digest(&body)));
    let mut out = vec![];
    let mut received = vec![];
    transfer(Cursor::new(&body), &mut out, &artifact, |p| {
        received.push(p.downloaded);
        Ok(())
    })
    .unwrap();
    assert_eq!(out, body);
    assert!(received.windows(2).all(|p| p[0] <= p[1]));
    assert!(received.iter().any(|n| *n > 0 && *n < 300000));
    assert_eq!(received.last(), Some(&300000));
    for n in [299999, 300001] {
        let mut b = body.clone();
        b.resize(n, 7);
        assert!(transfer(Cursor::new(b), &mut vec![], &artifact, |_| Ok(())).is_err());
    }
    body[9999] ^= 1;
    assert!(transfer(Cursor::new(body), &mut vec![], &artifact, |_| Ok(())).is_err());
}

#[cfg(windows)]
#[test]
fn bad_launch_and_locked_destinations_do_not_lose_the_original() {
    use std::os::windows::fs::OpenOptionsExt;
    let scratch = tempfile::tempdir().unwrap();
    let dst = scratch.path().join("Invora [thử] copy.exe");
    fs::write(&dst, b"previous").unwrap();
    let payload = b"not executable";
    let staged = || {
        let file = tempfile::NamedTempFile::new_in(scratch.path()).unwrap();
        fs::write(file.path(), payload).unwrap();
        file.into_temp_path()
    };
    let digest = hex(&Sha256::digest(payload));
    let timeout = std::time::Duration::from_secs(1);
    let lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&dst)
        .unwrap();
    assert!(windows::replace_and_wait(&dst, staged(), "1.2.3", &digest, timeout).is_err());
    drop(lock);
    assert_eq!(fs::read(&dst).unwrap(), b"previous");
    assert!(windows::replace_and_wait(&dst, staged(), "1.2.3", &digest, timeout).is_err());
    assert_eq!(fs::read(&dst).unwrap(), b"previous");
    assert!(windows::replace_and_wait(&dst, staged(), "1.2.3", &"0".repeat(64), timeout).is_err());
    assert_eq!(fs::read(&dst).unwrap(), b"previous");
}

#[test]
fn interrupted_receipt_is_scoped_expires_and_cannot_report_false_success() {
    let dir = tempfile::tempdir().unwrap();
    let a = receipt(&dir.path().join("Invora.exe"));
    let b = receipt(&dir.path().join("Invora (1).exe"));
    assert_ne!(a, b);
    let path = dir.path().join(a.file_name().unwrap());
    let now = SystemTime::now();
    assert!(read_failure(&path, now).unwrap().is_none());
    save_failure(&path, "1.2.3", "rollback").unwrap();
    let failure = read_failure(&path, SystemTime::now()).unwrap().unwrap();
    assert!(!failure.ok);
    assert_eq!(failure.message, "rollback");
    assert!(read_failure(&path, SystemTime::now()).unwrap().is_none());
    save_failure(&path, "1.2.3", "obsolete").unwrap();
    assert!(read_failure(&path, now + Duration::from_secs(9 * 86400))
        .unwrap()
        .is_none());
    fs::write(
        &path,
        br#"{"ok":true,"version":"9.9.9","message":"fake","log_path":"other"}"#,
    )
    .unwrap();
    assert!(read_failure(&path, SystemTime::now()).unwrap().is_none());
}

#[test]
fn failed_write_and_disconnected_progress_abort_the_download() {
    let mut info = release_info(&release()).unwrap();
    let mut data = vec![0u8; 1048576];
    data[..2].copy_from_slice(b"MZ");
    info.asset_size = Some(data.len() as u64);
    info.sha256 = Some(hex(&Sha256::digest(&data)));
    assert!(transfer(Cursor::new(&data), &mut [0u8; 1][..], &info, |_| Ok(())).is_err());
    let mut sink = Vec::new();
    assert!(transfer(Cursor::new(&data), &mut sink, &info, |_| Err(
        "closed".into()
    ))
    .is_err());
    assert!(sink.is_empty());
}

#[test]
fn debug_builds_refuse_updates_and_busy_state_is_exclusive() {
    let state = Updater::new();
    if !SUPPORTED {
        assert!(state.destination().is_err());
    }
    let stage = state.pending.try_lock().unwrap();
    assert!(state.pending.try_lock().is_err());
    drop(stage);
    assert!(!state.restarting.swap(true, Ordering::AcqRel));
    assert!(state.restarting.swap(true, Ordering::AcqRel));
}
