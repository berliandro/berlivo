//! Berlivo desktop app entry point.

// Release builds are windowed apps: without this the loader allocates a
// console window behind every launch from the Start Menu, taskbar or tray.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod app;
mod audio_capture;
mod engine;
mod hotkeys;
mod messages;
mod platform;
mod tray;
mod windows_audio;

use clap::Parser;
use eframe::egui;

#[derive(Parser, Debug)]
#[command(name = "berlivo-app", version = berlivo_core::VERSION, about = "Berlivo desktop app")]
struct Args {
    /// Start in the system tray without showing the window
    #[arg(long)]
    hidden: bool,
    /// Set by the update helper after a successful restart
    #[arg(long)]
    updated: bool,
    /// Developer check: run a WAV through the dictation worker and print JSON
    #[arg(long, hide = true)]
    self_test: Option<std::path::PathBuf>,
}

/// Write a small Windows minidump of this process for crash diagnostics.
/// Returns the dump path when MiniDumpWriteDump succeeded.
#[cfg(windows)]
fn create_crash_minidump(logs_dir: &std::path::Path) -> Option<std::path::PathBuf> {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::Diagnostics::Debug::{
        MiniDumpNormal, MiniDumpWithDataSegs, MiniDumpWriteDump, MINIDUMP_TYPE,
    };
    use windows::Win32::System::Threading::GetCurrentProcess;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let path = logs_dir.join(format!("crash-{stamp}.dmp"));
    let file = std::fs::File::create(&path).ok()?;
    // SAFETY: `file` stays open for the call and dbghelp writes this process's
    // own memory. The dump contains no API keys beyond what is already in RAM.
    let ok = unsafe {
        MiniDumpWriteDump(
            GetCurrentProcess(),
            std::process::id(),
            HANDLE(file.as_raw_handle()),
            MINIDUMP_TYPE(MiniDumpNormal.0 | MiniDumpWithDataSegs.0),
            None,
            None,
            None,
        )
        .is_ok()
    };
    drop(file);
    if ok && path.metadata().map(|m| m.len() > 0).unwrap_or(false) {
        Some(path)
    } else {
        let _ = std::fs::remove_file(&path);
        None
    }
}

#[cfg(not(windows))]
fn create_crash_minidump(_logs_dir: &std::path::Path) -> Option<std::path::PathBuf> {
    None
}

#[cfg(all(test, windows))]
mod crash_dump_tests {
    use super::create_crash_minidump;

