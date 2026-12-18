//! The Output pipeline: deterministic cleanup, replacements, optional AI
//! rewrite/cleanup, dictation style, signature and clipboard phrase.
//!
//! Order (matching Hex's documented Output flow closely):
//! 1. spoken formatting / symbols, Italian cleanup, fillers, tech words
//! 2. "Clean up what I say" (deterministic; optional cloud cleanup)
//! 3. vocabulary spellings, mode replacements, built-in transformations
//! 4. Modes AI rewrite / voice prompt / prompt rewrite (caller executes the
//!    plan through `llm.rs`), with optional cloud cleanup when no rewrite runs
//! 5. dictation style, CJK spacing, signature, clipboard phrase

use serde::{Deserialize, Serialize};

use crate::cleanup::{
    append_signature, apply_cjk_spacing, apply_spoken_formatting, apply_spoken_symbols,
    apply_tech_words, apply_vocabulary, clean_up_english, format_style, is_english,
    italian_cleanup, primary_language, prompt_vocabulary, replace_all_pairs,
    replace_clipboard_phrase, strip_fillers,
};
use crate::settings::{DictationMode, Labs, OutputSettings, VocabularyEntry};

/// Everything that decides how one dictation is transformed.
#[derive(Clone, Debug)]
pub struct ProcessOptions {
    /// Language hint (language setting or detected provider language).
    pub language: String,
    /// Raw dictation skips every Output step.
    pub raw_mode: bool,
    pub labs: Labs,
    pub output: OutputSettings,
    pub mode: DictationMode,
    pub vocabulary: Vec<VocabularyEntry>,
    /// Current clipboard text for the Clipboard phrase lab.
    pub clipboard_text: Option<String>,
    /// CJK spacing setting (on by default like Hex).
    pub cjk_spacing: bool,
}

impl Default for ProcessOptions {
    fn default() -> Self {
        Self {
            language: "auto".into(),
            raw_mode: false,
            labs: Labs::default(),
            output: OutputSettings::default(),
            mode: DictationMode {
                name: "Global".into(),
                ..Default::default()
            },
            vocabulary: Vec::new(),
            clipboard_text: None,
            cjk_spacing: true,
        }
    }
}

/// AI work to perform between the deterministic core and finalization.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AiAction {
    Rewrite { instruction: String, input: String },
    Cleanup { input: String },
}

/// Result of deterministic processing before any AI call.
#[derive(Clone, Debug)]
pub struct Plan {
    pub core_text: String,
    pub action: Option<AiAction>,
    pub raw_text: String,
}

/// A fully processed dictation.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProcessedDictation {
    pub raw_text: String,
    pub final_text: String,
    pub mode: String,
    pub stages: Vec<StageText>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StageText {
    pub label: String,
    pub text: String,
}

