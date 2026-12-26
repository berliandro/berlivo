//! Berlivo command line. Reads history/meetings/MCP without starting the app;
//! control commands talk to the running app over the owner-only local API.

use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use berlivo_core::harness::{Harness, ModelSelection};
use berlivo_core::history::{
    format_local, load_pruned, parse_since, parse_until, HistoryQuery, HistoryStore,
};
use berlivo_core::labs::{lab_by_id, LABS};
use berlivo_core::meetings::{
    export_markdown, format_clock, parse_clock_ms, parse_since as parse_meeting_since, to_markdown,
    to_srt, to_vtt, transcript_range_markdown, Meeting, MeetingStore, SearchHit,
    TranscriptSnapshot,
};
use berlivo_core::paths::AppPaths;
use berlivo_core::provider::{
    now_ms, speech_catalog, ProviderId, QuotaSource, SttRequest, TranscriptionMode,
};
use berlivo_core::secrets::SecretStore;
use berlivo_core::settings::{parse_model_key, setting_catalog, Retention, Settings};
use berlivo_core::{audio, mcp, updates, VERSION};
use clap::{Args, Parser, Subcommand, ValueEnum};
use serde_json::{json, Value};

const EXIT_NOT_RUNNING: i32 = 3;
const EXIT_NO_SPEECH: i32 = 4;

#[derive(Parser, Debug)]
#[command(
    name = "berlivo",
    version = VERSION,
    about = "Cloud voice-to-text harness: CLI for the Berlivo desktop app",
    long_about = "Berlivo is a cloud speech-to-text harness (Groq Whisper + Gemini Transcribe with fallback).\nRead commands (history, meetings, mcp, transcribe) work without the app; control commands use the running app's local API and never launch it."
)]
struct Cli {
    /// Print the versioned JSON reply.
    #[arg(long, global = true)]
    json: bool,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Show what the running Berlivo is doing
    Status,
    /// Open Berlivo if it isn't running and wait until it answers
    Start,
    /// Quit the running Berlivo
    Quit,
    /// Quit and reopen Berlivo
    Restart,
    /// Start, stop, toggle, or cancel a dictation
    Dictation(DictationArgs),
    /// Paste the last dictation at the current focus
    PasteLast,
    /// Transcribe an audio or video file and print the text
    Transcribe(TranscribeArgs),
    /// Read and change any persisted setting
    Settings(SettingsArgs),
    /// Store and inspect API keys (encrypted with Windows DPAPI)
    Keys(KeysArgs),
    /// List speech models and refresh live provider catalogs
    #[command(alias = "model")]
    Models(ModelsArgs),
    /// Check provider quota / rate limits (Groq headers, Gemini estimate)
    Quota(QuotaArgs),
    /// Manage vocabulary terms and their "sounds like" spellings
    Vocabulary(VocabArgs),
    /// Read retained dictation history, stats, or clear it
    History(HistoryArgs),
    /// Read, search, export, record and re-transcribe meetings
    Meetings(MeetingsArgs),
    /// List Labs features, or turn one on or off
    Labs(LabsArgs),
    /// Serve recorded meetings to agents over MCP (stdio, read-only)
    Mcp(McpArgs),
    /// Print Berlivo's recent log lines
    Logs(LogsArgs),
    /// Open or hide the Berlivo window in the running app
    Window(WindowArgs),
    /// Replay first-run onboarding
    Onboarding(OnboardingArgs),
    /// Check GitHub Releases for a Berlivo update
    CheckForUpdates,
    /// Show or change Launch at login
    LaunchAtLogin(LaunchArgs),
    /// List microphone devices
    Devices,
    /// Apply a downloaded update (internal helper used by the app)
    #[command(name = "__apply-update", hide = true)]
    ApplyUpdate(ApplyUpdateArgs),
}

#[derive(Args, Debug)]
struct DictationArgs {
    #[arg(value_enum)]
    action: DictationAction,
    /// With stop: answer with the transcript instead of pasting it
    #[arg(long)]
    print: bool,
    /// Dictate without Output processing
    #[arg(long)]
    raw: bool,
    /// Override language for this dictation (e.g. en, id, auto)
    #[arg(long)]
    language: Option<String>,
    /// Override speech model as provider/model
    #[arg(long)]
    model: Option<String>,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum DictationAction {
    Start,
    Stop,
    Toggle,
    Cancel,
}

#[derive(Args, Debug)]
struct TranscribeArgs {
    /// Audio or video file (WAV natively; MP3/M4A/MP4/etc. via ffmpeg)
    file: PathBuf,
    #[arg(long)]
    language: Option<String>,
    /// Speech model as provider/model, or bare model id
    #[arg(long)]
    model: Option<String>,
    /// Force a provider (groq or gemini)
    #[arg(long)]
    provider: Option<String>,
    /// Use Gemini Transcribe Smart mode (cleanup + structure)
    #[arg(long)]
    smart: bool,
    /// Request word timestamps in the JSON output
    #[arg(long)]
    timestamps: bool,
    /// Write the transcript to this file as well as printing it
    #[arg(long)]
    output: Option<PathBuf>,
}

#[derive(Args, Debug)]
struct SettingsArgs {
    #[command(subcommand)]
    command: SettingsCmd,
}

#[derive(Subcommand, Debug)]
enum SettingsCmd {
    /// Every setting with its current value and description
    List,
    /// Print one setting's value
    Get { key: String },
    /// Set one setting (accepts Hex-compatible dotted keys too)
    Set { key: String, value: String },
}

#[derive(Args, Debug)]
struct KeysArgs {
    #[command(subcommand)]
    command: KeysCmd,
}

#[derive(Subcommand, Debug)]
enum KeysCmd {
    /// Show masked key status for every provider
    Status,
    /// Store a provider's API key (reads stdin when --value is omitted)
    Set {
        provider: String,
        #[arg(long)]
        value: Option<String>,
    },
    /// Import GROQ_API_KEY and GEMINI_API_KEY from the current environment
    ImportEnv,
    /// Import GROQ_API_KEY and GEMINI_API_KEY from a dotenv file
    ImportDotenv { path: PathBuf },
}

#[derive(Args, Debug)]
struct ModelsArgs {
    #[command(subcommand)]
    command: ModelsCmd,
}

#[derive(Subcommand, Debug)]
enum ModelsCmd {
    /// Built-in speech model catalog plus selected/fallback routing
    List,
    /// Query Groq and Gemini model-list endpoints with the stored keys
    Refresh,
}

#[derive(Args, Debug)]
struct QuotaArgs {
    /// Do not probe: show only cached snapshots
    #[arg(long)]
    cached: bool,
}

#[derive(Args, Debug)]
struct VocabArgs {
    #[command(subcommand)]
    command: VocabCmd,
}

#[derive(Subcommand, Debug)]
enum VocabCmd {
    List,
    Add {
        term: String,
        /// Comma-separated misheard spellings
        #[arg(long)]
        sounds_like: Option<String>,
    },
    Remove {
        term: String,
    },
    /// Export vocabulary as CSV
    Export {
        path: PathBuf,
    },
    /// Import vocabulary from CSV, merging into the list
    Import {
        path: PathBuf,
    },
}

#[derive(Args, Debug, Clone, Default)]
struct HistoryFilterArgs {
    /// Lower time bound: 3d, today, YYYY-MM-DD, or RFC 3339
    #[arg(long)]
    since: Option<String>,
    /// Exclusive upper bound; a date includes that entire local day
    #[arg(long)]
    until: Option<String>,
    /// Exact application name, ignoring case
    #[arg(long)]
    app: Option<String>,
    /// Case-insensitive substring in final or raw text
    #[arg(long)]
    grep: Option<String>,
    /// Rank by relevance (stemmed and fuzzy)
    #[arg(long)]
    search: Option<String>,
    #[arg(long, default_value_t = 50)]
    limit: usize,
    /// Include the stored pre-processing transcript
    #[arg(long)]
    raw: bool,
    #[arg(long)]
    oldest_first: bool,
}

#[derive(Args, Debug)]
struct HistoryArgs {
    #[command(flatten)]
    filter: HistoryFilterArgs,
    #[command(subcommand)]
    command: Option<HistoryCmd>,
}

#[derive(Subcommand, Debug)]
enum HistoryCmd {
    /// Delete every retained dictation (requires --yes)
    Clear {
        #[arg(long)]
        yes: bool,
    },
    /// Summarize retained dictations (requires Labs › History stats)
    Stats {
        #[arg(long, default_value = "30d")]
        since: String,
    },
}

#[derive(Args, Debug)]
struct MeetingsArgs {
    #[command(subcommand)]
    command: MeetingsCmd,
}

#[derive(Subcommand, Debug)]
enum MeetingsCmd {
    /// List recorded meetings newest first
    List {
        #[arg(long)]
        since: Option<String>,
        #[arg(long)]
        limit: Option<usize>,
    },
    /// Read a transcript and stored notes (or latest)
    Show {
        id: String,
        #[arg(long)]
        from: Option<String>,
        #[arg(long)]
        to: Option<String>,
        #[arg(long)]
        speaker: Option<String>,
        #[arg(long)]
        md: bool,
        #[arg(long)]
        srt: bool,
        #[arg(long)]
        vtt: bool,
    },
    /// Topics with time spans
    Chapters { id: String },
    /// Search transcripts and notes
    Search {
        query: String,
        #[arg(long)]
        meeting: Option<String>,
        #[arg(long)]
        since: Option<String>,
        #[arg(long, default_value_t = 10)]
        limit: usize,
    },
    /// List, add, or remove meeting tags
    Tags {
        id: String,
        #[arg(long)]
        add: Vec<String>,
        #[arg(long)]
        remove: Vec<String>,
    },
    /// Export a meeting to Markdown in the meetings folder
    Export { id: String },
    /// Show export as SRT/VTT file? (prints to stdout)
    Subtitles {
        id: String,
        #[arg(long, value_enum, default_value_t = SubtitleFormat::Srt)]
        format: SubtitleFormat,
    },
    /// Start recording a meeting in the running app
    Record,
    /// Stop recording and transcribe
    Stop,
    /// Copy the latest finished meeting transcript to the clipboard
    CopyLast,
    /// Delete a finished meeting folder and its exported Markdown
    Delete { id: String },
    /// Transcribe a meeting again from saved audio in another language
    Retranscribe {
        id: String,
        #[arg(long)]
        language: Option<String>,
    },
    /// Swap a re-transcribed meeting back to the previous transcript
    RestoreTranscript { id: String },
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum SubtitleFormat {
    Srt,
    Vtt,
}

#[derive(Args, Debug)]
struct LabsArgs {
    #[command(subcommand)]
    command: LabsCmd,
}

#[derive(Subcommand, Debug)]
enum LabsCmd {
    /// List every Labs feature and whether it is on
    List,
    /// Turn a Labs feature on
    On { id: String },
    /// Turn a Labs feature off
    Off { id: String },
}

#[derive(Args, Debug)]
struct McpArgs {
    /// Read a meetings folder elsewhere instead of the configured one
    #[arg(long)]
    meetings_dir: Option<PathBuf>,
}

#[derive(Args, Debug)]
struct LogsArgs {
    #[arg(short = 'n', long, default_value_t = 50)]
    lines: usize,
    /// Read process.log instead of the event log
    #[arg(long)]
    process: bool,
}

#[derive(Args, Debug)]
struct WindowArgs {
    #[command(subcommand)]
    command: WindowCmd,
}

#[derive(Subcommand, Debug)]
enum WindowCmd {
    Show,
    Hide,
}

#[derive(Args, Debug)]
struct OnboardingArgs {
    #[command(subcommand)]
    command: OnboardingCmd,
}

#[derive(Subcommand, Debug)]
enum OnboardingCmd {
    Replay,
}

#[derive(Args, Debug)]
struct LaunchArgs {
    #[command(subcommand)]
    action: Option<LaunchAction>,
}

#[derive(Subcommand, Debug)]
enum LaunchAction {
    On,
    Off,
}

#[derive(Args, Debug)]
struct ApplyUpdateArgs {
    #[arg(long)]
    staged: PathBuf,
    #[arg(long)]
    app: PathBuf,
    #[arg(long)]
    cli: Option<PathBuf>,
    #[arg(long)]
    pid: u32,
    #[arg(long)]
    launch: PathBuf,
}

struct Ctx {
    paths: AppPaths,
    settings: Settings,
    harness: Harness,
}

impl Ctx {
    fn load() -> Result<Self> {
        let paths = AppPaths::discover()?;
        paths.ensure_dirs()?;
        let settings = Settings::load(&paths).unwrap_or_default();
        let secrets = SecretStore::new(paths.secrets_file.clone());
        let harness = Harness::new(
            settings.harness_policy(),
            secrets.load(),
            Some(paths.quota_file.clone()),
        );
        Ok(Self {
            paths,
            settings,
            harness,
        })
    }

