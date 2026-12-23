//! When the GitHub API is rate-limited (HTTP 403 with x-ratelimit-remaining: 0)
//! the update check must fall back to the public Atom release feed and still
//! build direct download URLs for the known assets.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use berlivo_core::settings::{UpdateChannel, UpdateSettings};
use berlivo_core::updates::{check_for_update, ASSET_APP, ASSET_CHECKSUMS};
use tiny_http::{Header, Response, Server};

#[test]
fn rate_limited_api_falls_back_to_atom_feed() {
    let server = Arc::new(Server::http("127.0.0.1:0").expect("bind mock server"));
    let port = server.server_addr().to_ip().expect("ip").port();
    let base = format!("http://127.0.0.1:{port}");
    let atom = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
        <feed xmlns="http://www.w3.org/2005/Atom">
          <entry>
            <id>tag:github.com,2008:Repository/1/v0.4.0</id>
            <updated>2027-01-02T03:04:05Z</updated>
            <link rel="alternate" type="text/html" href="{base}/berliandro/berlivo/releases/tag/v0.4.0"/>
            <title>Berlivo 0.4.0</title>
            <content type="html">&lt;p&gt;Fallback release&lt;/p&gt;</content>
          </entry>
        </feed>"#
    );
    let stop = Arc::new(AtomicBool::new(false));
    let server_thread = {
        let server = Arc::clone(&server);
        let stop = Arc::clone(&stop);
        std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                let Ok(Some(request)) = server.recv_timeout(Duration::from_millis(80)) else {
                    continue;
                };
                let response = match request.url() {
                    "/repos/berliandro/berlivo/releases/latest" => {
                        let limited = Header::from_bytes(&b"x-ratelimit-remaining"[..], &b"0"[..])
                            .expect("header");
                        Response::from_string("API rate limit exceeded")
                            .with_status_code(403)
                            .with_header(limited)
                    }
                    "/berliandro/berlivo/releases.atom" => {
                        let atom_xml =
                            Header::from_bytes(&b"Content-Type"[..], &b"application/atom+xml"[..])
                                .expect("header");
                        Response::from_string(atom.clone()).with_header(atom_xml)
                    }
                    _ => Response::from_string("not found").with_status_code(404),
                };
                let _ = request.respond(response);
            }
        })
    };

    // SAFETY: single-test integration binary; point both bases at the mock.
    unsafe {
        std::env::set_var("BERLIVO_UPDATE_API_BASE", &base);
        std::env::set_var("BERLIVO_UPDATE_WEB_BASE", &base);
    }
    let settings = UpdateSettings {
        channel: UpdateChannel::Stable,
        repo: "berliandro/berlivo".into(),
        check_on_start: false,
        auto_download: false,
    };
    let info = check_for_update("0.3.0", &settings).expect("feed fallback check");
    assert!(info.update_available);
    assert_eq!(info.latest_version, "0.4.0");
    assert_eq!(info.release.tag, "v0.4.0");
    assert_eq!(info.release.notes, "Fallback release");
    let app = info
        .release
        .assets
        .iter()
        .find(|a| a.name == ASSET_APP)
        .expect("app asset present");
    assert_eq!(
        app.url,
        format!("{base}/berliandro/berlivo/releases/download/v0.4.0/berlivo-app.exe")
    );
    assert!(info
        .release
        .assets
        .iter()
        .any(|a| a.name == ASSET_CHECKSUMS));

    stop.store(true, Ordering::Relaxed);
    let _ = server_thread.join();
    // SAFETY: single-test binary; restore the environment.
    unsafe {
        std::env::remove_var("BERLIVO_UPDATE_API_BASE");
        std::env::remove_var("BERLIVO_UPDATE_WEB_BASE");
    }
}