/// Deterministic core: everything before dictation style, signature, and
/// clipboard phrase. Also decides whether an AI action should run.
pub fn plan(raw: &str, opts: &ProcessOptions) -> Plan {
    let raw_text = raw.trim().to_owned();
    if opts.raw_mode {
        return Plan {
            core_text: raw_text.clone(),
            action: None,
            raw_text,
        };
    }
    let lang = effective_language(opts);
    let mut text = raw_text.clone();
    let labs = &opts.labs;

    if labs.spoken_formatting {
        text = apply_spoken_formatting(&text, &lang);
    }
    if labs.spoken_symbols {
        text = apply_spoken_symbols(&text, &lang);
    }
    if labs.italian_cleanup && (lang == "it" || lang == "auto") {
        text = italian_cleanup(&text);
    }
    if labs.filler_words && is_english(&lang) {
        text = strip_fillers(&text);
    }
    if labs.tech_words && is_english(&lang) {
        let saved: Vec<String> = opts
            .vocabulary
            .iter()
            .map(|v| v.term.clone())
            .chain(opts.mode.vocabulary.iter().map(|v| v.term.clone()))
            .collect();
        text = apply_tech_words(&text, &saved);
    }
    if opts.output.clean_up_what_i_say {
        text = clean_up_english(&text, is_english(&lang));
    }

    // Combined vocabulary: mode-specific spellings win over shared list.
    let mut vocabulary = opts.mode.vocabulary.clone();
    vocabulary.extend(opts.vocabulary.iter().cloned());
    text = apply_vocabulary(
        &text,
        &vocabulary,
        opts.output.vocabulary_boost,
        labs.sound_alike_vocabulary || labs.vocabulary_spellings,
    );

    // Mode phrase replacements.
    let pairs: Vec<(String, String)> = opts
        .mode
        .replacements
        .iter()
        .map(|r| (r.matched_phrase.clone(), r.output.clone()))
        .collect();
    text = replace_all_pairs(&text, &pairs);
    text = apply_transformations_with(&text, &opts.mode.transformations, labs.custom_transforms);

    let mut action = None;
    let words = text.split_whitespace().count() as u32;

    if labs.voice_prompt {
        if let Some((instruction, body)) = split_voice_prompt(&text, &labs.voice_prompt_phrase) {
            action = Some(AiAction::Rewrite {
                instruction,
                input: body,
            });
        }
    }

    if action.is_none() && opts.mode.post_processing.enabled {
        let skip = labs.skip_short_rewrites && words < opts.mode.post_processing.skip_under_words;
        if !skip && !text.is_empty() {
            let mut instruction = opts.mode.post_processing.prompt.clone();
            if opts.mode.neutral_voice {
                instruction.push_str(
                    " Write in plain, neutral wording so the speaker's style does not show.",
                );
            }
            if opts.mode.prompt_rewrite {
                instruction.push_str(" Turn it into a short prompt for a coding agent: the goal, constraints, done when, and open questions.");
            }
            action = Some(AiAction::Rewrite {
                instruction,
                input: text.clone(),
            });
        }
    }

    if action.is_none()
        && opts.output.clean_up_what_i_say
        && opts.output.cloud_cleanup
        && !text.is_empty()
    {
        action = Some(AiAction::Cleanup {
            input: text.clone(),
        });
    }

    Plan {
        core_text: text,
        action,
        raw_text,
    }
}

/// Apply style, spacing, signature and clipboard phrase after any AI step.
pub fn finalize(text: &str, opts: &ProcessOptions) -> String {
    if opts.raw_mode {
        return text.trim().to_owned();
    }
    let lang = effective_language(opts);
    let mut out = text.trim().to_owned();
    let script = crate::chinese::ScriptTarget::parse(&opts.output.chinese_script);
    if script != crate::chinese::ScriptTarget::Off {
        out = crate::chinese::convert(&out, script);
    }
    if opts.labs.dictation_style {
        out = format_style(&out, opts.labs.dictation_style_choice, &lang);
    }
    out = apply_cjk_spacing(&out, opts.cjk_spacing);
    if opts.labs.signature {
        if let Some(signed) = append_signature(
            &out,
            &opts.labs.signature_text,
            true,
            opts.labs.signature_same_line,
        ) {
            out = signed;
        }
    }
    if opts.labs.clipboard_phrase {
        if let Some(clipboard) = &opts.clipboard_text {
            if let Some(replaced) =
                replace_clipboard_phrase(&out, &opts.labs.clipboard_phrase_text, || {
                    Some(clipboard.clone())
                })
            {
                out = replaced;
            }
        }
    }
    out.trim().to_owned()
}

/// Run the deterministic pipeline end to end (no AI call), for tests, previews
/// and offline use.
pub fn process_deterministic(raw: &str, opts: &ProcessOptions) -> ProcessedDictation {
    let plan = plan(raw, opts);
    let final_text = finalize(&plan.core_text, opts);
    ProcessedDictation {
        raw_text: plan.raw_text,
        final_text,
        mode: opts.mode.name.clone(),
        stages: Vec::new(),
    }
}