    fn save_settings(&self) -> Result<()> {
        self.settings.save(&self.paths)?;
        // Best effort: tell a running app to reload settings.
        let _ = api_post("/settings/reload", json!({}), Duration::from_secs(3));
        Ok(())
    }

    fn history_retention(&self) -> Retention {
        self.settings.history.retention
    }

    fn history_store(&self) -> HistoryStore {
        load_pruned(
            &self.paths,
            self.history_retention(),
            self.settings.history.max_entries,
            self.settings.history.max_bytes,
        )
    }
}

fn main() {
    let cli = Cli::parse();
    match run(cli) {
        Ok(code) => std::process::exit(code),
        Err(error) => {
            eprintln!("berlivo: {error:#}");
            std::process::exit(1);
        }
    }
}

fn run(cli: Cli) -> Result<i32> {
    let json_out = cli.json;
    match cli.command {
        Command::Status => cmd_status(json_out),
        Command::Start => cmd_start(),
        Command::Quit => match api_post("/shutdown", json!({}), Duration::from_secs(10)) {
            Ok(_) => {
                if json_out {
                    println!("{}", json!({"ok": true}));
                } else {
                    println!("Berlivo is quitting.");
                }
                Ok(0)
            }
            Err(ControlError::NotRunning) => {
                if json_out {
                    println!("{}", json!({"ok": true, "running": false}));
                } else {
                    println!("Berlivo is not running.");
                }
                Ok(0)
            }
            Err(ControlError::Api(msg)) => bail!("{msg}"),
        },
        Command::Restart => {
            let _ = api_post("/shutdown", json!({}), Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(700));
            cmd_start()
        }
        Command::Dictation(args) => cmd_dictation(args, json_out),
        Command::PasteLast => cmd_paste_last(json_out),
        Command::Transcribe(args) => cmd_transcribe(args, json_out),
        Command::Settings(args) => cmd_settings(args, json_out),
        Command::Keys(args) => cmd_keys(args, json_out),
        Command::Models(args) => cmd_models(args, json_out),
        Command::Quota(args) => cmd_quota(args, json_out),
        Command::Vocabulary(args) => cmd_vocabulary(args, json_out),
        Command::History(args) => cmd_history(args, json_out),
        Command::Meetings(args) => cmd_meetings(args, json_out),
        Command::Labs(args) => cmd_labs(args, json_out),
        Command::Mcp(args) => cmd_mcp(args),
        Command::Logs(args) => cmd_logs(args),
        Command::Window(args) => cmd_window(args, json_out),
        Command::Onboarding(args) => cmd_onboarding(args, json_out),
        Command::CheckForUpdates => cmd_check_updates(json_out),
        Command::LaunchAtLogin(args) => cmd_launch(args, json_out),
        Command::Devices => cmd_devices(json_out),
        Command::ApplyUpdate(args) => cmd_apply_update(args),
    }
}

// ---------------------------------------------------------------------------
// Local API client

enum ControlError {
    NotRunning,
    Api(String),
}

#[derive(serde::Deserialize)]
struct ApiInfo {
    port: u16,
    token: String,
}

fn read_api_info(paths: &AppPaths) -> Option<ApiInfo> {
    let text = std::fs::read_to_string(&paths.local_api_file).ok()?;
    serde_json::from_str(&text).ok()
}

fn api_request(
    method: &str,
    path: &str,
    body: Value,
    timeout: Duration,
) -> Result<Value, ControlError> {
    let paths = AppPaths::discover().map_err(|e| ControlError::Api(e.to_string()))?;
    let info = read_api_info(&paths).ok_or(ControlError::NotRunning)?;
    let client = reqwest::blocking::Client::builder()
        .timeout(timeout)
        .connect_timeout(Duration::from_secs(2))
        .build()
        .map_err(|e| ControlError::Api(e.to_string()))?;
    let url = format!("http://127.0.0.1:{}{}", info.port, path);
    let request = match method {
        "GET" => client
            .get(&url)
            .header("Authorization", format!("Bearer {}", info.token)),
        "POST" => client
            .post(&url)
            .header("Authorization", format!("Bearer {}", info.token))
            .header("Content-Type", "application/json")
            .body(body.to_string()),
        _ => return Err(ControlError::Api("unsupported method".into())),
    };
    let response = request.send().map_err(|e| {
        if e.is_connect() {
            ControlError::NotRunning
        } else if e.is_timeout() {
            ControlError::Api("request to Berlivo timed out".into())
        } else {
            ControlError::Api(e.to_string())
        }
    })?;
    let status = response.status();
    let text = response.text().unwrap_or_default();
    if status.as_u16() == 401 || status.as_u16() == 403 {
        return Err(ControlError::Api("local API rejected the token".into()));
    }
    let value: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({"error": text}));
    if status.is_success() {
        Ok(value)
    } else {
        Err(ControlError::Api(
            value
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("local API request failed")
                .to_owned(),
        ))
    }
}

fn api_post(path: &str, body: Value, timeout: Duration) -> Result<Value, ControlError> {
    api_request("POST", path, body, timeout)
}

fn api_get(path: &str, timeout: Duration) -> Result<Value, ControlError> {
    api_request("GET", path, Value::Null, timeout)
}

// ---------------------------------------------------------------------------
// Status / start / window

fn cmd_status(json_out: bool) -> Result<i32> {
    match api_get("/status", Duration::from_secs(5)) {
        Ok(value) => {
            if json_out {
                println!("{}", serde_json::to_string_pretty(&value)?);
            } else {
                let state = value.get("state").and_then(Value::as_str).unwrap_or("idle");
                let provider = value
                    .pointer("/model/provider")
                    .and_then(Value::as_str)
                    .unwrap_or("-");
                let model = value
                    .pointer("/model/name")
                    .and_then(Value::as_str)
                    .unwrap_or("-");
                println!("Berlivo {VERSION} — {state}");
                println!("Speech model: {provider} / {model}");
                if let Some(last) = value
                    .pointer("/last_dictation/words")
                    .and_then(Value::as_u64)
                {
                    println!("Last dictation: {last} words");
                }
                if let Some(meeting) = value.get("meeting").and_then(Value::as_str) {
                    println!("Meeting: {meeting}");
                }
            }
            Ok(0)
        }
        Err(ControlError::NotRunning) => {
            if json_out {
                println!("{}", json!({"version": VERSION, "running": false}));
                Ok(0)
            } else {
                eprintln!("Berlivo isn't running.");
                Ok(EXIT_NOT_RUNNING)
            }
        }
        Err(ControlError::Api(message)) => bail!("{message}"),
    }
}

fn app_executable() -> Result<PathBuf> {
    if let Ok(path) = std::env::var("BERLIVO_APP_EXE") {
        let path = PathBuf::from(path);
        if path.exists() {
            return Ok(path);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        let sibling = exe.with_file_name("berlivo-app.exe");
        if sibling.exists() {
            return Ok(sibling);
        }
    }
    let installed = updates::default_install_dir().join("berlivo-app.exe");
    if installed.exists() {
        return Ok(installed);
    }
    bail!("could not find berlivo-app.exe (build it or run the installer)")
}

fn cmd_start() -> Result<i32> {
    if api_get("/status", Duration::from_secs(2)).is_ok() {
        println!("Berlivo is already running.");
        return Ok(0);
    }
    let app = app_executable()?;
    let mut command = std::process::Command::new(&app);
    command.arg("--hidden");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0000_0008); // DETACHED_PROCESS
    }
    command
        .spawn()
        .with_context(|| format!("starting {}", app.display()))?;
    let deadline = Instant::now() + Duration::from_secs(12);
    while Instant::now() < deadline {
        if api_get("/status", Duration::from_secs(1)).is_ok() {
            println!("Berlivo is running.");
            return Ok(0);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    bail!("Berlivo did not answer within 12 seconds")
}

fn cmd_window(args: WindowArgs, json_out: bool) -> Result<i32> {
    let action = match args.command {
        WindowCmd::Show => "show",
        WindowCmd::Hide => "hide",
    };
    match api_post("/window", json!({"action": action}), Duration::from_secs(5)) {
        Ok(value) => {
            if json_out {
                println!("{}", value);
            } else {
                println!("Window {action}.");
            }
            Ok(0)
        }
        Err(ControlError::NotRunning) => {
            eprintln!("Berlivo isn't running.");
            Ok(EXIT_NOT_RUNNING)
        }
        Err(ControlError::Api(message)) => bail!("{message}"),
    }
}

fn cmd_onboarding(args: OnboardingArgs, json_out: bool) -> Result<i32> {
    match args.command {
        OnboardingCmd::Replay => {
            let mut ctx = Ctx::load()?;
            ctx.settings.general.onboarding_complete = false;
            ctx.save_settings()?;
            match api_post("/onboarding", json!({}), Duration::from_secs(5)) {
                Ok(_) => {}
                Err(ControlError::NotRunning) => {}
                Err(ControlError::Api(message)) => bail!("{message}"),
            }
            if json_out {
                println!("{}", json!({"ok": true}));
            } else {
                println!("Onboarding will show the next time the window opens.");
            }
            Ok(0)
        }
    }
}

// ---------------------------------------------------------------------------
// Dictation control

fn cmd_dictation(args: DictationArgs, json_out: bool) -> Result<i32> {
    let action = match args.action {
        DictationAction::Start => "start",
        DictationAction::Stop => "stop",
        DictationAction::Toggle => "toggle",
        DictationAction::Cancel => "cancel",
    };
    let mut body = json!({"action": action, "print": args.print, "raw": args.raw});
    if let Some(lang) = &args.language {
        body["language"] = json!(lang);
    }
    if let Some(model) = &args.model {
        body["model"] = json!(model);
    }
    let timeout = if action == "stop" {
        Duration::from_secs(240)
    } else {
        Duration::from_secs(10)
    };
    match api_post("/dictation", body, timeout) {
        Ok(value) => {
            if value.get("ok").and_then(Value::as_bool) == Some(false) {
                if json_out {
                    println!("{}", serde_json::to_string_pretty(&value)?);
                } else {
                    eprintln!(
                        "berlivo: {}",
                        value
                            .get("error")
                            .and_then(Value::as_str)
                            .unwrap_or("dictation failed")
                    );
                }
                return Ok(1);
            }
            if json_out {
                println!("{}", serde_json::to_string_pretty(&value)?);
            } else if let Some(text) = value.get("text").and_then(Value::as_str) {
                if text.is_empty() {
                    return Ok(EXIT_NO_SPEECH);
                }
                println!("{text}");
            } else {
                let status = value.get("status").and_then(Value::as_str).unwrap_or("ok");
                println!("{status}");
            }
            if value
                .get("no_speech")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                return Ok(EXIT_NO_SPEECH);
            }
            Ok(0)
        }
        Err(ControlError::NotRunning) => {
            eprintln!("Berlivo isn't running. Start it with `berlivo start` or open the app.");
            Ok(EXIT_NOT_RUNNING)
        }
        Err(ControlError::Api(message)) => {
            eprintln!("berlivo: {message}");
            Ok(1)
        }
    }
}

fn cmd_paste_last(json_out: bool) -> Result<i32> {
    match api_post("/paste-last", json!({}), Duration::from_secs(10)) {
        Ok(value) => {
            if json_out {
                println!("{}", value);
            } else {
                println!("Pasted the last dictation.");
            }
            Ok(0)
        }
        Err(ControlError::NotRunning) => {
            eprintln!("Berlivo isn't running.");
            Ok(EXIT_NOT_RUNNING)
        }
        Err(ControlError::Api(message)) => {
            eprintln!("berlivo: {message}");
            Ok(1)
        }
    }
}

// ---------------------------------------------------------------------------
// Direct transcription

fn cmd_transcribe(args: TranscribeArgs, json_out: bool) -> Result<i32> {
    let ctx = Ctx::load()?;
    let wav = audio::file_to_wav_16k(&args.file)?;
    let decoded = audio::decode_wav(&wav)?;
    let mut samples = decoded.samples;
    let sr = decoded.sample_rate;
    if ctx.settings.labs.skip_pauses {
        let (short, _) = audio::shorten_pauses(&samples, sr, 0.004, 250);
        samples = short;
    }
    let wav_bytes = if ctx.settings.labs.skip_pauses {
        audio::encode_wav(&samples, sr)?
    } else {
        wav
    };
    let duration_ms = samples.len() as u64 * 1000 / u64::from(sr.max(1));
    let mut policy = ctx.settings.harness_policy();
    if let Some(provider) = &args.provider {
        let provider: ProviderId = provider.parse().map_err(|e| anyhow::anyhow!("{e}"))?;
        let model = match provider {
            ProviderId::Gemini => ctx.settings.providers.gemini.default_speech_model.clone(),
            ProviderId::Groq => ctx.settings.providers.groq.default_speech_model.clone(),
            ProviderId::Custom(_) => bail!("only groq and gemini are supported"),
        };
        policy.selected = ModelSelection::new(provider, model);
    }
    if let Some(model) = &args.model {
        let selection = if model.contains('/') {
            parse_model_key(model)
                .with_context(|| format!("invalid model {model:?}; expected provider/model"))?
        } else if let Some(sel) = parse_model_key(model) {
            sel
        } else {
            let provider = if model.starts_with("gemini") {
                ProviderId::Gemini
            } else {
                ProviderId::Groq
            };
            ModelSelection::new(provider, model.clone())
        };
        policy.selected = selection;
    }
    if args.smart {
        policy.selected = ModelSelection::new(
            ProviderId::Gemini,
            ctx.settings.providers.gemini.default_speech_model.clone(),
        );
        policy.fallback_chain = vec![ProviderId::Gemini];
    }
    ctx.harness.set_policy(policy);
    let language = args
        .language
        .clone()
        .unwrap_or_else(|| ctx.settings.general.language.clone());
    let vocabulary: Vec<String> = ctx
        .settings
        .vocabulary
        .iter()
        .map(|v| v.term.clone())
        .collect();
    let request = SttRequest {
        audio: wav_bytes,
        filename: args
            .file
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("audio.wav")
            .into(),
        model: String::new(),
        language: if language.eq_ignore_ascii_case("auto") {
            None
        } else {
            Some(language)
        },
        language_hints: Vec::new(),
        prompt: None,
        vocabulary,
        timestamps: args.timestamps || json_out,
        diarize: false,
        mode: if args.smart {
            TranscriptionMode::Smart
        } else {
            TranscriptionMode::Verbatim
        },
        duration_ms,
    };
    match ctx.harness.transcribe(request) {
        Ok(outcome) => {
            if outcome.result.text.trim().is_empty() {
                if json_out {
                    println!(
                        "{}",
                        json!({"error": "no speech heard", "exit_code": EXIT_NO_SPEECH})
                    );
                }
                return Ok(EXIT_NO_SPEECH);
            }
            if let Some(output) = &args.output {
                std::fs::write(output, format!("{}\n", outcome.result.text))?;
            }
            if json_out {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "version": 1,
                        "text": outcome.result.text,
                        "language": outcome.result.language,
                        "provider": outcome.result.provider,
                        "model": outcome.result.model,
                        "latency_ms": outcome.result.latency_ms,
                        "used_fallback": outcome.used_fallback,
                        "route": outcome.route,
                        "attempts": outcome.attempts,
                        "words": outcome.result.words,
                        "segments": outcome.result.segments,
                        "usage": outcome.result.usage,
                    }))?
                );
            } else {
                println!("{}", outcome.result.text);
            }
            Ok(0)
        }
        Err(error) => {
            if json_out {
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &json!({"error": error.to_string(), "attempts": error.attempts})
                    )?
                );
            } else {
                eprintln!("berlivo: {error}");
            }
            Ok(1)
        }
    }
}

