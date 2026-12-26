//! Owner-only loopback local API used by the `berlivo` CLI.

use std::sync::mpsc;
use std::time::Duration;

use anyhow::{Context, Result};
use berlivo_core::AppPaths;
use serde_json::{json, Value};
use tiny_http::{Header, Response, Server};

use crate::messages::{AppCommand, UiSender};

/// Information written to `local-api.json` so CLI processes can connect.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct LocalApiInfo {
    pub port: u16,
    pub token: String,
    pub pid: u32,
    pub version: String,
}

/// Start the loopback API server on a random port. Only enabled when
/// `settings.local_api.enabled` is true.
pub fn start_api(cmd_tx: UiSender, paths: &AppPaths) -> Result<Option<LocalApiInfo>> {
    let server = match Server::http("127.0.0.1:0") {
        Ok(server) => server,
        Err(error) => {
            crate::hotkeys::log_line(&format!("local API server failed to bind: {error}"));
            return Ok(None);
        }
    };
    let port = server
        .server_addr()
        .to_ip()
        .map(|addr| addr.port())
        .context("local API server address is not IP")?;
    let token = format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    );
    let info = LocalApiInfo {
        port,
        token: token.clone(),
        pid: std::process::id(),
        version: berlivo_core::VERSION.to_owned(),
    };
    paths.write_json(
        &paths.local_api_file,
        &json!({"port": port, "token": token, "pid": info.pid, "version": info.version}),
    )?;
    let log_paths = paths.clone();
    std::thread::Builder::new()
        .name("berlivo-local-api".into())
        .spawn(move || {
            for request in server.incoming_requests() {
                let method = request.method().as_str().to_ascii_uppercase();
                let url = request.url().to_owned();
                let (path, query) = match url.split_once('?') {
                    Some((p, q)) => (p.to_owned(), Some(q.to_owned())),
                    None => (url.clone(), None),
                };
                let expected = format!("Bearer {token}");
                let authorized = request.headers().iter().any(|h| {
                    h.field
                        .as_str()
                        .as_str()
                        .eq_ignore_ascii_case("authorization")
                        && constant_time_eq(h.value.as_str().trim().as_bytes(), expected.as_bytes())
                });
                if !authorized {
                    let _ = request.respond(json_response(401, &json!({"error": "unauthorized"})));
                    continue;
                }
                let mut body_text = String::new();
                let mut request = request;
                if method == "POST" {
                    let _ = request.as_reader().read_to_string(&mut body_text);
                }
                let body: Value = if body_text.trim().is_empty() {
                    json!({})
                } else {
                    serde_json::from_str(&body_text).unwrap_or_else(|_| json!({"raw": body_text}))
                };
                let (reply_tx, reply_rx) = mpsc::sync_channel::<Result<Value, String>>(1);
                if cmd_tx
                    .send(AppCommand::Api {
                        method: method.clone(),
                        path: path.clone(),
                        query: query.clone(),
                        body: body.clone(),
                        reply: reply_tx,
                    })
                    .is_err()
                {
                    let _ = request.respond(json_response(
                        503,
                        &json!({"error": "Berlivo is shutting down"}),
                    ));
                    continue;
                }
                let long = path == "/dictation"
                    && body.get("action").and_then(Value::as_str) == Some("stop");
                let timeout = if long {
                    Duration::from_secs(300)
                } else {
                    Duration::from_secs(20)
                };
                let response = match reply_rx.recv_timeout(timeout) {
                    Ok(Ok(value)) => json_response(200, &value),
                    Ok(Err(message)) => json_response(400, &json!({"error": message})),
                    Err(_) => {
                        json_response(504, &json!({"error": "Berlivo did not answer in time"}))
                    }
                };
                let _ = request.respond(response);
            }
            let _ = std::fs::remove_file(&log_paths.local_api_file);
        })
        .context("spawning local API thread")?;
    Ok(Some(info))
}

fn json_response(status: u16, value: &Value) -> Response<std::io::Cursor<Vec<u8>>> {
    let text =
        serde_json::to_string(value).unwrap_or_else(|_| "{\"error\":\"serialization\"}".into());
    let header = Header::from_bytes(&b"Content-Type"[..], &b"application/json"[..])
        .expect("static content-type header is valid");
    Response::from_string(text)
        .with_status_code(status)
        .with_header(header)
}

/// Constant-time byte comparison for bearer-token checks: every byte is
/// inspected regardless of where the first mismatch occurs.
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::constant_time_eq;

    #[test]
    fn token_comparison_matches_only_identical_values() {
        assert!(constant_time_eq(b"Bearer abc123", b"Bearer abc123"));
        assert!(!constant_time_eq(b"Bearer abc123", b"Bearer abc124"));
        assert!(!constant_time_eq(b"Bearer abc123", b"Bearer abc1234"));
        assert!(!constant_time_eq(b"", b"x"));
        assert!(constant_time_eq(b"", b""));
    }
}
