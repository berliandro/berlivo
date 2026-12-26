//! End-to-end update flow against a local HTTP release server:
//! check -> semver compare -> checksum-verified staging -> atomic swap.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use berlivo_core::settings::{UpdateChannel, UpdateSettings};
use berlivo_core::updates::{
    apply_staged_to_paths, check_for_update, hex_encode, stage_update, ASSET_APP, ASSET_CLI,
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
fn update_check_stage_verify_and_swap_against_local_release_server() {
    let app_bytes = fake_pe(2, b"NEW-APP-BINARY-v0.2.0");
    let cli_bytes = fake_pe(3, b"NEW-CLI-BINARY-v0.2.0");
    let server = Arc::new(Server::http("127.0.0.1:0").expect("bind mock release server"));
    let port = server.server_addr().to_ip().expect("ip").port();
    let base = format!("http://127.0.0.1:{port}");
    let app_hash = sha256(&app_bytes);
    let cli_hash = sha256(&cli_bytes);
    let release_json = serde_json::json!({
        "tag_name": "v0.2.0",
        "name": "Berlivo 0.2.0",
        "body": "Faster fallback routing.",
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

    let stop = Arc::new(AtomicBool::new(false));
    let app_asset = app_bytes.clone();
    let cli_asset = cli_bytes.clone();
    let server_thread = {
        let server = Arc::clone(&server);
        let stop = Arc::clone(&stop);
        std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                let Ok(Some(request)) = server.recv_timeout(Duration::from_millis(80)) else {
                    continue;
                };
                let json_header =
                    Header::from_bytes(&b"Content-Type"[..], &b"application/json"[..])
                        .expect("header");
                let response = match request.url() {
                    "/repos/berliandro/berlivo/releases/latest" => {
                        Response::from_string(release_json.clone()).with_header(json_header)
                    }
                    "/assets/berlivo-app.exe" => Response::from_data(app_asset.clone()),
                    "/assets/berlivo.exe" => Response::from_data(cli_asset.clone()),
                    _ => Response::from_string("not found").with_status_code(404),
                };
                let _ = request.respond(response);
            }
        })
    };

    // Point the updater at the mock GitHub API for this test process.
    // SAFETY: this integration test binary contains a single test and no other
    // thread reads the variable concurrently.
    unsafe {
        std::env::set_var("BERLIVO_UPDATE_API_BASE", &base);
    }
    let settings = UpdateSettings {
        channel: UpdateChannel::Stable,
        repo: "berliandro/berlivo".into(),
        check_on_start: false,
        auto_download: false,
    };
    let info = check_for_update("0.1.0", &settings).expect("check update");
    assert!(info.update_available);
    assert_eq!(info.latest_version, "0.2.0");
    assert_eq!(info.release.assets.len(), 2);
    assert_eq!(info.release.assets[0].name, ASSET_APP);

    // Same version means no update.
    assert!(
        !check_for_update("0.2.0", &settings)
            .expect("same version")
            .update_available
    );

    // Stage downloads and verifies via the asset digest field.
    let dir = tempfile::tempdir().expect("tempdir");
    let update_dir = dir.path().join("updates");
    let mut progress_calls = 0;
    let staged =
        stage_update(&info.release, &update_dir, |_, _, _| progress_calls += 1).expect("stage");
    assert!(progress_calls >= 1);
    assert_eq!(staged.version, "0.2.0");
    assert_eq!(
        std::fs::read(&staged.app_exe).expect("read staged app"),
        app_bytes
    );
    assert_eq!(
        std::fs::read(staged.cli_exe.as_ref().expect("cli staged")).expect("read staged cli"),
        cli_bytes
    );

    // Swap into fake installed targets and verify both files changed.
    let install = dir.path().join("install");
    std::fs::create_dir_all(&install).expect("dirs");
    let app_target = install.join("berlivo-app.exe");
    let cli_target = install.join("berlivo.exe");
    std::fs::write(&app_target, b"OLD-APP").expect("write old app");
    std::fs::write(&cli_target, b"OLD-CLI").expect("write old cli");
    apply_staged_to_paths(&staged, &app_target, Some(&cli_target)).expect("apply");
    assert_eq!(std::fs::read(&app_target).expect("new app"), app_bytes);
    assert_eq!(std::fs::read(&cli_target).expect("new cli"), cli_bytes);
    assert!(!install.join("berlivo-app.old.exe").exists());

    // A tampered asset digest causes staging to fail and remove the partial download.
    let tampered = {
        let mut release = info.release.clone();
        release.assets[0].digest_sha256 = Some("0".repeat(64));
        release
    };
    let bad = stage_update(&tampered, &dir.path().join("bad-updates"), |_, _, _| {});
    assert!(bad.is_err(), "checksum mismatch must refuse the update");
    assert!(!dir
        .path()
        .join("bad-updates/v0.2.0/berlivo-app.exe")
        .exists());

    stop.store(true, Ordering::Relaxed);
    let _ = server_thread.join();
    // SAFETY: single-test binary; restore the environment.
    unsafe {
        std::env::remove_var("BERLIVO_UPDATE_API_BASE");
    }
}
