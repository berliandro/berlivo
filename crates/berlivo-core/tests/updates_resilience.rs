//! Updater resilience against a local mock GitHub server: transient 5xx and
//! interrupted downloads are retried with backoff, stale staged versions and
//! `.download` temps are swept, failed staging rolls back, and when both the
//! API and Atom feed are rate-limited a fresh cached check result is used.

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use berlivo_core::settings::{UpdateChannel, UpdateSettings};
use berlivo_core::updates::{
    check_cache_path, check_for_update_cached, hex_encode, stage_update, ASSET_APP, ASSET_CLI,
};
use sha2::{Digest, Sha256};
use tiny_http::{Header, Response, Server};

/// Minimal valid PE32+ executable with the given subsystem and extra payload.
fn fake_pe(subsystem: u16, payload: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0u8; 0x100];
    bytes[0..2].copy_from_slice(b"MZ");
    bytes[0x3C..0x40].copy_from_slice(&0x80u32.to_le_bytes());
    bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
    let opt = 0x80 + 24;
    bytes[opt..opt + 2].copy_from_slice(&0x20Bu16.to_le_bytes());
    bytes[opt + 68..opt + 70].copy_from_slice(&subsystem.to_le_bytes());
    bytes.extend_from_slice(payload);
    bytes
}

fn sha256(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex_encode(&hasher.finalize())
}