// ---------------------------------------------------------------------------
// Settings, keys, models, quota

fn cmd_settings(args: SettingsArgs, json_out: bool) -> Result<i32> {
    let mut ctx = Ctx::load()?;
    match args.command {
        SettingsCmd::List => {
            let catalog = setting_catalog(&ctx.settings);
            if json_out {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "version": 1,
                        "status": "settings",
                        "settings": catalog,
                    }))?
                );
            } else {
                for item in catalog {
                    println!("{} = {}", item.key, compact_value(&item.value));
                }
            }
        }
        SettingsCmd::Get { key } => {
            let value = ctx.settings.get_path(&key)?;
            if json_out {
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &json!({"version": 1, "key": key, "value": value})
                    )?
                );
            } else {
                println!("{}", compact_value(&value));
            }
        }
        SettingsCmd::Set { key, value } => {
            ctx.settings.set_path(&key, Value::String(value))?;
            ctx.save_settings()?;
            let stored = ctx.settings.get_path(&key)?;
            if json_out {
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &json!({"version": 1, "key": key, "value": stored})
                    )?
                );
            } else {
                println!("{key} = {}", compact_value(&stored));
            }
        }
    }
    Ok(0)
}

fn compact_value(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Null => "null".into(),
        other => other.to_string(),
    }
}

