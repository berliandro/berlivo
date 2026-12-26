//! Log hygiene and support-bundle helpers.
//!
//! - `redact_secrets` strips API keys, bearer tokens and token-like JSON/CLI
//!   fields before anything reaches a log file, crash report or support bundle.
//! - `append_log_line_with_limit` writes a line and rotates `<name>` →
//!   `<name>.1` → `<name>.2` once a size cap is exceeded.
//! - `build_support_bundle` assembles a plain-text diagnostics report with
//!   version, OS, data paths, log metadata and redacted state/activity. It
//!   never reads `secrets.dat` or `local-api.json`.

use std::io::Write;
use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;

use crate::paths::AppPaths;

/// Size cap for each app log file (1 MiB).
pub const LOG_MAX_BYTES: u64 = 1024 * 1024;
/// Number of rotated backups kept next to each log (`.1`, `.2`).
pub const LOG_BACKUPS: usize = 2;

fn secret_patterns() -> &'static [Regex] {
    static PATTERNS: OnceLock<Vec<Regex>> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        let patterns = [
            // Provider / GitHub / Slack style API keys.
            r"(?:gsk_[A-Za-z0-9]{12,}|xai-[A-Za-z0-9]{12,}|sk-[A-Za-z0-9_\-]{12,}|AIza[0-9A-Za-z_\-]{16,}|gh[pousr]_[A-Za-z0-9]{16,}|github_pat_[A-Za-z0-9_]{16,}|xox[abprs]-[A-Za-z0-9\-]{10,})",
            // Authorization: Bearer <value>
            r"(?i)(bearer\s+)[A-Za-z0-9._~+/=\-]{8,}",
            // key=value / "key": "value" fields for tokens, keys, passwords.
            r#"(?i)((?:api[_-]?key|access[_-]?token|refresh[_-]?token|token|secret|password|authorization)["']?\s*[:=]\s*["']?)([^\s"',;&}\]]{6,})"#,
        ];
        patterns
            .iter()
            .map(|pattern| Regex::new(pattern).expect("diagnostics redaction regex compiles"))
            .collect()
    })
}

/// Replace anything that looks like a credential with `[redacted]`.
pub fn redact_secrets(text: &str) -> String {
    let (key, bearer, field) = {
        let p = secret_patterns();
        (&p[0], &p[1], &p[2])
    };
    let out = key.replace_all(text, "[redacted]");
    let out = bearer.replace_all(&out, "${1}[redacted]");
    field.replace_all(&out, "${1}[redacted]").into_owned()
}

/// Append one redacted line to `logs_dir/file_name`, rotating with the default
/// 1 MiB cap and 2 backups.
pub fn append_log_line(logs_dir: &Path, file_name: &str, line: &str) {
    append_log_line_with_limit(logs_dir, file_name, line, LOG_MAX_BYTES, LOG_BACKUPS);
}

/// Append one redacted line, rotating before writing when the line would push
/// the file past `max_bytes`. `backups` is the number of rotated files kept.
pub fn append_log_line_with_limit(
    logs_dir: &Path,
    file_name: &str,
    line: &str,
    max_bytes: u64,
    backups: usize,
) {
    let _ = std::fs::create_dir_all(logs_dir);
    let path = logs_dir.join(file_name);
    let line = format!("{}\n", redact_secrets(line));
    if let Ok(meta) = std::fs::metadata(&path) {
        if meta.len() + line.len() as u64 > max_bytes {
            rotate_log(&path, backups);
        }
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = file.write_all(line.as_bytes());
    }
}

fn rotate_log(path: &Path, backups: usize) {
    let name = match path.file_name().and_then(|n| n.to_str()) {
        Some(name) => name.to_owned(),
        None => return,
    };
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    if backups == 0 {
        let _ = std::fs::remove_file(path);
        return;
    }
    let _ = std::fs::remove_file(dir.join(format!("{name}.{}", backups)));
    for index in (1..backups).rev() {
        let from = dir.join(format!("{name}.{index}"));
        let to = dir.join(format!("{name}.{}", index + 1));
        if from.exists() {
            let _ = std::fs::remove_file(&to);
            let _ = std::fs::rename(&from, &to);
        }
    }
    let _ = std::fs::remove_file(dir.join(format!("{name}.1")));
    let _ = std::fs::rename(path, dir.join(format!("{name}.1")));
}