/// The language used by cleanup rules. A resolved provider language is used
/// for its rules; otherwise "auto" allows language-neutral rules only.
pub fn effective_language(opts: &ProcessOptions) -> String {
    let hint = opts.language.trim();
    if !hint.is_empty() && !hint.eq_ignore_ascii_case("auto") && !hint.eq_ignore_ascii_case("multi")
    {
        return primary_language(hint).unwrap_or_else(|| "auto".into());
    }
    "auto".into()
}

/// Build the vocabulary list sent to a provider for an effective boost.
pub fn provider_vocabulary(opts: &ProcessOptions, limit: usize) -> Vec<String> {
    let mut combined = opts.vocabulary.clone();
    combined.extend(opts.mode.vocabulary.iter().cloned());
    prompt_vocabulary(&combined, opts.output.vocabulary_boost, limit)
}

/// Built-in transformations available to all modes.
pub const BUILTIN_TRANSFORMATIONS: &[(&str, &str)] = &[
    ("trim", "Trim whitespace"),
    ("lowercase", "lowercase"),
    ("uppercase", "UPPERCASE"),
    ("sentence-case", "Sentence case"),
    ("title-case", "Title Case"),
    ("bullets", "Bullet each line"),
    ("numbered", "Number each line"),
    ("single-line", "Join lines into one paragraph"),
    ("strip-empty-lines", "Remove empty lines"),
];

/// Apply named built-in transformations in order.
pub fn apply_transformations(text: &str, names: &[String]) -> String {
    apply_transformations_with(text, names, false)
}

/// Transformations accepted on top of the built-ins:
/// - `js:<path>` / `ts:<path>`: run `node <path>` with the text on stdin and
///   use stdout as the new text (Node 24+ runs `.ts` natively).
/// - `cmd:<program> [args...]`: run any command the same way (quoted args OK).
///
/// External transforms only run when `allow_external` (Labs › Custom JS/TS
/// transforms) is on, have a 5 s timeout, and fail open (original text kept).
pub fn apply_transformations_with(text: &str, names: &[String], allow_external: bool) -> String {
    let mut out = text.to_owned();
    for name in names {
        let raw = name.trim();
        let lower = raw.to_ascii_lowercase();
        if let Some(path) = lower
            .strip_prefix("js:")
            .or_else(|| lower.strip_prefix("ts:"))
            .map(|_| raw[3..].trim())
        {
            if allow_external && !path.is_empty() {
                if let Some(converted) = run_external_transform("node", &[path.to_owned()], &out) {
                    out = converted;
                }
            }
            continue;
        }
        if let Some(command) = lower.strip_prefix("cmd:").map(|_| raw[4..].trim()) {
            if allow_external && !command.is_empty() {
                let parts = split_command_line(command);
                if let Some((program, args)) = parts.split_first() {
                    if let Some(converted) = run_external_transform(program, args, &out) {
                        out = converted;
                    }
                }
            }
            continue;
        }
        out = match lower.as_str() {
            "trim" => out.trim().to_owned(),
            "lowercase" => out.to_lowercase(),
            "uppercase" => out.to_uppercase(),
            "sentence-case" => {
                let lower = out.to_lowercase();
                let mut chars = lower.chars();
                match chars.next() {
                    Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                    None => lower,
                }
            }
            "title-case" => out
                .split(' ')
                .map(|word| {
                    let mut chars = word.chars();
                    match chars.next() {
                        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                        None => String::new(),
                    }
                })
                .collect::<Vec<_>>()
                .join(" "),
            "bullets" => out
                .lines()
                .filter(|l| !l.trim().is_empty())
                .map(|l| format!("- {}", l.trim()))
                .collect::<Vec<_>>()
                .join("\n"),
            "numbered" => out
                .lines()
                .filter(|l| !l.trim().is_empty())
                .enumerate()
                .map(|(i, l)| format!("{}. {}", i + 1, l.trim()))
                .collect::<Vec<_>>()
                .join("\n"),
            "single-line" => out
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect::<Vec<_>>()
                .join(" "),
            "strip-empty-lines" => out
                .lines()
                .filter(|l| !l.trim().is_empty())
                .collect::<Vec<_>>()
                .join("\n"),
            _ => out,
        };
    }
    out
}