fn cmd_keys(args: KeysArgs, json_out: bool) -> Result<i32> {
    let paths = AppPaths::discover()?;
    paths.ensure_dirs()?;
    let store = SecretStore::new(paths.secrets_file.clone());
    let reload = |json_out: bool, message: &str| {
        let _ = api_post("/settings/reload", json!({}), Duration::from_secs(3));
        if json_out {
            println!("{}", message);
        }
    };
    match args.command {
        KeysCmd::Status => {
            let secrets = store.load();
            let rows: Vec<Value> = ProviderId::BUILTIN
                .iter()
                .map(|p| {
                    let status = secrets.status(p.clone());
                    json!({"provider": p, "configured": status.configured, "masked": status.masked})
                })
                .collect();
            if json_out {
                println!("{}", serde_json::to_string_pretty(&json!({"keys": rows}))?);
            } else {
                for row in rows {
                    println!(
                        "{}: {}",
                        row["provider"].as_str().unwrap_or("?"),
                        if row["configured"].as_bool().unwrap_or(false) {
                            row["masked"].as_str().unwrap_or("configured")
                        } else {
                            "not configured"
                        }
                    );
                }
            }
        }
        KeysCmd::Set { provider, value } => {
            let provider: ProviderId = provider.parse().map_err(|e| anyhow::anyhow!("{e}"))?;
            if !matches!(provider, ProviderId::Groq | ProviderId::Gemini) {
                bail!("only groq and gemini are supported");
            }
            let value = match value {
                Some(v) => v,
                None => {
                    eprint!(
                        "Paste the {} API key (input hidden from logs): ",
                        provider.display_name()
                    );
                    std::io::stderr().flush().ok();
                    let mut line = String::new();
                    std::io::stdin().lock().read_line(&mut line)?;
                    line
                }
            };
            let value = value.trim();
            if value.is_empty() {
                bail!("empty API key");
            }
            let mut secrets = store.load();
            secrets.set_key(provider.clone(), Some(value));
            store.save(&secrets)?;
            let _ = api_post("/settings/reload", json!({}), Duration::from_secs(3));
            let status = secrets.status(provider.clone());
            if json_out {
                println!(
                    "{}",
                    json!({"ok": true, "provider": provider.as_str(), "masked": status.masked, "configured": true})
                );
            } else {
                println!("Saved {} key ({}).", provider.display_name(), status.masked);
            }
        }
        KeysCmd::ImportEnv => {
            let imported = store.import_env()?;
            let _ = api_post("/settings/reload", json!({}), Duration::from_secs(3));
            let names: Vec<&str> = imported.iter().map(ProviderId::as_str).collect();
            let _ = reload;
            if json_out {
                println!("{}", json!({"ok": true, "imported": names}));
            } else {
                println!("Imported keys: {}", names.join(", "));
            }
        }
        KeysCmd::ImportDotenv { path } => {
            let imported = store.import_dotenv(&path)?;
            let _ = api_post("/settings/reload", json!({}), Duration::from_secs(3));
            let names: Vec<&str> = imported.iter().map(ProviderId::as_str).collect();
            if json_out {
                println!("{}", json!({"ok": true, "imported": names}));
            } else {
                println!("Imported keys: {}", names.join(", "));
            }
        }
    }
    Ok(0)
}

