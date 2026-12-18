//! Live network check against the real GitHub Release (ignored by default).
//! Run with: cargo test -p berlivo-core --test live_updates -- --ignored

use berlivo_core::settings::{UpdateChannel, UpdateSettings};
use berlivo_core::updates::{check_for_update, stage_update, ASSET_APP, ASSET_CLI};

#[test]
#[ignore = "hits the real GitHub API and downloads release assets"]
fn live_github_release_check_download_and_checksum() {
    let settings = UpdateSettings {
        channel: UpdateChannel::Stable,
        repo: "berliandro/berlivo".into(),
        check_on_start: false,
        auto_download: false,
    };
    // Pretend to be an older build so the published release is offered.
    let info = check_for_update("0.0.9", &settings).expect("check real GitHub release");
    assert!(
        info.update_available,
        "published release should be newer than 0.0.9"
    );
    assert!(
        info.release.assets.iter().any(|a| a.name == ASSET_APP),
        "release must publish {ASSET_APP}"
    );
    assert!(
        info.release.assets.iter().any(|a| a.name == ASSET_CLI),
        "release must publish {ASSET_CLI}"
    );
    assert!(
        info.release
            .assets
            .iter()
            .any(|a| a.name == "SHA256SUMS.txt"),
        "release must publish SHA256SUMS.txt for checksum verification"
    );

    let dir = tempfile::tempdir().expect("tempdir");
    let staged = stage_update(&info.release, dir.path(), |_, _, _| {}).expect("stage live release");
    let app = std::fs::read(&staged.app_exe).expect("read downloaded app");
    assert!(
        app.starts_with(b"MZ"),
        "downloaded app must be a Windows PE binary"
    );
    assert!(
        app.len() > 1_000_000,
        "downloaded app looks truncated: {} bytes",
        app.len()
    );
    let cli =
        std::fs::read(staged.cli_exe.as_ref().expect("cli staged")).expect("read downloaded cli");
    assert!(
        cli.starts_with(b"MZ"),
        "downloaded cli must be a Windows PE binary"
    );
    println!(
        "live release {} verified: app {} bytes, cli {} bytes",
        info.latest_version,
        app.len(),
        cli.len()
    );
}