/// Split a command line into argv, respecting single/double quotes.
pub fn split_command_line(line: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut has_token = false;
    for c in line.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => current.push(c),
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                has_token = true;
            }
            None if c.is_whitespace() => {
                if has_token {
                    args.push(std::mem::take(&mut current));
                    has_token = false;
                }
            }
            None => {
                current.push(c);
                has_token = true;
            }
        }
    }
    if has_token {
        args.push(current);
    }
    args
}

/// Run an external transform command with `input` on stdin; returns trimmed
/// stdout, or `None` on failure/timeout (caller keeps the original text).
pub fn run_external_transform(program: &str, args: &[String], input: &str) -> Option<String> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    if let Some(mut stdin) = child.stdin.take() {
        let data = input.to_owned();
        std::thread::spawn(move || {
            let _ = stdin.write_all(data.as_bytes());
        });
    }
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        use std::io::Read;
        let mut buf = String::new();
        let _ = stdout.read_to_string(&mut buf);
        buf
    });
    let deadline = Instant::now() + Duration::from_millis(5000);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                break None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(_) => break None,
        }
    };
    let output = reader.join().ok()?;
    match status {
        Some(status) if status.success() => Some(output.trim_end_matches(['\r', '\n']).to_owned()),
        _ => None,
    }
}

/// Derive a phrase-replacement rule from a user's correction (Output fixes).
/// The unchanged leading/trailing words are stripped and the differing middle
/// becomes `matched_phrase => output`. Returns `None` when nothing changed.
pub fn correction_replacement(
    original: &str,
    corrected: &str,
) -> Option<crate::settings::TextReplacement> {
    let original_trim = original.trim();
    let corrected_trim = corrected.trim();
    if original_trim == corrected_trim || original_trim.is_empty() {
        return None;
    }
    let a: Vec<&str> = original_trim.split_whitespace().collect();
    let b: Vec<&str> = corrected_trim.split_whitespace().collect();
    let mut prefix = 0usize;
    while prefix < a.len() && prefix < b.len() && a[prefix] == b[prefix] {
        prefix += 1;
    }
    let mut suffix = 0usize;
    while suffix < a.len() - prefix
        && suffix < b.len() - prefix
        && a[a.len() - 1 - suffix] == b[b.len() - 1 - suffix]
    {
        suffix += 1;
    }
    let old_middle = a[prefix..a.len() - suffix].join(" ");
    let new_middle = b[prefix..b.len() - suffix].join(" ");
    if old_middle.is_empty() {
        return None;
    }
    Some(crate::settings::TextReplacement {
        matched_phrase: old_middle,
        output: new_middle,
    })
}