fn cmd_models(args: ModelsArgs, json_out: bool) -> Result<i32> {
    let ctx = Ctx::load()?;
    match args.command {
        ModelsCmd::List => {
            let policy = ctx.settings.harness_policy();
            let catalog = speech_catalog();
            if json_out {
                let items: Vec<Value> = catalog
                    .iter()
                    .map(|m| {
                        json!({
                            "key": m.key(),
                            "provider": m.provider,
                            "id": m.id,
                            "name": m.name,
                            "description": m.description,
                            "selected": policy.selected.provider == m.provider && policy.selected.model == m.id,
                            "fallback_model": policy.model_for(&m.provider) == m.id,
                            "supports_vocabulary": m.supports_vocabulary,
                            "supports_timestamps": m.supports_timestamps,
                            "supports_diarization": m.supports_diarization,
                            "supports_code_switching": m.supports_code_switching,
                            "speed": m.speed_label,
                            "quality": m.quality_label,
                        })
                    })
                    .collect();
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "version": 1,
                        "status": "models",
                        "selected": policy.selected.key(),
                        "smart_code_switch": policy.smart_code_switch,
                        "fallback_chain": policy.fallback_chain,
                        "models": items,
                    }))?
                );
            } else {
                for m in catalog {
                    let marker = if policy.selected.provider == m.provider
                        && policy.selected.model == m.id
                    {
                        "*"
                    } else {
                        " "
                    };
                    println!(
                        "{marker} {:<38} {:<22} {}",
                        m.key(),
                        m.quality_label,
                        m.description
                    );
                }
                println!(
                    "\nRouting: selected {}{}, fallback {:?}, smart code-switching {}",
                    policy.selected.key(),
                    if policy.smart_code_switch {
                        " (Auto -> Gemini first)"
                    } else {
                        ""
                    },
                    policy.fallback_chain,
                    policy.smart_code_switch
                );
            }
        }
        ModelsCmd::Refresh => {
            let mut result = serde_json::Map::new();
            for provider in ProviderId::BUILTIN {
                match ctx.harness.list_models(&provider) {
                    Ok(models) => {
                        let speech: Vec<&str> = models
                            .iter()
                            .filter(|m| m.kind == "speech")
                            .map(|m| m.id.as_str())
                            .collect();
                        let llm: Vec<&str> = models
                            .iter()
                            .filter(|m| m.kind == "llm")
                            .map(|m| m.id.as_str())
                            .collect();
                        result.insert(
                            provider.as_str().to_owned(),
                            json!({"ok": true, "total": models.len(), "speech": speech, "llm_count": llm.len(), "llm_sample": llm.iter().take(8).collect::<Vec<_>>()}),
                        );
                    }
                    Err(error) => {
                        result.insert(
                            provider.as_str().to_owned(),
                            json!({"ok": false, "error": error.to_string()}),
                        );
                    }
                }
            }
            if json_out {
                println!("{}", serde_json::to_string_pretty(&Value::Object(result))?);
            } else {
                for (provider, value) in &result {
                    if value["ok"].as_bool().unwrap_or(false) {
                        println!(
                            "{provider}: {} models visible; speech: {}",
                            value["total"],
                            value["speech"]
                                .as_array()
                                .map(|a| a
                                    .iter()
                                    .filter_map(Value::as_str)
                                    .collect::<Vec<_>>()
                                    .join(", "))
                                .unwrap_or_default()
                        );
                    } else {
                        println!(
                            "{provider}: {}",
                            value["error"].as_str().unwrap_or("failed")
                        );
                    }
                }
            }
        }
    }
    Ok(0)
}

fn cmd_quota(args: QuotaArgs, json_out: bool) -> Result<i32> {
    let ctx = Ctx::load()?;
    let snapshots = if args.cached {
        ctx.harness.all_snapshots()
    } else {
        let reports = ctx.harness.refresh_quota();
        if json_out {
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({"reports": reports}))?
            );
            return Ok(0);
        }
        for report in &reports {
            println!(
                "{}: key {} — {}",
                report.provider.display_name(),
                if report.key_ok { "OK" } else { "failed" },
                report.detail
            );
            print_snapshot(&report.snapshot);
        }
        return Ok(0);
    };
    if json_out {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({"snapshots": snapshots}))?
        );
    } else if snapshots.is_empty() {
        println!("No quota snapshots yet. Run `berlivo quota` to refresh.");
    } else {
        for snapshot in &snapshots {
            print_snapshot(snapshot);
        }
    }
    Ok(0)
}

fn print_snapshot(snapshot: &berlivo_core::provider::QuotaSnapshot) {
    let source = match snapshot.source {
        QuotaSource::Headers => "live headers",
        QuotaSource::LocalEstimate => "local estimate from published limits",
        QuotaSource::RateLimited => "rate limited",
        QuotaSource::Unavailable => "unavailable",
    };
    println!("  {} quota ({source}):", snapshot.provider.display_name());
    for window in &snapshot.windows {
        let limit = window
            .limit
            .map(|v| format!("{v:.0}"))
            .unwrap_or_else(|| "?".into());
        let remaining = window
            .remaining
            .map(|v| format!("{v:.0}"))
            .unwrap_or_else(|| "?".into());
        println!(
            "    {:<22} {remaining:>8} / {limit:<8} {unit} {} {}",
            window.name,
            window
                .reset
                .as_deref()
                .map(|r| format!("(reset {r})"))
                .unwrap_or_default(),
            if window.estimated { "[estimated]" } else { "" },
            unit = window.unit,
        );
    }
    if !snapshot.note.is_empty() {
        println!("    {}", snapshot.note);
    }
}

// ---------------------------------------------------------------------------
// Vocabulary

fn parse_sounds_like(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

fn cmd_vocabulary(args: VocabArgs, json_out: bool) -> Result<i32> {
    let mut ctx = Ctx::load()?;
    match args.command {
        VocabCmd::List => {
            if json_out {
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &json!({"version": 1, "status": "vocabulary", "entries": ctx.settings.vocabulary})
                    )?
                );
            } else if ctx.settings.vocabulary.is_empty() {
                println!("No vocabulary terms yet.");
            } else {
                for entry in &ctx.settings.vocabulary {
                    if entry.sounds_like.is_empty() {
                        println!("{}", entry.term);
                    } else {
                        println!(
                            "{}  (sounds like: {})",
                            entry.term,
                            entry.sounds_like.join(", ")
                        );
                    }
                }
            }
        }
        VocabCmd::Add { term, sounds_like } => {
            let spellings = sounds_like
                .as_deref()
                .map(parse_sounds_like)
                .unwrap_or_default();
            let changed = ctx.settings.add_vocabulary(&term, &spellings);
            if changed {
                ctx.save_settings()?;
            }
            if json_out {
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &json!({"version": 1, "status": "vocabulary", "changed": changed, "entries": ctx.settings.vocabulary})
                    )?
                );
            } else {
                println!(
                    "{}",
                    if changed {
                        format!("Added or updated {}.", term.trim())
                    } else {
                        format!("{} was already listed; nothing changed.", term.trim())
                    }
                );
            }
        }
        VocabCmd::Remove { term } => {
            let removed = ctx.settings.remove_vocabulary(&term);
            if removed {
                ctx.save_settings()?;
            }
            if json_out {
                println!(
                    "{}",
                    json!({"version": 1, "status": "vocabulary", "removed": removed})
                );
            } else {
                println!(
                    "{}",
                    if removed {
                        format!("Removed {term}.")
                    } else {
                        format!("{term} was not listed.")
                    }
                );
            }
        }
        VocabCmd::Export { path } => {
            let text = berlivo_core::vocab::export_csv(&ctx.settings.vocabulary);
            std::fs::write(&path, text).with_context(|| format!("writing {}", path.display()))?;
            if json_out {
                println!("{}", json!({"ok": true, "path": path}));
            } else {
                println!(
                    "Exported {} terms to {}.",
                    ctx.settings.vocabulary.len(),
                    path.display()
                );
            }
        }
        VocabCmd::Import { path } => {
            let text = std::fs::read_to_string(&path)
                .with_context(|| format!("reading {}", path.display()))?;
            let entries = berlivo_core::vocab::parse_csv(&text);
            let mut changed = false;
            for entry in &entries {
                changed |= ctx.settings.add_vocabulary(&entry.term, &entry.sounds_like);
            }
            if changed {
                ctx.save_settings()?;
            }
            if json_out {
                println!(
                    "{}",
                    json!({"ok": true, "imported": entries.len(), "changed": changed, "total": ctx.settings.vocabulary.len()})
                );
            } else {
                println!(
                    "Imported {} terms ({} total).",
                    entries.len(),
                    ctx.settings.vocabulary.len()
                );
            }
        }
    }
    Ok(0)
}