#[test]
fn updater_retries_rolls_back_and_uses_cache_when_rate_limited() {
    let app_bytes = fake_pe(2, b"RESILIENT-APP-v0.2.0");
    let cli_bytes = fake_pe(3, b"RESILIENT-CLI-v0.2.0");
    let app_hash = sha256(&app_bytes);
    let cli_hash = sha256(&cli_bytes);
    let cli_hash_for_wrong_kind = cli_hash.clone();

    let server = Arc::new(Server::http("127.0.0.1:0").expect("bind mock release server"));
    let port = server.server_addr().to_ip().expect("ip").port();
    let base = format!("http://127.0.0.1:{port}");
    let release_json = serde_json::json!({
        "tag_name": "v0.2.0",
        "name": "Berlivo 0.2.0",
        "body": "Retry test release.",
        "html_url": format!("{base}/release"),
        "published_at": "2026-12-18T05:00:00Z",
        "prerelease": false,
        "assets": [
            {
                "name": ASSET_APP,
                "browser_download_url": format!("{base}/assets/berlivo-app.exe"),
                "size": app_bytes.len(),
                "digest": format!("sha256:{app_hash}")
            },
            {
                "name": ASSET_CLI,
                "browser_download_url": format!("{base}/assets/berlivo.exe"),
                "size": cli_bytes.len(),
                "digest": format!("sha256:{cli_hash}")
            }
        ]
    })
    .to_string();

    // phase 0: API fails twice with 503 then succeeds; app download fails once with 503.
    // phase 1: API rate-limited (403, remaining 0) and Atom feed down (503).
    let phase = Arc::new(AtomicU8::new(0));
    let api_calls = Arc::new(AtomicUsize::new(0));
    let feed_calls = Arc::new(AtomicUsize::new(0));
    let app_calls = Arc::new(AtomicUsize::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    let server_thread = {
        let server = Arc::clone(&server);
        let stop = Arc::clone(&stop);
        let phase = Arc::clone(&phase);
        let api_calls = Arc::clone(&api_calls);
        let feed_calls = Arc::clone(&feed_calls);
        let app_calls = Arc::clone(&app_calls);
        let release_json = release_json.clone();
        let app_asset = app_bytes.clone();
        let cli_asset = cli_bytes.clone();
        std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                let Ok(Some(request)) = server.recv_timeout(Duration::from_millis(50)) else {
                    continue;
                };
                let json_header =
                    Header::from_bytes(&b"Content-Type"[..], &b"application/json"[..])
                        .expect("header");
                let limited =
                    Header::from_bytes(&b"x-ratelimit-remaining"[..], &b"0"[..]).expect("header");
                let response = match request.url() {
                    "/repos/berliandro/berlivo/releases/latest" => match phase
                        .load(Ordering::SeqCst)
                    {
                        0 if api_calls.fetch_add(1, Ordering::SeqCst) < 2 => {
                            Response::from_string("temporarily unavailable").with_status_code(503)
                        }
                        0 => Response::from_string(release_json.clone()).with_header(json_header),
                        _ => Response::from_string("API rate limit exceeded")
                            .with_status_code(403)
                            .with_header(limited),
                    },
                    "/berliandro/berlivo/releases.atom" => {
                        feed_calls.fetch_add(1, Ordering::SeqCst);
                        Response::from_string("unavailable").with_status_code(503)
                    }
                    "/assets/berlivo-app.exe" => {
                        if app_calls.fetch_add(1, Ordering::SeqCst) == 0 {
                            Response::from_string("try again").with_status_code(503)
                        } else {
                            Response::from_data(app_asset.clone())
                        }
                    }
                    "/assets/berlivo.exe" => Response::from_data(cli_asset.clone()),
                    _ => Response::from_string("not found").with_status_code(404),
                };
                let _ = request.respond(response);
            }
        })
    };

    // SAFETY: single-test integration binary; no other test reads these vars.
    unsafe {
        std::env::set_var("BERLIVO_UPDATE_API_BASE", &base);
        std::env::set_var("BERLIVO_UPDATE_WEB_BASE", &base);
        std::env::set_var("BERLIVO_UPDATE_RETRY_MS", "5");
    }
    let settings = UpdateSettings {
        channel: UpdateChannel::Stable,
        repo: "berliandro/berlivo".into(),
        check_on_start: false,
        auto_download: false,
    };
    let dir = tempfile::tempdir().expect("tempdir");
    let update_dir = dir.path().join("updates");
    std::fs::create_dir_all(&update_dir).expect("updates dir");
    let cache_path = check_cache_path(&update_dir);

    // 1. Transient API failures are retried, then the check succeeds and caches.
    let info = check_for_update_cached("0.1.0", &settings, &cache_path).expect("retry check");
    assert_eq!(api_calls.load(Ordering::SeqCst), 3, "two 503s then success");
    assert!(info.update_available);
    assert!(!info.from_cache);
    assert!(info.cache_note.is_none());
    assert!(cache_path.exists(), "successful check writes the cache");

    // 2. Stale staged versions and download temps are swept; the download retries
    //    a 503 and the fresh version directory contains only the staged files.
    let stale_dir = update_dir.join("v0.1.0");
    std::fs::create_dir_all(&stale_dir).expect("stale dir");
    std::fs::write(stale_dir.join("berlivo-app.exe"), b"stale").expect("stale file");
    std::fs::write(update_dir.join("leftover.download"), b"partial").expect("temp download");
    std::fs::write(update_dir.join("keep.txt"), b"unrelated").expect("unrelated file");
    let staged = stage_update(&info.release, &update_dir, |_, _, _| {}).expect("staged retry");
    assert_eq!(
        app_calls.load(Ordering::SeqCst),
        2,
        "download retried after 503"
    );
    assert!(!stale_dir.exists(), "stale staged version removed");
    assert!(!update_dir.join("leftover.download").exists());
    assert!(update_dir.join("keep.txt").exists());
    assert_eq!(std::fs::read(&staged.app_exe).expect("app"), app_bytes);
    assert_eq!(
        std::fs::read(staged.cli_exe.as_ref().expect("cli")).expect("cli"),
        cli_bytes
    );
    assert!(update_dir.join("v0.2.0/staged.json").exists());

    // 3. A failed re-stage (tampered digest) rolls the whole version dir back.
    let mut tampered = info.release.clone();
    tampered.assets[0].digest_sha256 = Some("0".repeat(64));
    let error = stage_update(&tampered, &update_dir, |_, _, _| {}).expect_err("must fail");
    assert!(error.to_string().contains("checksum mismatch"), "{error}");
    assert!(
        !update_dir.join("v0.2.0").exists(),
        "failed stage must not leave a partial version directory"
    );

    // 3b. A checksum-correct but wrong-subsystem asset (console PE as the app)
    //     is rejected by PE validation and rolled back too.
    let mut wrong_kind = info.release.clone();
    wrong_kind.assets[0].digest_sha256 = Some(cli_hash_for_wrong_kind);
    wrong_kind.assets[0].url = format!("{base}/assets/berlivo.exe");
    let error = stage_update(&wrong_kind, &update_dir, |_, _, _| {}).expect_err("wrong PE kind");
    let message = format!("{error:#}");
    assert!(message.contains("PE subsystem 3, expected 2"), "{message}");
    assert!(!update_dir.join("v0.2.0").exists());

    // 4. API rate-limited + Atom feed down: retries are bounded, then the cached
    //    result is returned with a note instead of failing the check.
    phase.store(1, Ordering::SeqCst);
    let cached = check_for_update_cached("0.1.0", &settings, &cache_path).expect("cached check");
    assert!(cached.from_cache, "served from cache");
    assert!(cached.update_available);
    assert_eq!(cached.latest_version, "0.2.0");
    let note = cached.cache_note.clone().expect("cache note");
    assert!(note.contains("Showing saved release info"), "{note}");
    assert!(
        note.contains("rate limit") || note.contains("403"),
        "{note}"
    );
    assert_eq!(
        feed_calls.load(Ordering::SeqCst),
        3,
        "feed retried up to 3 attempts"
    );

    // 5. Without a cache the same outage reports a friendly combined error.
    let missing = dir.path().join("no-cache.json");
    let error = check_for_update_cached("0.1.0", &settings, &missing).expect_err("no cache");
    let message = format!("{error:#}");
    assert!(
        message.contains("release feed fallback also failed"),
        "{message}"
    );
    assert!(message.contains("rate limit"), "{message}");

    stop.store(true, Ordering::Relaxed);
    let _ = server_thread.join();
    // SAFETY: single-test integration binary; restore the environment.
    unsafe {
        std::env::remove_var("BERLIVO_UPDATE_API_BASE");
        std::env::remove_var("BERLIVO_UPDATE_WEB_BASE");
        std::env::remove_var("BERLIVO_UPDATE_RETRY_MS");
    }
}