/// Detect "rewrite this <instruction> ..." at the start of a dictation.
/// Returns the instruction and the text to rewrite, or `None`.
pub fn split_voice_prompt(text: &str, phrase: &str) -> Option<(String, String)> {
    let phrase_words: Vec<String> = phrase
        .split_whitespace()
        .map(|w| {
            w.trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase()
        })
        .filter(|w| !w.is_empty())
        .collect();
    if phrase_words.is_empty() {
        return None;
    }
    let tokens: Vec<(usize, usize, String)> = text
        .split_whitespace()
        .scan(0usize, |offset, word| {
            let start = text[*offset..]
                .find(word)
                .map(|i| *offset + i)
                .unwrap_or(*offset);
            let end = start + word.len();
            *offset = end;
            Some((
                start,
                end,
                word.trim_matches(|c: char| !c.is_alphanumeric())
                    .to_lowercase(),
            ))
        })
        .collect();
    if tokens.len() <= phrase_words.len() {
        return None;
    }
    if !tokens
        .iter()
        .take(phrase_words.len())
        .zip(&phrase_words)
        .all(|(t, p)| &t.2 == p)
    {
        return None;
    }
    // Everything after the phrase is the instruction when it contains a
    // newline; otherwise split at the first colon or at a sentence break after
    // a short instruction phrase.
    let rest_start = tokens[phrase_words.len() - 1].1;
    let rest =
        text[rest_start..].trim_start_matches(|c: char| c == ',' || c == ':' || c.is_whitespace());
    if rest.is_empty() {
        return None;
    }
    let (instruction, body) = if let Some((a, b)) = rest.split_once(':') {
        (a.trim().to_owned(), b.trim().to_owned())
    } else if let Some((a, b)) = rest.split_once('\n') {
        (a.trim().to_owned(), b.trim().to_owned())
    } else {
        // "make it formal. <original text>" or "in a bullet list: ...".
        let mut split = None;
        for (idx, c) in rest.char_indices() {
            if matches!(c, '.' | '!' | '?') && rest[idx + c.len_utf8()..].trim().len() > 12 {
                split = Some((idx, idx + c.len_utf8()));
                break;
            }
        }
        let (a_end, b_start) = split?;
        let instruction = rest[..a_end].trim();
        if instruction.split_whitespace().count() > 14 {
            return None;
        }
        (instruction.to_owned(), rest[b_start..].trim().to_owned())
    };
    (!instruction.is_empty() && !body.is_empty()).then_some((instruction, body))
}

/// Count words for history stats and skip-short-rewrite cutoffs.
pub fn word_count(text: &str) -> usize {
    text.split_whitespace().count()
}