// ---------------------------------------------------------------------------
// History

fn build_history_query(filter: &HistoryFilterArgs) -> HistoryQuery {
    let now = now_ms();
    HistoryQuery {
        since_ms: filter.since.as_deref().and_then(|s| parse_since(s, now)),
        until_ms: filter.until.as_deref().and_then(parse_until),
        application: filter.app.clone(),
        grep: filter.grep.clone(),
        search: filter.search.clone(),
        limit: Some(filter.limit),
        oldest_first: filter.oldest_first,
    }
}

fn cmd_history(args: HistoryArgs, json_out: bool) -> Result<i32> {
    let ctx = Ctx::load()?;
    match args.command {
        Some(HistoryCmd::Clear { yes }) => {
            if !yes {
                bail!("clearing history is permanent; pass --yes to confirm");
            }
            let cleared = match api_post("/history/clear", json!({}), Duration::from_secs(10)) {
                Ok(value) => value.get("cleared").and_then(Value::as_u64).unwrap_or(0),
                Err(ControlError::NotRunning) => {
                    let mut store = ctx.history_store();
                    let count = store.entries.len() as u64;
                    store.clear();
                    store.save(ctx.history_retention())?;
                    count
                }
                Err(ControlError::Api(message)) => bail!("{message}"),
            };
            if json_out {
                println!("{}", json!({"ok": true, "cleared": cleared}));
            } else {
                println!("Cleared {cleared} dictation(s).");
            }
            Ok(0)
        }
        Some(HistoryCmd::Stats { since }) => {
            if ctx.settings.lab_enabled("history-stats") != Some(true) {
                eprintln!("berlivo: Dictation stats are a Labs feature and are off. Turn them on with `berlivo labs on history-stats`.");
                return Ok(1);
            }
            let now = now_ms();
            let since_ms = parse_since(&since, now).context("invalid --since value")?;
            let store = ctx.history_store();
            let stats = store.stats(since_ms, now, ctx.settings.general.typing_wpm);
            if json_out {
                println!("{}", serde_json::to_string_pretty(&stats)?);
            } else {
                println!("Dictations: {}", stats.total_dictations);
                println!("Words: {} (avg {:.1})", stats.total_words, stats.avg_words);
                println!(
                    "Speaking speed: {:.0} wpm; typing baseline {} wpm",
                    stats.speaking_wpm, stats.typing_wpm
                );
                println!("Time saved: {:.1} minutes", stats.time_saved_minutes);
                println!(
                    "Current streak: {} days; longest: {}",
                    stats.current_streak, stats.longest_streak
                );
                if let Some(hour) = stats.peak_hour {
                    println!("Peak hour: {hour:02}:00");
                }
                if let Some((app, count)) = stats.top_apps.first() {
                    println!("Top app: {app} ({count})");
                }
            }
            Ok(0)
        }
        None => {
            let store = ctx.history_store();
            let query = build_history_query(&args.filter);
            let entries = store.query(&query);
            let truncated =
                entries.len() >= args.filter.limit && store.entries.len() > entries.len();
            if json_out {
                let rows: Vec<Value> = entries
                    .iter()
                    .map(|e| history_entry_json(e, args.filter.raw))
                    .collect();
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "version": 1,
                        "retention": retention_label(ctx.history_retention()),
                        "entries": rows,
                        "truncated": truncated,
                    }))?
                );
            } else {
                for entry in entries {
                    println!(
                        "#{} [{}] {} ({})",
                        entry.id,
                        format_local(entry.timestamp_ms),
                        entry.final_text,
                        if entry.application.is_empty() {
                            "unknown"
                        } else {
                            &entry.application
                        }
                    );
                }
            }
            Ok(0)
        }
    }
}

fn history_entry_json(entry: &berlivo_core::history::HistoryEntry, raw: bool) -> Value {
    let mut value = json!({
        "id": entry.id,
        "timestamp_ms": entry.timestamp_ms,
        "application": entry.application,
        "mode": entry.mode,
        "kind": entry.kind,
        "final_text": entry.final_text,
        "duration_ms": entry.duration_ms,
        "latency_ms": entry.latency_ms,
        "used_fallback": entry.used_fallback,
        "provider": entry.provider,
        "model": entry.model,
        "language": entry.language,
        "recording": entry.recording,
    });
    if raw {
        value["raw_text"] = json!(entry.raw_text);
    }
    value
}

fn retention_label(retention: Retention) -> &'static str {
    match retention {
        Retention::Off => "off",
        Retention::Day => "day",
        Retention::Week => "week",
        Retention::Month => "month",
        Retention::Forever => "forever",
    }
}

// ---------------------------------------------------------------------------
// Meetings

fn meeting_json(m: &Meeting) -> Value {
    let mut participants: Vec<String> = Vec::new();
    for seg in &m.segments {
        if !participants.contains(&seg.speaker) {
            participants.push(seg.speaker.clone());
        }
    }
    json!({
        "id": m.id,
        "title": m.title,
        "started_at_ms": m.started_at_ms,
        "ended_at_ms": m.ended_at_ms,
        "duration_ms": m.duration_ms,
        "duration": m.duration_label(),
        "status": format!("{:?}", m.status).to_lowercase(),
        "language": m.language,
        "source": m.source,
        "provider": m.provider,
        "model": m.model,
        "tags": m.tags,
        "notes": m.notes,
        "summary": m.summary,
        "chapters": m.chapters,
        "participants": participants,
        "transcript_kind": if m.segments.is_empty() { "none" } else { "final" },
        "has_audio": m.audio_retained,
        "exported_files": m.exported_files,
    })
}