    #[test]
    fn crash_minidump_writes_a_valid_mdmp() {
        let dir = std::env::temp_dir().join(format!(
            "berlivo-mdmp-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let dump = create_crash_minidump(&dir).expect("MiniDumpWriteDump succeeds");
        assert_eq!(dump.extension().and_then(|e| e.to_str()), Some("dmp"));
        let bytes = std::fs::read(&dump).expect("read dump");
        assert!(bytes.len() > 1024, "dump too small: {}", bytes.len());
        assert_eq!(&bytes[..4], b"MDMP", "minidump signature");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

fn main() {
    // Crash diagnostics for a windowed release build: a panic writes the
    // redacted message + location and a small minidump to the per-user log
    // directory before the abort.
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let message = format!("Berlivo panic: {info}");
        let redacted = berlivo_core::diagnostics::redact_secrets(&message);
        hotkeys::log_line(&redacted);
        if let Ok(paths) = berlivo_core::AppPaths::discover() {
            let _ = std::fs::create_dir_all(&paths.logs_dir);
            let dump = create_crash_minidump(&paths.logs_dir);
            let body = match dump {
                Some(dump) => format!("{redacted}\nminidump: {}\n", dump.display()),
                None => format!("{redacted}\nminidump: not written\n"),
            };
            let _ = std::fs::write(paths.logs_dir.join("crash.txt"), body);
        }
        default_hook(info);
    }));
    let args = Args::parse();
    if let Err(error) = run(args) {
        let message = format!("Berlivo failed to start: {error:#}");
        let redacted = berlivo_core::diagnostics::redact_secrets(&message);
        hotkeys::log_line(&redacted);
        let _ = berlivo_core::AppPaths::discover().map(|paths| {
            let _ = std::fs::create_dir_all(&paths.logs_dir);
            let _ = std::fs::write(paths.logs_dir.join("startup-error.txt"), &redacted);
        });
        eprintln!("{message}");
        platform::show_error_dialog("Berlivo", &message);
        std::process::exit(1);
    }
}

fn self_test(paths: &berlivo_core::AppPaths, wav_path: &std::path::Path) -> anyhow::Result<()> {
    let mut settings = berlivo_core::Settings::load(paths).unwrap_or_default();
    let secrets = berlivo_core::secrets::SecretStore::new(paths.secrets_file.clone());
    let wav = berlivo_core::audio::file_to_wav_16k(wav_path)?;
    let decoded = berlivo_core::audio::decode_wav(&wav)?;
    let audio = audio_capture::RecordedAudio {
        samples: decoded.samples,
        sample_rate: decoded.sample_rate,
        channels: 1,
    };
    settings.general.language = "auto".into();
    let mode = settings.dictation_processing.default_mode.clone();
    let options = berlivo_core::postprocess::ProcessOptions {
        language: "auto".into(),
        raw_mode: false,
        labs: settings.labs.clone(),
        output: settings.output.clone(),
        mode: mode.clone(),
        vocabulary: settings.vocabulary.clone(),
        clipboard_text: None,
        cjk_spacing: true,
    };
    let provider_vocab = berlivo_core::postprocess::provider_vocabulary(&options, 200);
    let job = engine::DictationJob {
        audio,
        secrets: secrets.load(),
        options,
        language: None,
        paste_mode: engine::PasteMode::NoPaste,
        target: platform::ForegroundInfo {
            exe_name: "self-test".into(),
            ..Default::default()
        },
        scratchpad: true,
        print_only: true,
        skip_pauses: false,
        started_at_ms: berlivo_core::provider::now_ms(),
        duration_ms: berlivo_core::audio::wav_duration_ms(&wav),
        reply: None,
        stop_phrase: None,
        mode_name: mode.name.clone(),
        browser_host: None,
        rewrite_model: settings.text_selection(false),
        cleanup_model: settings.text_selection(true),
        provider_vocabulary: provider_vocab,
        quota_path: paths.quota_file.clone(),
        settings: settings.clone(),
        cancelled: false,
    };
    let (tx, rx) = std::sync::mpsc::channel();
    engine::run_dictation(job, tx);
    match rx.recv_timeout(std::time::Duration::from_secs(120)) {
        Ok(engine::WorkerEvent::DictationFinished(done)) => {
            let value = serde_json::json!({
                "ok": done.error.is_none() && !done.no_speech,
                "error": done.error,
                "no_speech": done.no_speech,
                "final_text": done.final_text,
                "raw_text": done.raw_text,
                "provider": done.transcription.provider,
                "model": done.transcription.model,
                "language": done.transcription.language,
                "latency_ms": done.transcription.latency_ms,
                "rewrite_used": done.rewrite_used,
                "cleanup_used": done.cleanup_used,
                "ai_error": done.ai_error,
            });
            println!("{}", serde_json::to_string_pretty(&value)?);
            Ok(())
        }
        Ok(_) => anyhow::bail!("unexpected worker event"),
        Err(error) => anyhow::bail!("self-test timed out: {error}"),
    }
}

fn run(args: Args) -> anyhow::Result<()> {
    let paths = berlivo_core::AppPaths::discover()?;
    paths.ensure_dirs()?;
    if let Some(wav) = &args.self_test {
        return self_test(&paths, wav);
    }
    hotkeys::log_line(&format!(
        "berlivo-app {} starting (pid {}) updated={} hidden={}",
        berlivo_core::VERSION,
        std::process::id(),
        args.updated,
        args.hidden
    ));

    // Single instance per user session. If another copy is already running,
    // ask it to show its window through the local API and exit quietly.
    #[cfg(windows)]
    let _instance = platform::acquire_single_instance();
    #[cfg(not(windows))]
    let _instance = Some(());
    if _instance.is_none() {
        if let Ok(info_text) = std::fs::read_to_string(&paths.local_api_file) {
            if let Ok(info) = serde_json::from_str::<serde_json::Value>(&info_text) {
                if let (Some(port), Some(token)) = (
                    info.get("port").and_then(|v| v.as_u64()),
                    info.get("token").and_then(|v| v.as_str()),
                ) {
                    let _ = reqwest::blocking::Client::builder()
                        .timeout(std::time::Duration::from_secs(3))
                        .build()
                        .and_then(|client| {
                            client
                                .post(format!("http://127.0.0.1:{port}/window"))
                                .header("Authorization", format!("Bearer {token}"))
                                .json(&serde_json::json!({"action": "show"}))
                                .send()
                        });
                }
            }
        }
        return Ok(());
    }

    let hidden = args.hidden || std::env::var("BERLIVO_START_HIDDEN").is_ok();
    // Stable AppUserModelID so the taskbar button, jump list and Start Menu
    // shortcut group as one Berlivo application.
    platform::set_app_user_model_id();
    let icon_rgba = tray::icon_rgba(64);
    let icon = egui::IconData {
        rgba: icon_rgba,
        width: 64,
        height: 64,
    };
    // 1200 x 760 outer (frameless): the 40 px custom title bar sits above a
    // 1200 x 720 content area, matching the previous effective page height.
    // The last saved placement (if any) is clamped to a visible monitor work
    // area and restored; the first frame re-applies it in exact physical pixels.
    let saved_window = berlivo_core::Settings::load(&paths)
        .unwrap_or_default()
        .window_placement;
    let geometry = platform::launch_geometry(saved_window.as_ref(), 1200.0, 760.0);
    // Frameless main window: the app draws its own modern title bar (drag
    // region + minimize / maximize / close controls) on the studio backdrop,
    // so no dark or foreign OS chrome interrupts the light hardware world.
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Berlivo")
        .with_decorations(false)
        .with_inner_size(geometry.size)
        .with_min_inner_size([
            platform::MIN_WINDOW_LOGICAL.0,
            platform::MIN_WINDOW_LOGICAL.1,
        ])
        .with_icon(icon)
        .with_visible(!hidden)
        .with_maximized(geometry.maximized);
    if let Some(position) = geometry.position {
        viewport = viewport.with_position(position);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    let start_paths = paths.clone();
    let result = eframe::run_native(
        "Berlivo",
        options,
        Box::new(move |cc| {
            let app = app::BerlivoApp::new(cc, start_paths, hidden).map_err(
                |e| -> Box<dyn std::error::Error + Send + Sync> {
                    Box::new(std::io::Error::other(e.to_string()))
                },
            )?;
            Ok(Box::new(app) as Box<dyn eframe::App>)
        }),
    );
    if let Err(error) = result {
        hotkeys::log_line(&format!("eframe exited with error: {error}"));
        return Err(anyhow::anyhow!("eframe: {error}"));
    }
    hotkeys::log_line("berlivo-app exited");
    Ok(())
}