/// Find the best mode for a foreground app and optional browser host. Global
/// is the fallback. Matching is case-insensitive; app names match without
/// `.exe` and browser hosts match exact or subdomain.
pub fn select_mode<'a>(
    settings: &'a crate::settings::Settings,
    application: Option<&str>,
    browser_host: Option<&str>,
) -> &'a DictationMode {
    let app = application.map(|a| {
        a.trim()
            .trim_end_matches(".exe")
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(a)
            .to_ascii_lowercase()
    });
    let host = browser_host.map(|h| h.trim().trim_start_matches("www.").to_ascii_lowercase());
    for mode in &settings.dictation_processing.modes {
        if let (Some(host), true) = (&host, !mode.browser_hosts.is_empty()) {
            if mode.browser_hosts.iter().any(|h| {
                let h = h.trim().trim_start_matches("www.").to_ascii_lowercase();
                !h.is_empty() && (host == &h || host.ends_with(&format!(".{h}")))
            }) {
                return mode;
            }
        }
        if let (Some(app), true) = (&app, !mode.applications.is_empty()) {
            if mode.applications.iter().any(|a| {
                let a = a.trim().trim_end_matches(".exe").to_ascii_lowercase();
                !a.is_empty() && &a == app
            }) {
                return mode;
            }
        }
    }
    &settings.dictation_processing.default_mode
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{
        DictationStyle, Labs, OutputSettings, ShortcutMode, TextReplacement, VocabularyBoost,
    };

    fn base_opts() -> ProcessOptions {
        ProcessOptions {
            language: "en".into(),
            labs: Labs {
                filler_words: true,
                tech_words: true,
                ..Labs::default()
            },
            output: OutputSettings {
                clean_up_what_i_say: true,
                vocabulary_boost: VocabularyBoost::Normal,
                ..OutputSettings::default()
            },
            ..ProcessOptions::default()
        }
    }

    #[test]
    fn pipeline_cleans_tech_words_and_replacements() {
        let mut opts = base_opts();
        opts.mode.replacements.push(TextReplacement {
            matched_phrase: "thank you".into(),
            output: "cheers".into(),
        });
        let out = process_deterministic("um, push the api to github, thank you", &opts);
        assert_eq!(out.final_text, "Push the API to GitHub, cheers");
        assert_eq!(out.raw_text, "um, push the api to github, thank you");
    }

    #[test]
    fn raw_mode_skips_everything() {
        let mut opts = base_opts();
        opts.raw_mode = true;
        opts.labs.signature = true;
        let out = process_deterministic("  um, raw text  ", &opts);
        assert_eq!(out.final_text, "um, raw text");
    }

    #[test]
    fn labs_signature_and_clipboard_phrase_apply_at_the_end() {
        let mut opts = base_opts();
        opts.labs.signature = true;
        opts.labs.signature_text = "Sent from Berlivo".into();
        opts.labs.clipboard_phrase = true;
        opts.clipboard_text = Some("42".into());
        let out = process_deterministic("the answer is my clipboard", &opts);
        assert_eq!(out.final_text, "The answer is \"42\"\nSent from Berlivo");
    }

    #[test]
    fn style_is_applied_when_enabled() {
        let mut opts = base_opts();
        opts.labs.dictation_style = true;
        opts.labs.dictation_style_choice = DictationStyle::Polished;
        opts.output.clean_up_what_i_say = false;
        opts.labs.tech_words = false;
        let out = process_deterministic("i am gonna call you", &opts);
        assert_eq!(out.final_text, "I am going to call you.");
    }

    #[test]
    fn mode_rewrite_plans_an_ai_action_with_word_cutoff() {
        let mut opts = base_opts();
        opts.mode.post_processing.enabled = true;
        opts.mode.post_processing.prompt = "Make it concise.".into();
        opts.mode.post_processing.skip_under_words = 10;
        let short = plan("this is short", &opts);
        assert!(
            short.action.is_some(),
            "without the cutoff lab even short dictations rewrite"
        );
        opts.labs.skip_short_rewrites = true;
        assert!(
            plan("this is short", &opts).action.is_none(),
            "the per-mode word cutoff skips short dictations"
        );
        let long = plan(
            "one two three four five six seven eight nine ten eleven",
            &opts,
        );
        match long.action {
            Some(AiAction::Rewrite { instruction, input }) => {
                assert_eq!(instruction, "Make it concise.");
                assert!(input.starts_with("One two three"), "got {input:?}");
            }
            other => panic!("expected rewrite, got {other:?}"),
        }
    }

    #[test]
    fn cloud_cleanup_plans_only_when_no_rewrite() {
        let mut opts = base_opts();
        opts.output.cloud_cleanup = true;
        let p = plan("um hello there", &opts);
        match p.action {
            Some(AiAction::Cleanup { input }) => assert_eq!(input, "Hello there"),
            other => panic!("expected cleanup, got {other:?}"),
        }
    }

    #[test]
    fn mixed_auto_dictation_skips_english_only_fillers() {
        let mut opts = base_opts();
        opts.language = "auto".into();
        let out = process_deterministic("um, jadi kita meet jam tiga", &opts);
        assert_eq!(
            out.final_text, "um, jadi kita meet jam tiga",
            "Indonesian/mixed auto text keeps its filler-like words"
        );
    }

    #[test]
    fn voice_prompt_splits_instruction_and_body() {
        assert_eq!(
            split_voice_prompt(
                "rewrite this make it formal: hey can you send the file",
                "rewrite this"
            ),
            Some(("make it formal".into(), "hey can you send the file".into()))
        );
        assert_eq!(
            split_voice_prompt(
                "Rewrite this, make it shorter. We should probably ship the release tomorrow.",
                "rewrite this"
            ),
            Some((
                "make it shorter".into(),
                "We should probably ship the release tomorrow.".into()
            ))
        );
        assert_eq!(
            split_voice_prompt("rewrite this later", "rewrite this"),
            None
        );
    }

    #[test]
    fn builtin_transformations_work() {
        assert_eq!(
            apply_transformations("  hello WORLD  ", &["trim".into(), "lowercase".into()]),
            "hello world"
        );
        assert_eq!(
            apply_transformations("one\ntwo", &["bullets".into()]),
            "- one\n- two"
        );
        assert_eq!(
            apply_transformations("one\ntwo", &["numbered".into()]),
            "1. one\n2. two"
        );
    }

    #[test]
    fn mode_selection_matches_app_and_host() {
        use crate::settings::Settings;
        let mut settings = Settings::default();
        let mut slack = DictationMode {
            name: "Slack".into(),
            applications: vec!["slack".into()],
            ..Default::default()
        };
        slack.post_processing.enabled = true;
        let mut browser = DictationMode {
            name: "Docs".into(),
            browser_hosts: vec!["docs.google.com".into()],
            ..Default::default()
        };
        browser.transformations.push("bullets".into());
        settings.dictation_processing.modes = vec![slack, browser];
        assert_eq!(
            select_mode(&settings, Some("C:\\Program Files\\Slack\\slack.exe"), None).name,
            "Slack"
        );
        assert_eq!(
            select_mode(&settings, Some("msedge"), Some("docs.google.com")).name,
            "Docs"
        );
        assert_eq!(
            select_mode(&settings, Some("notepad"), Some("example.com")).name,
            "Global"
        );
    }

    #[test]
    fn unknown_deterministic_rules_do_not_break_raw_shortcut() {
        let mut opts = base_opts();
        opts.labs = Labs::default();
        opts.output.clean_up_what_i_say = false;
        opts.mode.replacements = vec![];
        let out = process_deterministic("  plain text  ", &opts);
        assert_eq!(out.final_text, "plain text");
        let _ = ShortcutMode::Hold;
    }

    #[test]
    fn chinese_script_setting_converts_final_text() {
        let mut opts = base_opts();
        opts.language = "zh".into();
        opts.labs = Labs::default();
        opts.output.clean_up_what_i_say = false;
        opts.output.chinese_script = "traditional_tw".into();
        let out = process_deterministic("我们在服务器里发现问题", &opts);
        assert_eq!(out.final_text, "我們在服務器裡發現問題");
        opts.output.chinese_script = "simplified".into();
        let back = process_deterministic("我們在伺服器裡發現問題", &opts);
        assert_eq!(back.final_text, "我们在伺服器里发现问题");
    }

    #[test]
    fn external_js_transform_requires_opt_in_and_runs_node() {
        let dir = tempfile::tempdir().expect("tempdir");
        let script = dir.path().join("upper.js");
        std::fs::write(
            &script,
            "const fs=require('fs');const s=fs.readFileSync(0,'utf8');process.stdout.write(s.trim().toUpperCase());",
        )
        .expect("write script");
        let names = vec![format!("js:{}", script.display())];
        assert_eq!(apply_transformations_with("hello", &names, false), "hello");
        let node_ok = std::process::Command::new("node")
            .arg("--version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        if node_ok {
            assert_eq!(apply_transformations_with("hello", &names, true), "HELLO");
        }
        // Unknown/Nonexistent commands fail open.
        let missing = vec!["js:C:\\definitely-missing\\script.js".to_owned()];
        assert_eq!(
            apply_transformations_with("keep me", &missing, true),
            "keep me"
        );
    }

    #[test]
    fn split_command_line_respects_quotes() {
        assert_eq!(
            split_command_line("node \"C:\\My Scripts\\t.js\" --upper"),
            vec!["node", "C:\\My Scripts\\t.js", "--upper"]
        );
    }

    #[test]
    fn correction_replacement_learns_differing_words() {
        let fix = correction_replacement(
            "send the report to John tomorrow",
            "send the report to Jonathon tomorrow",
        )
        .expect("fix");
        assert_eq!(fix.matched_phrase, "John");
        assert_eq!(fix.output, "Jonathon");
        assert!(correction_replacement("same text", "same text").is_none());
        let mut opts = base_opts();
        opts.labs = Labs::default();
        opts.mode.replacements = vec![fix];
        let out = process_deterministic("send the report to John tomorrow", &opts);
        assert!(out.final_text.contains("Jonathon"));
    }
}