fn cmd_meetings(args: MeetingsArgs, json_out: bool) -> Result<i32> {
    let mut ctx = Ctx::load()?;
    let meetings_dir = ctx.settings.meetings_dir(&ctx.paths);
    let mut store = MeetingStore::load(&meetings_dir);
    // Retention sweep keeps storage bounded; exported Markdown is never touched.
    let now = now_ms();
    store.prune(
        ctx.settings.meetings.retention,
        ctx.settings.meetings.audio_retention,
        now,
    );
    match args.command {
        MeetingsCmd::List { since, limit } => {
            let since_ms = since.as_deref().and_then(parse_meeting_since);
            let mut rows = store.list(since_ms, true);
            if let Some(limit) = limit {
                rows.truncate(limit);
            }
            if json_out {
                let items: Vec<Value> = rows.iter().map(meeting_json).collect();
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &json!({"version": 1, "meetings": items, "skipped": [], "truncated": false})
                    )?
                );
            } else if rows.is_empty() {
                println!("No meetings recorded yet.");
            } else {
                for m in rows {
                    println!(
                        "{}  {}  {}  {}",
                        m.id,
                        format_local(m.started_at_ms),
                        m.duration_label(),
                        m.title
                    );
                }
            }
            Ok(0)
        }
        MeetingsCmd::Show {
            id,
            from,
            to,
            speaker,
            md,
            srt,
            vtt,
        } => {
            let m = store
                .find(&id)
                .with_context(|| format!("meeting not found: {id}"))?
                .clone();
            if srt {
                print!("{}", to_srt(&m));
            } else if vtt {
                print!("{}", to_vtt(&m));
            } else if md {
                if let Some(from) = from.as_deref().and_then(parse_clock_ms) {
                    let to_ms = to
                        .as_deref()
                        .and_then(parse_clock_ms)
                        .unwrap_or(m.duration_ms);
                    print!(
                        "{}",
                        transcript_range_markdown(&m, from, to_ms, speaker.as_deref())
                    );
                } else {
                    print!(
                        "{}",
                        to_markdown(&m, ctx.settings.meetings.tags_enabled, None)
                    );
                }
            } else if json_out {
                let mut value = meeting_json(&m);
                value["segments"] = json!(m.segments);
                value["previous"] = json!(m.previous);
                println!("{}", serde_json::to_string_pretty(&value)?);
            } else {
                println!("# {} ({})", m.title, m.duration_label());
                if let Some(notes) = &m.notes {
                    println!("Notes: {notes}\n");
                }
                for seg in &m.segments {
                    println!(
                        "[{}] {}: {}",
                        format_clock(seg.start_ms),
                        seg.speaker,
                        seg.text
                    );
                }
            }
            Ok(0)
        }
        MeetingsCmd::Chapters { id } => {
            let m = store
                .find(&id)
                .with_context(|| format!("meeting not found: {id}"))?;
            if json_out {
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &json!({"meeting_id": m.id, "chapters": m.chapters})
                    )?
                );
            } else if m.chapters.is_empty() {
                println!("No chapters for this meeting.");
            } else {
                for c in &m.chapters {
                    println!("{}  {} — {}", format_clock(c.start_ms), c.title, c.summary);
                }
            }
            Ok(0)
        }
        MeetingsCmd::Search {
            query,
            meeting,
            since,
            limit,
        } => {
            let since_ms = since.as_deref().and_then(parse_meeting_since);
            let hits: Vec<SearchHit> = store
                .search(&query, meeting.as_deref(), 100)
                .into_iter()
                .filter(|h| {
                    since_ms.is_none_or(|s| {
                        store
                            .get(&h.meeting_id)
                            .is_some_and(|m| m.started_at_ms >= s)
                    })
                })
                .take(limit)
                .collect();
            if json_out {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({"hits": hits, "count": hits.len()}))?
                );
            } else if hits.is_empty() {
                println!("No matches.");
            } else {
                for hit in hits {
                    println!(
                        "{} [{}] {} ({:.1})\n  {}\n",
                        hit.meeting_id,
                        format_clock(hit.offset_ms),
                        hit.title,
                        hit.score,
                        hit.snippet
                    );
                }
            }
            Ok(0)
        }
        MeetingsCmd::Tags { id, add, remove } => {
            let mut m = store
                .find(&id)
                .with_context(|| format!("meeting not found: {id}"))?
                .clone();
            for tag in &add {
                let tag = tag.trim();
                if !tag.is_empty() && !m.tags.iter().any(|t| t.eq_ignore_ascii_case(tag)) {
                    m.tags.push(tag.to_owned());
                }
            }
            for tag in &remove {
                m.tags.retain(|t| !t.eq_ignore_ascii_case(tag.trim()));
            }
            if !add.is_empty() || !remove.is_empty() {
                store.upsert(m.clone())?;
            }
            if json_out {
                println!("{}", json!({"meeting_id": m.id, "tags": m.tags}));
            } else {
                println!(
                    "{}",
                    if m.tags.is_empty() {
                        "(no tags)".to_owned()
                    } else {
                        m.tags.join(", ")
                    }
                );
            }
            Ok(0)
        }
        MeetingsCmd::Export { id } => {
            let path = export_markdown(&mut store, &id, &ctx.settings)?;
            if json_out {
                println!("{}", json!({"ok": true, "path": path}));
            } else {
                println!("Exported to {}", path.display());
            }
            Ok(0)
        }
        MeetingsCmd::Subtitles { id, format } => {
            let m = store
                .find(&id)
                .with_context(|| format!("meeting not found: {id}"))?;
            match format {
                SubtitleFormat::Srt => print!("{}", to_srt(m)),
                SubtitleFormat::Vtt => print!("{}", to_vtt(m)),
            }
            Ok(0)
        }
        MeetingsCmd::Record => meeting_control("record", json_out),
        MeetingsCmd::Stop => meeting_control("stop", json_out),
        MeetingsCmd::CopyLast => meeting_control("copy-last", json_out),
        MeetingsCmd::Delete { id } => {
            match store.delete(&id)? {
                Some(m) => {
                    if json_out {
                        println!("{}", json!({"ok": true, "deleted": m.id}));
                    } else {
                        println!("Deleted meeting {} and its exported Markdown.", m.id);
                    }
                }
                None => bail!("meeting not found: {id}"),
            }
            Ok(0)
        }
        MeetingsCmd::Retranscribe { id, language } => {
            cmd_meeting_retranscribe(&mut ctx, &mut store, &id, language, json_out)
        }
        MeetingsCmd::RestoreTranscript { id } => {
            let mut m = store
                .find(&id)
                .with_context(|| format!("meeting not found: {id}"))?
                .clone();
            let Some(previous) = m.previous.take() else {
                bail!("meeting {id} has no previous transcript to restore");
            };
            let current = TranscriptSnapshot {
                segments: std::mem::take(&mut m.segments),
                language: std::mem::replace(&mut m.language, previous.language.clone()),
                provider: m
                    .provider
                    .replace(previous.provider.clone().unwrap_or_default()),
                model: m.model.replace(previous.model.clone().unwrap_or_default()),
                notes: m.notes.replace(previous.notes.clone().unwrap_or_default()),
                summary: m.summary.clone(),
                chapters: std::mem::take(&mut m.chapters),
            };
            m.segments = previous.segments;
            m.notes = previous.notes;
            m.summary = previous.summary;
            m.chapters = previous.chapters;
            m.previous = Some(current);
            store.upsert(m.clone())?;
            if json_out {
                println!(
                    "{}",
                    json!({"ok": true, "meeting_id": m.id, "restored_turns": m.segments.len()})
                );
            } else {
                println!("Restored the previous transcript for {}.", m.id);
            }
            Ok(0)
        }
    }
}

fn meeting_control(action: &str, json_out: bool) -> Result<i32> {
    let timeout = if action == "stop" {
        Duration::from_secs(300)
    } else {
        Duration::from_secs(15)
    };
    match api_post("/meeting", json!({"action": action}), timeout) {
        Ok(value) => {
            if json_out {
                println!("{}", serde_json::to_string_pretty(&value)?);
            } else {
                let status = value.get("status").and_then(Value::as_str).unwrap_or("ok");
                println!("{status}");
            }
            Ok(0)
        }
        Err(ControlError::NotRunning) => {
            eprintln!("Berlivo isn't running.");
            Ok(EXIT_NOT_RUNNING)
        }
        Err(ControlError::Api(message)) => {
            eprintln!("berlivo: {message}");
            Ok(1)
        }
    }
}

fn cmd_meeting_retranscribe(
    ctx: &mut Ctx,
    store: &mut MeetingStore,
    id: &str,
    language: Option<String>,
    json_out: bool,
) -> Result<i32> {
    let mut m = store
        .find(id)
        .with_context(|| format!("meeting not found: {id}"))?
        .clone();
    if !ctx.settings.labs.meeting_retranscribe && !ctx.settings.meetings.retranscribe_enabled {
        bail!("meeting re-transcription is off");
    }
    let audio_path = m
        .audio_path(&store.dir)
        .context("meeting audio is no longer kept")?;
    let wav = audio::file_to_wav_16k(&audio_path)?;
    let duration_ms = audio::wav_duration_ms(&wav);
    let mut policy = ctx.settings.harness_policy();
    policy.selected = ModelSelection::new(
        ProviderId::Gemini,
        ctx.settings.providers.gemini.default_speech_model.clone(),
    );
    policy.fallback_chain = vec![ProviderId::Gemini];
    ctx.harness.set_policy(policy);
    let request = SttRequest {
        audio: wav.clone(),
        filename: "meeting.wav".into(),
        model: String::new(),
        language: language.clone().or_else(|| {
            if m.language == "auto" {
                None
            } else {
                Some(m.language.clone())
            }
        }),
        language_hints: Vec::new(),
        prompt: None,
        vocabulary: ctx
            .settings
            .vocabulary
            .iter()
            .map(|v| v.term.clone())
            .collect(),
        timestamps: true,
        diarize: ctx.settings.meetings.diarization,
        mode: TranscriptionMode::Verbatim,
        duration_ms,
    };
    let outcome = ctx
        .harness
        .transcribe(request)
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let previous = TranscriptSnapshot {
        segments: m.segments.clone(),
        language: m.language.clone(),
        provider: m.provider.clone(),
        model: m.model.clone(),
        notes: m.notes.clone(),
        summary: m.summary.clone(),
        chapters: m.chapters.clone(),
    };
    m.previous = Some(previous);
    m.segments = berlivo_core::meetings::segments_from_provider(
        &outcome.result,
        ctx.settings.meetings.diarization,
        &m.source,
    );
    m.provider = Some(outcome.result.provider.as_str().to_owned());
    m.model = Some(outcome.result.model.clone());
    m.language = language.unwrap_or_else(|| {
        outcome
            .result
            .language
            .clone()
            .unwrap_or_else(|| m.language.clone())
    });
    m.notes = None;
    m.summary = None;
    m.chapters = berlivo_core::meetings::heuristic_chapters(&m.segments, 5 * 60_000);
    berlivo_core::meetings::close_chapters(&mut m.chapters, m.duration_ms);
    store.upsert(m.clone())?;
    if json_out {
        println!(
            "{}",
            json!({"ok": true, "meeting_id": m.id, "turns": m.segments.len(), "provider": m.provider, "model": m.model})
        );
    } else {
        println!(
            "Re-transcribed {} ({} turns). Previous transcript kept for restore.",
            m.id,
            m.segments.len()
        );
    }
    Ok(0)
}