/// Plain-text diagnostics bundle. `extra_lines` carries app state (engine
/// state, settings summary, provider-configured booleans, update status) and
/// must not contain keys or tokens; every line is redacted here regardless.
pub fn build_support_bundle(
    paths: &AppPaths,
    extra_lines: &[String],
    recent_events: &[(i64, String, String)],
) -> String {
    let mut out = String::new();
    out.push_str("Berlivo support bundle\n");
    out.push_str("======================\n");
    out.push_str(&format!("Version: {}\n", crate::VERSION));
    out.push_str(&format!(
        "OS: {} {} ({})\n",
        std::env::consts::OS,
        std::env::consts::ARCH,
        std::env::var("PROCESSOR_ARCHITECTURE").unwrap_or_else(|_| "unknown".into())
    ));
    out.push_str(&format!(
        "Generated: {}\n",
        chrono::Local::now().to_rfc3339()
    ));
    out.push_str(&format!("Data dir: {}\n", paths.data_dir.display()));
    out.push_str(&format!("Local dir: {}\n", paths.local_dir.display()));
    out.push_str(&format!("Logs dir: {}\n", paths.logs_dir.display()));
    out.push_str(&format!("Updates dir: {}\n", paths.update_dir.display()));
    out.push_str("\n[State]\n");
    for line in extra_lines {
        out.push_str(&redact_secrets(line));
        out.push('\n');
    }
    out.push_str("\n[Log files]\n");
    if let Ok(entries) = std::fs::read_dir(&paths.logs_dir) {
        let mut files: Vec<(String, u64)> = entries
            .flatten()
            .filter_map(|entry| {
                let meta = entry.metadata().ok()?;
                if !meta.is_file() {
                    return None;
                }
                Some((entry.file_name().to_string_lossy().into_owned(), meta.len()))
            })
            .collect();
        files.sort();
        for (name, size) in files {
            out.push_str(&format!("  {name} ({size} bytes)\n"));
        }
    } else {
        out.push_str("  (logs directory missing)\n");
    }
    out.push_str("\n[Recent activity]\n");
    if recent_events.is_empty() {
        out.push_str("  (none)\n");
    }
    for (ts, kind, message) in recent_events.iter().rev().take(30).rev() {
        let stamp = chrono::DateTime::from_timestamp_millis(*ts)
            .map(|dt| dt.format("%Y-%m-%d %H:%M:%S").to_string())
            .unwrap_or_else(|| ts.to_string());
        out.push_str(&format!("  {stamp} [{kind}] {}\n", redact_secrets(message)));
    }
    out.push_str("\n[Footer]\nNo API keys, local-API tokens or settings contents are included in this bundle.\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_provider_keys_bearer_tokens_and_token_fields() {
        let text = "groq gsk_abcdefghijklmnopqrstuvwxyz123456 gemini AIzaSyA1234567890abcdefghijklmnopqrstuv openai sk-proj-abcdef1234567890 gh ghp_abcdefghijklmnopqrstuvwxyz0123456789 Authorization: Bearer abcdef1234567890.xyz {\"token\":\"deadbeefcafebabe0123456789\",\"api_key\":\"anothersecret\"} password=hunter2";
        let redacted = redact_secrets(text);
        for leaked in [
            "gsk_abcdef",
            "AIzaSyA",
            "sk-proj-",
            "ghp_abcdef",
            "abcdef1234567890.xyz",
            "deadbeefcafebabe",
            "anothersecret",
            "hunter2",
        ] {
            assert!(!redacted.contains(leaked), "leaked {leaked}: {redacted}");
        }
        assert!(redacted.contains("[redacted]"));
        assert!(redacted.starts_with("groq [redacted] gemini [redacted] openai [redacted]"));
        // Ordinary text survives untouched.
        let plain = "Berlivo 0.5.1 started; saved 3 files; error: no API key configured for groq";
        assert_eq!(redact_secrets(plain), plain);
    }

    #[test]
    fn log_rotation_caps_size_keeps_backups_and_redacts() {
        let dir = tempfile::tempdir().expect("dir");
        let logs = dir.path().join("logs");
        for i in 0..20 {
            append_log_line_with_limit(
                &logs,
                "process.log",
                &format!("line {i} gsk_abcdefghijklmnopqrstuvwxyz123456"),
                80,
                2,
            );
        }
        let main = logs.join("process.log");
        let metadata = std::fs::metadata(&main).expect("log exists");
        assert!(metadata.len() <= 80, "log cap exceeded: {}", metadata.len());
        assert!(logs.join("process.log.1").exists(), "first backup missing");
        assert!(logs.join("process.log.2").exists(), "second backup missing");
        assert!(
            !logs.join("process.log.3").exists(),
            "only two backups kept"
        );
        let text = std::fs::read_to_string(&main).expect("read log");
        assert!(!text.contains("gsk_abcdef"), "secret not redacted: {text}");
        assert!(text.contains("[redacted]"));
        assert!(text.contains("line 19"));
    }

    #[test]
    fn support_bundle_lists_paths_files_state_and_redacts_activity() {
        let dir = tempfile::tempdir().expect("dir");
        let paths = AppPaths::from_roots(dir.path().join("data"), dir.path().join("local"));
        paths.ensure_dirs().expect("dirs");
        std::fs::write(paths.logs_dir.join("process.log"), "hello").expect("write");
        let extra = vec![
            "State: idle".to_owned(),
            "Authorization: Bearer supersecrettokenvalue".to_owned(),
        ];
        let events = vec![(
            1_798_000_000_000i64,
            "dictation".to_owned(),
            "failed with key gsk_abcdefghijklmnopqrstuvwxyz123456".to_owned(),
        )];
        let bundle = build_support_bundle(&paths, &extra, &events);
        assert!(bundle.contains(&format!("Version: {}", crate::VERSION)));
        assert!(bundle.contains("process.log (5 bytes)"));
        assert!(bundle.contains("State: idle"));
        assert!(bundle.contains("No API keys"));
        assert!(!bundle.contains("supersecrettokenvalue"));
        assert!(!bundle.contains("gsk_abcdef"));
        assert!(bundle.contains("[redacted]"));
    }
}