// ---------------------------------------------------------------------------
// Labs, MCP, logs, updates, login, devices

fn cmd_labs(args: LabsArgs, json_out: bool) -> Result<i32> {
    let mut ctx = Ctx::load()?;
    let enable = matches!(&args.command, LabsCmd::On { .. });
    match args.command {
        LabsCmd::List => {
            if json_out {
                let rows: Vec<Value> = LABS
                    .iter()
                    .map(|lab| {
                        let enabled = ctx.settings.lab_enabled(lab.id);
                        json!({
                            "id": lab.id,
                            "name": lab.name,
                            "description": lab.description,
                            "category": lab.category,
                            "enabled": enabled.unwrap_or(lab.default_on),
                            "toggleable": enabled.is_some(),
                            "support": lab.support,
                            "note": lab.note,
                        })
                    })
                    .collect();
                println!("{}", serde_json::to_string_pretty(&json!({"labs": rows}))?);
            } else {
                for lab in LABS {
                    let enabled = ctx.settings.lab_enabled(lab.id);
                    let state = match enabled {
                        Some(true) => "on ",
                        Some(false) => "off",
                        None => "-- ",
                    };
                    println!(
                        "{} {:<28} {:<6} {}",
                        state,
                        lab.id,
                        lab.support.label(),
                        lab.description
                    );
                }
            }
            Ok(0)
        }
        LabsCmd::On { id } | LabsCmd::Off { id } => {
            let enabled = enable;
            // Give a helpful message for registry entries that are not toggleable.
            if Settings::lab_setting_path(&id).is_none() {
                if let Some(lab) = lab_by_id(&id) {
                    bail!("`{id}` is {} in Berlivo: {}", lab.support.label(), lab.note);
                }
                bail!("unknown lab: {id}");
            }
            ctx.settings.set_lab(&id, enabled)?;
            ctx.save_settings()?;
            if json_out {
                println!("{}", json!({"ok": true, "id": id, "enabled": enabled}));
            } else {
                println!("{id}: {}", if enabled { "on" } else { "off" });
            }
            Ok(0)
        }
    }
}

fn cmd_mcp(args: McpArgs) -> Result<i32> {
    let ctx = Ctx::load()?;
    let dir = args
        .meetings_dir
        .unwrap_or_else(|| ctx.settings.meetings_dir(&ctx.paths));
    mcp::serve_stdio(dir)?;
    Ok(0)
}

fn cmd_logs(args: LogsArgs) -> Result<i32> {
    let paths = AppPaths::discover()?;
    let file = paths.logs_dir.join(if args.process {
        "process.log"
    } else {
        "berlivo.ndjson"
    });
    if !file.exists() {
        eprintln!("No log file yet at {}", file.display());
        return Ok(0);
    }
    let text = std::fs::read_to_string(&file)?;
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(args.lines);
    for line in &lines[start..] {
        println!("{line}");
    }
    Ok(0)
}

fn cmd_check_updates(json_out: bool) -> Result<i32> {
    let paths = AppPaths::discover()?;
    let settings = Settings::load(&paths).unwrap_or_default();
    let cache_path = updates::check_cache_path(&paths.update_dir);
    match updates::check_for_update_cached(VERSION, &settings.updates, &cache_path) {
        Ok(info) => {
            if json_out {
                println!("{}", serde_json::to_string_pretty(&info)?);
            } else if info.update_available {
                println!(
                    "Update available: {} -> {} ({})",
                    info.current_version, info.latest_version, info.release.html_url
                );
            } else {
                println!("Berlivo {} is up to date.", VERSION);
            }
            if !json_out {
                if let Some(note) = &info.cache_note {
                    eprintln!("note: {note}");
                }
            }
            Ok(0)
        }
        Err(error) => {
            if json_out {
                println!(
                    "{}",
                    json!({"current_version": VERSION, "error": error.to_string()})
                );
            } else {
                eprintln!("berlivo: {error}");
            }
            Ok(1)
        }
    }
}

fn cmd_launch(args: LaunchArgs, json_out: bool) -> Result<i32> {
    let app_exe =
        app_executable().unwrap_or_else(|_| updates::default_install_dir().join("berlivo-app.exe"));
    match args.action {
        None => {
            let enabled = berlivo_core::autostart::is_enabled();
            if json_out {
                println!("{}", json!({"launch_at_login": enabled, "app": app_exe}));
            } else {
                println!("Launch at login: {}", if enabled { "on" } else { "off" });
            }
        }
        Some(LaunchAction::On) => {
            berlivo_core::autostart::set_enabled(true, &app_exe)?;
            let mut ctx = Ctx::load()?;
            ctx.settings.general.enable_on_launch = true;
            ctx.save_settings()?;
            if json_out {
                println!("{}", json!({"launch_at_login": true}));
            } else {
                println!("Launch at login is on.");
            }
        }
        Some(LaunchAction::Off) => {
            berlivo_core::autostart::set_enabled(false, &app_exe)?;
            let mut ctx = Ctx::load()?;
            ctx.settings.general.enable_on_launch = false;
            ctx.save_settings()?;
            if json_out {
                println!("{}", json!({"launch_at_login": false}));
            } else {
                println!("Launch at login is off.");
            }
        }
    }
    Ok(0)
}

fn cmd_devices(json_out: bool) -> Result<i32> {
    use cpal::traits::{DeviceTrait, HostTrait};
    let host = cpal::default_host();
    let default_name = host.default_input_device().and_then(|d| d.name().ok());
    let names: Vec<String> = host
        .input_devices()
        .map(|devices| devices.filter_map(|d| d.name().ok()).collect())
        .unwrap_or_default();
    if json_out {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({"default": default_name, "devices": names}))?
        );
    } else {
        for name in &names {
            let marker = if Some(name) == default_name.as_ref() {
                "*"
            } else {
                " "
            };
            println!("{marker} {name}");
        }
    }
    Ok(0)
}

fn cmd_apply_update(args: ApplyUpdateArgs) -> Result<i32> {
    let staged_path = args.staged.join("berlivo-app.exe");
    if !staged_path.exists() {
        bail!("staged update is missing {}", staged_path.display());
    }
    let _ = updates::wait_for_process_exit(args.pid, Duration::from_secs(20));
    let cli_staged = args.staged.join("berlivo.exe");
    let staged = updates::StagedUpdate {
        version: args
            .staged
            .file_name()
            .map(|n| n.to_string_lossy().trim_start_matches('v').to_owned())
            .unwrap_or_default(),
        dir: args.staged.clone(),
        app_exe: staged_path,
        cli_exe: cli_staged.exists().then_some(cli_staged),
        notes: String::new(),
    };
    updates::apply_staged_to_paths(&staged, &args.app, args.cli.as_deref())?;
    let mut command = std::process::Command::new(&args.launch);
    command.arg("--updated");
    command
        .spawn()
        .with_context(|| format!("restarting {}", args.launch.display()))?;
    if let Some(parent) = args.staged.parent() {
        updates::cleanup_old_update_dirs(parent, args.staged.file_name().and_then(|n| n.to_str()));
    }
    // The helper renamed the running berlivo.exe aside before copying the new
    // CLI; Windows cannot delete that image while this process runs. Ask a
    // hidden cmd to remove what is still locked once the helper has exited.
    if let Some(parent) = args
        .cli
        .as_deref()
        .and_then(std::path::Path::parent)
        .or_else(|| args.app.parent())
    {
        let leftovers = updates::cleanup_stale_swap_backups(parent);
        if !leftovers.is_empty() {
            updates::schedule_delete_after_exit(&leftovers);
        }
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sounds_like_splits_and_trims() {
        assert_eq!(
            parse_sounds_like("open code, opencoat, "),
            vec!["open code", "opencoat"]
        );
    }

    #[test]
    fn cli_definition_is_consistent() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
    }
}
