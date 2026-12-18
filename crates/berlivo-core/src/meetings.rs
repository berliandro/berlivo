//! Meetings: no-bot recordings, speaker-attributed transcripts, notes,
//! chapters, tags, search, retention and Markdown/SRT/VTT export.
//!
//! Storage is portable: each meeting is a folder under the meetings directory
//! containing `meeting.json` and (while kept) `audio.wav`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result};
use chrono::{Local, TimeZone};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::harness::ModelSelection;
use crate::llm::{generate_text, summary_prompt, LlmOutcome};
use crate::provider::{now_ms, ProviderTranscription};
use crate::secrets::Secrets;
use crate::settings::{Retention, Settings};

/// Lifecycle of a meeting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MeetingStatus {
    Recording,
    Stopping,
    Transcribing,
    #[default]
    Finished,
    Failed,
}

/// One speaker turn with offsets from the start of the recording.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeetingSegment {
    pub speaker: String,
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

/// A live chapter / topic span.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chapter {
    pub title: String,
    pub summary: String,
    pub start_ms: u64,
    pub end_ms: u64,
}

/// A saved transcript snapshot (used by Retranscribe / Restore previous).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranscriptSnapshot {
    pub segments: Vec<MeetingSegment>,
    pub language: String,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub notes: Option<String>,
    pub summary: Option<String>,
    pub chapters: Vec<Chapter>,
}

/// A recorded meeting.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Meeting {
    pub id: String,
    pub title: String,
    pub started_at_ms: i64,
    pub ended_at_ms: Option<i64>,
    pub duration_ms: u64,
    pub language: String,
    pub status: MeetingStatus,
    /// `microphone` or `microphone+system`.
    pub source: String,
    /// Microphone audio file name inside the meeting folder, while kept.
    pub audio_file: Option<String>,
    /// Optional system-audio loopback file (the "Them" track).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system_file: Option<String>,
    pub audio_retained: bool,
    pub tags: Vec<String>,
    /// Short notes: at most two sentences.
    pub notes: Option<String>,
    pub summary: Option<String>,
    pub chapters: Vec<Chapter>,
    pub segments: Vec<MeetingSegment>,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub exported_files: Vec<String>,
    pub previous: Option<TranscriptSnapshot>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl Default for Meeting {
    fn default() -> Self {
        Self {
            id: String::new(),
            title: "Untitled meeting".into(),
            started_at_ms: now_ms(),
            ended_at_ms: None,
            duration_ms: 0,
            language: "auto".into(),
            status: MeetingStatus::Finished,
            source: "microphone".into(),
            audio_file: None,
            system_file: None,
            audio_retained: true,
            tags: Vec::new(),
            notes: None,
            summary: None,
            chapters: Vec::new(),
            segments: Vec::new(),
            provider: None,
            model: None,
            exported_files: Vec::new(),
            previous: None,
            error: None,
        }
    }
}

impl Meeting {
    /// Whole transcript as plain text, speaker-labelled.
    pub fn plain_text(&self) -> String {
        self.segments
            .iter()
            .map(|s| format!("{}: {}", s.speaker, s.text))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Whole transcript without speaker labels, for summarization.
    pub fn transcript_for_summary(&self) -> String {
        self.segments
            .iter()
            .map(|s| format!("[{}] {}", format_clock(s.start_ms), s.text))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// A one-line preview of the first words.
    pub fn preview(&self, max_chars: usize) -> String {
        let text = self.segments.first().map(|s| s.text.as_str()).unwrap_or("");
        let mut preview: String = text.chars().take(max_chars).collect();
        if text.chars().count() > max_chars {
            preview.push('…');
        }
        preview
    }

    /// Format duration as `mm:ss` or `h:mm:ss`.
    pub fn duration_label(&self) -> String {
        let ms = if self.duration_ms > 0 {
            self.duration_ms
        } else if let (Some(end), start) = (self.ended_at_ms, self.started_at_ms) {
            (end - start).max(0) as u64
        } else {
            0
        };
        format_clock(ms)
    }

    /// Whether a kept audio file exists on disk in `dir`.
    pub fn has_audio(&self, dir: &Path) -> bool {
        self.audio_file
            .as_deref()
            .map(|f| dir.join(&self.id).join(f).exists())
            .unwrap_or(false)
    }

    /// Path to kept audio.
    pub fn audio_path(&self, dir: &Path) -> Option<PathBuf> {
        let file = self.audio_file.as_deref()?;
        let path = dir.join(&self.id).join(file);
        path.exists().then_some(path)
    }
}

/// Format milliseconds as clock text (`mm:ss`, or `h:mm:ss` when long).
pub fn format_clock(ms: u64) -> String {
    let total = ms / 1000;
    let (h, m, s) = (total / 3600, (total % 3600) / 60, total % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

/// Format milliseconds as SRT/VTT timestamp (`HH:MM:SS,mmm` or with `.`).
pub fn format_srt_time(ms: u64, vtt: bool) -> String {
    let (h, m, s, milli) = (
        ms / 3_600_000,
        (ms % 3_600_000) / 60_000,
        (ms % 60_000) / 1000,
        ms % 1000,
    );
    let sep = if vtt { '.' } else { ',' };
    format!("{h:02}:{m:02}:{s:02}{sep}{milli:03}")
}

/// Directory holding one meeting's files.
pub fn meeting_dir(base: &Path, id: &str) -> PathBuf {
    base.join(id)
}

fn save_meeting_file(folder: &Path, meeting: &Meeting) -> Result<()> {
    std::fs::create_dir_all(folder)?;
    let path = folder.join("meeting.json");
    let tmp = folder.join("meeting.json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(meeting)?)?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

/// A store of meetings read from a meetings directory.
#[derive(Clone, Debug)]
pub struct MeetingStore {
    pub dir: PathBuf,
    pub meetings: Vec<Meeting>,
}

impl MeetingStore {
    /// Scan `dir` for meeting folders and load their `meeting.json`.
    pub fn load(dir: &Path) -> Self {
        let mut meetings = Vec::new();
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let folder = entry.path();
                if !folder.is_dir() {
                    continue;
                }
                let meta = folder.join("meeting.json");
                if let Ok(text) = std::fs::read_to_string(&meta) {
                    if let Ok(meeting) = serde_json::from_str::<Meeting>(&text) {
                        meetings.push(meeting);
                    }
                }
            }
        }
        sort_meetings(&mut meetings);
        Self {
            dir: dir.to_path_buf(),
            meetings,
        }
    }

    /// Save one meeting's metadata atomically in its folder.
    pub fn save(&self, meeting: &Meeting) -> Result<()> {
        let folder = meeting_dir(&self.dir, &meeting.id);
        std::fs::create_dir_all(&folder)?;
        let path = folder.join("meeting.json");
        let tmp = folder.join("meeting.json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(meeting)?)?;
        std::fs::rename(&tmp, &path)?;
        Ok(())
    }

    /// Create and save a new empty meeting.
    pub fn create(&mut self, language: &str, source: &str) -> Result<Meeting> {
        std::fs::create_dir_all(&self.dir)?;
        let now = Local::now();
        let id = format!(
            "{}-{}",
            now.format("%Y%m%d-%H%M%S"),
            &Uuid::new_v4().simple().to_string()[..4]
        );
        let meeting = Meeting {
            id,
            title: format!("Meeting {}", now.format("%b %d, %H:%M")),
            started_at_ms: now.timestamp_millis(),
            language: language.to_owned(),
            status: MeetingStatus::Recording,
            source: source.to_owned(),
            ..Default::default()
        };
        self.save(&meeting)?;
        self.meetings.push(meeting.clone());
        sort_meetings(&mut self.meetings);
        Ok(meeting)
    }

    /// Replace/add a meeting by id and save.
    pub fn upsert(&mut self, meeting: Meeting) -> Result<()> {
        self.save(&meeting)?;
        if let Some(existing) = self.meetings.iter_mut().find(|m| m.id == meeting.id) {
            *existing = meeting;
        } else {
            self.meetings.push(meeting);
        }
        sort_meetings(&mut self.meetings);
        Ok(())
    }

    /// Find by id or unique prefix.
    pub fn find(&self, id_or_prefix: &str) -> Option<&Meeting> {
        let needle = id_or_prefix.trim();
        if needle.is_empty() || needle.eq_ignore_ascii_case("latest") {
            return self
                .meetings
                .iter()
                .find(|m| m.status == MeetingStatus::Finished)
                .or_else(|| self.meetings.first());
        }
        self.meetings.iter().find(|m| m.id == needle).or_else(|| {
            let matches: Vec<&Meeting> = self
                .meetings
                .iter()
                .filter(|m| m.id.starts_with(needle))
                .collect();
            (matches.len() == 1).then(|| matches[0])
        })
    }

    /// Find by exact id.
    pub fn get(&self, id: &str) -> Option<&Meeting> {
        self.meetings.iter().find(|m| m.id == id)
    }

    /// List newest first, optionally filtered by since/tags/query.
    pub fn list(&self, since_ms: Option<i64>, include_in_progress: bool) -> Vec<Meeting> {
        self.meetings
            .iter()
            .filter(|m| {
                (include_in_progress || m.status != MeetingStatus::Recording)
                    && since_ms.is_none_or(|s| m.started_at_ms >= s)
            })
            .cloned()
            .collect()
    }

    /// Delete a finished meeting: its folder and exported Markdown files.
    pub fn delete(&mut self, id: &str) -> Result<Option<Meeting>> {
        let Some(pos) = self.meetings.iter().position(|m| m.id == id) else {
            return Ok(None);
        };
        let meeting = self.meetings.remove(pos);
        for exported in &meeting.exported_files {
            let path = Path::new(exported);
            // Only remove exports inside the meetings directory (or absolute files recorded).
            if path.exists() && (path.starts_with(&self.dir) || path.is_absolute()) {
                let _ = std::fs::remove_file(path);
            }
        }
        let folder = meeting_dir(&self.dir, id);
        if folder.exists() && folder.starts_with(&self.dir) {
            std::fs::remove_dir_all(&folder)?;
        }
        Ok(Some(meeting))
    }

    /// Retention sweep: expired meetings are deleted; expired audio is removed
    /// while transcripts stay. Exported Markdown is never touched.
    pub fn prune(
        &mut self,
        retention: Retention,
        audio_retention: Option<Retention>,
        now: i64,
    ) -> usize {
        let mut removed = 0;
        let retention_ms = match retention {
            Retention::Off => Some(7 * 86_400_000),
            other => other.duration_ms(),
        };
        let mut kept = Vec::with_capacity(self.meetings.len());
        for mut meeting in self.meetings.drain(..) {
            if meeting.status == MeetingStatus::Recording {
                kept.push(meeting);
                continue;
            }
            if let Some(limit) = retention_ms {
                if now - meeting.started_at_ms > limit {
                    let folder = meeting_dir(&self.dir, &meeting.id);
                    if folder.starts_with(&self.dir) {
                        let _ = std::fs::remove_dir_all(folder);
                    }
                    removed += 1;
                    continue;
                }
            }
            let audio_age = audio_retention.unwrap_or(retention).duration_ms();
            if meeting.audio_retained {
                if let Some(limit) = audio_age {
                    if now - meeting.started_at_ms > limit {
                        if let Some(file) = meeting.audio_file.take() {
                            let path = meeting_dir(&self.dir, &meeting.id).join(file);
                            let _ = std::fs::remove_file(path);
                        }
                        if let Some(file) = meeting.system_file.take() {
                            let path = meeting_dir(&self.dir, &meeting.id).join(file);
                            let _ = std::fs::remove_file(path);
                        }
                        meeting.audio_retained = false;
                        let folder = meeting_dir(&self.dir, &meeting.id);
                        let _ = save_meeting_file(&folder, &meeting);
                    }
                }
            }
            kept.push(meeting);
        }
        self.meetings = kept;
        sort_meetings(&mut self.meetings);
        removed
    }

    /// Topic + full-text search across all meetings.
    pub fn search(&self, query: &str, meeting_id: Option<&str>, limit: usize) -> Vec<SearchHit> {
        let parsed = parse_query(query);
        if parsed.terms.is_empty() && parsed.phrases.is_empty() {
            return Vec::new();
        }
        let mut hits: Vec<SearchHit> = Vec::new();
        for meeting in &self.meetings {
            if let Some(id) = meeting_id {
                let matches = meeting.id == id || meeting.id.starts_with(id);
                if !matches {
                    continue;
                }
            }
            // Search transcript segments; if no segments, fall back to notes/title.
            if meeting.segments.is_empty() {
                let hay = format!(
                    "{} {}",
                    meeting.title,
                    meeting.notes.clone().unwrap_or_default()
                );
                let score = score_text(&hay, &parsed);
                if score > 0.0 {
                    hits.push(SearchHit {
                        meeting_id: meeting.id.clone(),
                        title: meeting.title.clone(),
                        speaker: "Notes".into(),
                        offset_ms: 0,
                        snippet: truncate(&hay, 220),
                        score,
                        matched_terms: parsed.terms.len(),
                    });
                }
                continue;
            }
            for (index, segment) in meeting.segments.iter().enumerate() {
                let score = score_text(&segment.text, &parsed);
                if score > 0.0 {
                    // Neighbor context can satisfy multi-word queries split by ASR.
                    let mut combined_score = score;
                    let mut snippet_source = segment.text.clone();
                    if score < parsed.terms.len() as f32 && index + 1 < meeting.segments.len() {
                        let pair = format!("{} {}", segment.text, meeting.segments[index + 1].text);
                        let pair_score = score_text(&pair, &parsed);
                        if pair_score > combined_score {
                            combined_score = pair_score;
                            snippet_source = pair;
                        }
                    }
                    hits.push(SearchHit {
                        meeting_id: meeting.id.clone(),
                        title: meeting.title.clone(),
                        speaker: segment.speaker.clone(),
                        offset_ms: segment.start_ms,
                        snippet: truncate(&snippet_source, 240),
                        score: combined_score,
                        matched_terms: parsed.terms.len(),
                    });
                }
            }
            // Title / notes / tags matches get a modest boost.
            let meta = format!(
                "{} {} {}",
                meeting.title,
                meeting.notes.clone().unwrap_or_default(),
                meeting.tags.join(" ")
            );
            let meta_score = score_text(&meta, &parsed);
            if meta_score > 0.0 && meeting.segments.is_empty() {
                // already handled above
            } else if meta_score > 1.0 {
                hits.push(SearchHit {
                    meeting_id: meeting.id.clone(),
                    title: meeting.title.clone(),
                    speaker: "Title & notes".into(),
                    offset_ms: 0,
                    snippet: truncate(&meta, 200),
                    score: meta_score * 0.8,
                    matched_terms: parsed.terms.len(),
                });
            }
        }
        hits.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        // Keep at most two segments per meeting, then apply limit.
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        hits.retain(|hit| {
            let count = counts.entry(hit.meeting_id.clone()).or_default();
            *count += 1;
            *count <= 2
        });
        hits.truncate(limit);
        hits
    }
}

fn sort_meetings(meetings: &mut [Meeting]) {
    meetings.sort_by(|a, b| {
        b.started_at_ms
            .cmp(&a.started_at_ms)
            .then_with(|| b.id.cmp(&a.id))
    });
}

/// A ranked search passage.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SearchHit {
    pub meeting_id: String,
    pub title: String,
    pub speaker: String,
    pub offset_ms: u64,
    pub snippet: String,
    pub score: f32,
    pub matched_terms: usize,
}

struct ParsedQuery {
    terms: Vec<String>,
    phrases: Vec<String>,
}

fn parse_query(query: &str) -> ParsedQuery {
    let mut terms = Vec::new();
    let mut phrases = Vec::new();
    let mut chars = query.chars().peekable();
    let mut current = String::new();
    let mut in_quote = false;
    for c in chars.by_ref() {
        if c == '"' {
            if in_quote {
                if !current.trim().is_empty() {
                    phrases.push(current.trim().to_lowercase());
                }
                current.clear();
                in_quote = false;
            } else {
                if !current.trim().is_empty() {
                    terms.extend(normalize_terms(&current));
                }
                current.clear();
                in_quote = true;
            }
        } else if in_quote {
            current.push(c);
        } else if c.is_whitespace() {
            terms.extend(normalize_terms(&current));
            current.clear();
        } else {
            current.push(c);
        }
    }
    terms.extend(normalize_terms(&current));
    terms.sort();
    terms.dedup();
    ParsedQuery { terms, phrases }
}

fn normalize_terms(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .map(|t| t.to_lowercase())
        .filter(|t| t.len() >= 2)
        .collect()
}

fn stem(token: &str) -> String {
    let t = token.to_lowercase();
    for suffix in ["ing", "ers", "ies", "es", "ed", "er", "s"] {
        if t.len() > suffix.len() + 2 && t.ends_with(suffix) {
            if suffix == "ies" {
                return format!("{}y", &t[..t.len() - 3]);
            }
            return t[..t.len() - suffix.len()].to_owned();
        }
    }
    t
}

fn score_text(text: &str, query: &ParsedQuery) -> f32 {
    let lower = text.to_lowercase();
    let tokens = normalize_terms(&lower);
    let stems: Vec<String> = tokens.iter().map(|t| stem(t)).collect();
    let mut score = 0.0f32;
    let mut matched = 0usize;
    for phrase in &query.phrases {
        let words = normalize_terms(phrase);
        if (words.is_empty() || phrase_matches(&tokens, &words)) && !phrase.is_empty() {
            score += 4.5;
            matched += words.len().max(1);
        }
    }
    for term in &query.terms {
        let term_stem = stem(term);
        let mut best = 0.0f32;
        for (token, token_stem) in tokens.iter().zip(&stems) {
            if token == term {
                best = best.max(2.5);
            } else if *token_stem == term_stem {
                best = best.max(2.0);
            } else if term.len() >= 4 && token.starts_with(term) {
                best = best.max(1.2);
            } else if term.len() >= 4 && levenshtein_at_most(term, token, 1) {
                best = best.max(0.9);
            }
        }
        if best == 0.0 && term.len() >= 4 {
            // Cross-word fuzzy: join adjacent tokens for split ASR words.
            for pair in tokens.windows(2) {
                let joined = format!("{}{}", pair[0], pair[1]);
                if joined == *term || levenshtein_at_most(term, &joined, 1) {
                    best = best.max(0.8);
                    break;
                }
            }
        }
        if best > 0.0 {
            score += best;
            matched += 1;
        }
    }
    if matched == 0 {
        return 0.0;
    }
    // Require all quoted phrases, and at least half the unquoted terms for multi-term queries.
    if !query.phrases.is_empty()
        && !query.phrases.iter().all(|p| {
            let words = normalize_terms(p);
            words.is_empty() || phrase_matches(&tokens, &words)
        })
    {
        return 0.0;
    }
    if query.terms.len() > 2 && matched * 2 < query.terms.len() {
        return 0.0;
    }
    score
}

fn phrase_matches(tokens: &[String], words: &[String]) -> bool {
    if words.len() > tokens.len() {
        return false;
    }
    tokens.windows(words.len()).any(|w| {
        w.iter()
            .zip(words)
            .all(|(a, b)| a == b || stem(a) == stem(b))
    })
}

fn levenshtein_at_most(a: &str, b: &str, max: usize) -> bool {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.len().abs_diff(b.len()) > max {
        return false;
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut cur = vec![i + 1; b.len() + 1];
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            cur[j + 1] = (prev[j + 1] + 1).min(cur[j] + 1).min(prev[j] + cost);
        }
        prev = cur;
    }
    prev[b.len()] <= max
}

fn truncate(text: &str, max_chars: usize) -> String {
    let cleaned: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if cleaned.chars().count() <= max_chars {
        cleaned
    } else {
        let mut s: String = cleaned.chars().take(max_chars).collect();
        s.push('…');
        s
    }
}

/// Convert provider segments into speaker-labelled meeting segments.
pub fn segments_from_provider(
    transcription: &ProviderTranscription,
    diarization: bool,
    source: &str,
) -> Vec<MeetingSegment> {
    let mic_only = source == "microphone";
    let mut out: Vec<MeetingSegment> = Vec::new();
    for seg in &transcription.segments {
        let speaker = match (&seg.speaker, diarization) {
            (Some(raw), true) => normalize_speaker(raw),
            _ => "You".to_owned(),
        };
        let _ = mic_only;
        if let Some(last) = out.last_mut() {
            if last.speaker == speaker && seg.start_ms.saturating_sub(last.end_ms) < 1500 {
                if !last.text.ends_with(' ') {
                    last.text.push(' ');
                }
                last.text.push_str(seg.text.trim());
                last.end_ms = seg.end_ms.max(last.end_ms);
                continue;
            }
        }
        out.push(MeetingSegment {
            speaker,
            start_ms: seg.start_ms,
            end_ms: seg.end_ms,
            text: seg.text.trim().to_owned(),
        });
    }
    if out.is_empty() && !transcription.text.trim().is_empty() {
        let mut by_speaker: Vec<MeetingSegment> = Vec::new();
        for line in transcription.text.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            if let Some((speaker, text)) = line.split_once(':') {
                if speaker.to_ascii_lowercase().starts_with("speaker")
                    || speaker.eq_ignore_ascii_case("you")
                {
                    by_speaker.push(MeetingSegment {
                        speaker: normalize_speaker(speaker.trim()),
                        start_ms: 0,
                        end_ms: transcription.usage.audio_ms,
                        text: text.trim().to_owned(),
                    });
                    continue;
                }
            }
            by_speaker.push(MeetingSegment {
                speaker: "You".into(),
                start_ms: 0,
                end_ms: transcription.usage.audio_ms,
                text: line.to_owned(),
            });
        }
        // Merge consecutive same-speaker lines from a raw transcript.
        let mut merged: Vec<MeetingSegment> = Vec::new();
        for seg in by_speaker {
            if let Some(last) = merged.last_mut() {
                if last.speaker == seg.speaker {
                    last.text.push(' ');
                    last.text.push_str(&seg.text);
                    continue;
                }
            }
            merged.push(seg);
        }
        out = merged;
    }
    out
}

/// Normalize Gemini speaker labels (`spk:0`, `spk_0`, `0`, `Speaker 1`) to
/// `Speaker N`.
pub fn normalize_speaker(raw: &str) -> String {
    let trimmed = raw.trim();
    let lower = trimmed.to_ascii_lowercase();
    let digits: String = lower.chars().filter(|c| c.is_ascii_digit()).collect();
    if lower.starts_with("spk") || lower.starts_with("speaker") {
        if let Ok(n) = digits.parse::<u32>() {
            return format!("Speaker {}", n + 1);
        }
    }
    let _ = lower;
    if trimmed.is_empty() {
        "Speaker 1".into()
    } else {
        trimmed.to_owned()
    }
}

/// Compute heuristic chapters from segment gaps and a fixed duration target.
/// Used when AI summaries are off.
pub fn heuristic_chapters(segments: &[MeetingSegment], max_chapter_ms: u64) -> Vec<Chapter> {
    if segments.is_empty() {
        return Vec::new();
    }
    let mut chapters: Vec<Chapter> = Vec::new();
    let mut start = segments[0].start_ms;
    let mut end = segments[0].end_ms;
    let mut texts: Vec<String> = Vec::new();
    let flush = |chapters: &mut Vec<Chapter>, start: u64, end: u64, texts: &[String]| {
        if texts.is_empty() {
            return;
        }
        let joined = texts.join(" ");
        let title = topic_title(&joined);
        let summary = truncate(&joined, 110);
        chapters.push(Chapter {
            title,
            summary,
            start_ms: start,
            end_ms: end,
        });
    };
    for seg in segments {
        let gap = seg.start_ms.saturating_sub(end) > 60_000;
        let too_long = seg.end_ms.saturating_sub(start) > max_chapter_ms;
        if !texts.is_empty() && (gap || (too_long && texts.len() >= 2)) {
            flush(&mut chapters, start, end, &texts);
            texts.clear();
            start = seg.start_ms;
        }
        end = seg.end_ms.max(end);
        texts.push(seg.text.clone());
    }
    flush(&mut chapters, start, end, &texts);
    chapters
}

fn topic_title(text: &str) -> String {
    let stop: BTreeSet<&str> = [
        "the", "and", "for", "that", "this", "with", "have", "will", "from", "about", "just",
        "like", "kita", "yang", "dan", "untuk", "dengan", "besok", "nanti", "okay", "ok", "ya",
        "jadi", "kita", "aku", "saya", "kamu", "you", "are", "was", "were", "but", "not", "can",
        "all", "its", "it's",
    ]
    .into_iter()
    .collect();
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for token in text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| t.len() >= 4)
    {
        let lower = token.to_lowercase();
        if !stop.contains(lower.as_str()) {
            *counts.entry(lower).or_default() += 1;
        }
    }
    let mut words: Vec<(String, usize)> = counts.into_iter().collect();
    words.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let title: Vec<String> = words
        .into_iter()
        .take(3)
        .map(|(w, _)| {
            let mut chars = w.chars();
            match chars.next() {
                Some(c) => format!("{}{}", c.to_uppercase(), chars.as_str()),
                None => w,
            }
        })
        .collect();
    if title.is_empty() {
        "Discussion".into()
    } else {
        title.join(" · ")
    }
}

/// Output of AI meeting summarization.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MeetingNotes {
    pub title: Option<String>,
    pub notes: Option<String>,
    pub chapters: Vec<Chapter>,
}

/// Parse the three-line TITLE/SUMMARY/CHAPTERS response.
pub fn parse_notes_response(text: &str) -> MeetingNotes {
    let mut out = MeetingNotes::default();
    for line in text.lines() {
        let line = line.trim();
        let lower = line.to_lowercase();
        if lower.starts_with("title:") {
            let title = line[6..].trim().trim_matches('"');
            if !title.is_empty() {
                out.title = Some(title.chars().take(80).collect());
            }
        } else if lower.starts_with("summary:") {
            let summary = line[8..].trim();
            if !summary.is_empty() {
                out.notes = Some(two_sentences(summary));
            }
        } else if lower.starts_with("chapters:") {
            let chapters = line[9..].trim();
            if !chapters.eq_ignore_ascii_case("none") {
                for part in chapters.split(';') {
                    if let Some(ch) = parse_chapter(part.trim()) {
                        out.chapters.push(ch);
                    }
                }
            }
        }
    }
    out
}

fn parse_chapter(text: &str) -> Option<Chapter> {
    let (clock, rest) = text.split_once(' ')?;
    let mut parts = clock.split(':');
    let minutes: u64 = parts.next()?.parse().ok()?;
    let seconds: u64 = parts.next()?.parse().ok()?;
    let start_ms = (minutes * 60 + seconds) * 1000;
    let rest = rest.trim();
    let (title, summary) = rest
        .split_once('—')
        .or_else(|| rest.split_once(" - "))
        .map(|(t, s)| (t.trim(), s.trim()))
        .unwrap_or((rest, ""));
    if title.is_empty() {
        return None;
    }
    Some(Chapter {
        title: title.chars().take(60).collect(),
        summary: summary.chars().take(160).collect(),
        start_ms,
        end_ms: 0,
    })
}

fn two_sentences(text: &str) -> String {
    let mut count = 0;
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        out.push(c);
        if matches!(c, '.' | '!' | '?') {
            // Skip closing quotes after punctuation.
            while chars
                .peek()
                .is_some_and(|n| matches!(n, '"' | '\'' | ')' | '”'))
            {
                out.push(chars.next().unwrap_or_default());
            }
            count += 1;
            if count >= 2 {
                break;
            }
        }
    }
    out.trim().to_owned()
}

/// Generate title, notes and chapters from a meeting transcript through the
/// configured text model. Progress callback receives a status line.
pub fn summarize_meeting(
    meeting: &Meeting,
    settings: &Settings,
    secrets: &Secrets,
    model: Option<&ModelSelection>,
) -> Result<(MeetingNotes, LlmOutcome), String> {
    let transcript = meeting.transcript_for_summary();
    if transcript.trim().is_empty() {
        return Err("meeting has no transcript to summarize".into());
    }
    let policy = settings.harness_policy();
    let selected = model
        .cloned()
        .or_else(|| {
            settings
                .meetings
                .summary_model
                .as_deref()
                .and_then(crate::settings::parse_model_key)
        })
        .unwrap_or_else(|| {
            ModelSelection::new(
                crate::provider::ProviderId::Gemini,
                crate::llm::DEFAULT_GEMINI_LLM,
            )
        });
    let outcome = generate_text(
        &policy,
        secrets,
        &selected,
        Some("You write concise meeting titles, notes and chapters. Never invent facts that are not in the transcript."),
        &summary_prompt(&transcript),
        0.2,
        600,
    )
    .map_err(|e| e.to_string())?;
    let notes = parse_notes_response(&outcome.text);
    Ok((notes, outcome))
}

/// Give parsed chapters end times based on the next chapter or meeting end.
pub fn close_chapters(chapters: &mut [Chapter], duration_ms: u64) {
    for i in 0..chapters.len() {
        let next = chapters
            .get(i + 1)
            .map(|c| c.start_ms)
            .unwrap_or(duration_ms);
        chapters[i].end_ms = next.max(chapters[i].start_ms);
    }
}

/// Export formats.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportFormat {
    Markdown,
    Srt,
    Vtt,
}

/// Render a meeting transcript as Markdown. `tags_frontmatter` follows the
/// Meeting tags lab; `notes_file` writes notes as a separate linked file name.
pub fn to_markdown(meeting: &Meeting, include_tags: bool, notes_file: Option<&str>) -> String {
    let mut out = String::new();
    if include_tags && !meeting.tags.is_empty() {
        out.push_str("---\ntags: [");
        out.push_str(
            &meeting
                .tags
                .iter()
                .map(|t| yaml_scalar(t))
                .collect::<Vec<_>>()
                .join(", "),
        );
        out.push_str("]\n---\n\n");
    }
    out.push_str(&format!("# {}\n\n", meeting.title));
    let started = Local
        .timestamp_millis_opt(meeting.started_at_ms)
        .single()
        .map(|dt| dt.format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_else(|| "unknown".into());
    out.push_str(&format!(
        "- Started: {started}\n- Duration: {}\n",
        meeting.duration_label()
    ));
    if let Some(provider) = &meeting.provider {
        out.push_str(&format!(
            "- Transcribed by: {}{}\n",
            provider,
            meeting
                .model
                .as_deref()
                .map(|m| format!(" / {m}"))
                .unwrap_or_default()
        ));
    }
    out.push('\n');
    if let Some(notes) = &meeting.notes {
        out.push_str("## Notes\n\n");
        out.push_str(notes);
        out.push_str("\n\n");
    }
    if let Some(summary_file) = notes_file {
        if !meeting.segments.is_empty() {
            out.push_str(&format!(
                "Notes are in [{summary_file}]({summary_file}).\n\n"
            ));
        }
    }
    if !meeting.chapters.is_empty() {
        out.push_str("## Chapters\n\n");
        for chapter in &meeting.chapters {
            out.push_str(&format!(
                "- `{}` **{}** — {}\n",
                format_clock(chapter.start_ms),
                chapter.title,
                chapter.summary
            ));
        }
        out.push('\n');
    }
    if !meeting.segments.is_empty() {
        out.push_str("## Transcript\n\n");
        for seg in &meeting.segments {
            out.push_str(&format!(
                "**{}** `{}`  \n{}\n\n",
                seg.speaker,
                format_clock(seg.start_ms),
                seg.text
            ));
        }
    }
    if !meeting.tags.is_empty() {
        out.push_str(&format!("\nTags: {}\n", meeting.tags.join(", ")));
    }
    out
}

fn yaml_scalar(text: &str) -> String {
    if text
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ' '))
        && !text.is_empty()
    {
        text.to_owned()
    } else {
        format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
    }
}

/// Render SubRip subtitles.
pub fn to_srt(meeting: &Meeting) -> String {
    let mut out = String::new();
    for (i, seg) in meeting.segments.iter().enumerate() {
        out.push_str(&format!(
            "{}\n{} --> {}\n{}: {}\n\n",
            i + 1,
            format_srt_time(seg.start_ms, false),
            format_srt_time(seg.end_ms.max(seg.start_ms + 500), false),
            seg.speaker,
            seg.text
        ));
    }
    out
}

/// Render WebVTT subtitles.
pub fn to_vtt(meeting: &Meeting) -> String {
    let mut out = String::from("WEBVTT\n\n");
    for seg in &meeting.segments {
        out.push_str(&format!(
            "{} --> {}\n<v {}>{}\n\n",
            format_srt_time(seg.start_ms, true),
            format_srt_time(seg.end_ms.max(seg.start_ms + 500), true),
            seg.speaker,
            seg.text
        ));
    }
    out
}

/// Render a transcript as a Markdown section for an agent prompt.
pub fn transcript_range_markdown(
    meeting: &Meeting,
    from_ms: u64,
    to_ms: u64,
    speaker: Option<&str>,
) -> String {
    let mut out = String::new();
    for seg in &meeting.segments {
        if seg.end_ms < from_ms || seg.start_ms > to_ms {
            continue;
        }
        if let Some(wanted) = speaker {
            if !wanted.eq_ignore_ascii_case("all") && !seg.speaker.eq_ignore_ascii_case(wanted) {
                continue;
            }
        }
        out.push_str(&format!(
            "**{}** ({}): {}\n\n",
            seg.speaker,
            format_clock(seg.start_ms),
            seg.text
        ));
    }
    out
}

/// Parse `mm:ss` or `hh:mm:ss` or plain seconds into milliseconds.
pub fn parse_clock_ms(value: &str) -> Option<u64> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    let parts: Vec<&str> = value.split(':').collect();
    if parts.len() > 3 {
        return None;
    }
    let mut total = 0u64;
    for part in parts {
        let seconds: f64 = part.parse().ok()?;
        total = total * 60 + (seconds as u64);
    }
    Some(total * 1000)
}

/// Filename stem for exported Markdown.
pub fn export_stem(meeting: &Meeting, descriptive: bool) -> String {
    let dt = Local
        .timestamp_millis_opt(meeting.started_at_ms)
        .single()
        .map(|d| d.format("%Y-%m-%d %H%M").to_string())
        .unwrap_or_else(|| meeting.id.clone());
    if descriptive {
        let slug: String = meeting
            .title
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '-' })
            .collect::<String>()
            .split('-')
            .filter(|s| !s.is_empty())
            .take(8)
            .collect::<Vec<_>>()
            .join("-");
        if slug.is_empty() {
            format!("{dt} Meeting")
        } else {
            format!("{dt} {slug}")
        }
    } else {
        format!("{dt} Meeting")
    }
}

/// Export a meeting to Markdown (and optionally a separate notes file),
/// recording the exported paths on the meeting.
pub fn export_markdown(store: &mut MeetingStore, id: &str, settings: &Settings) -> Result<PathBuf> {
    let mut meeting = store
        .get(id)
        .cloned()
        .with_context(|| format!("meeting not found: {id}"))?;
    let stem = export_stem(&meeting, settings.meetings.export_descriptive_filenames);
    let notes_file = if settings.meetings.export_notes_file && meeting.notes.is_some() {
        Some(format!("{stem} Notes.md"))
    } else {
        None
    };
    let markdown = to_markdown(
        &meeting,
        settings.meetings.tags_enabled,
        notes_file.as_deref(),
    );
    let path = store.dir.join(format!("{stem}.md"));
    std::fs::write(&path, markdown)?;
    meeting
        .exported_files
        .push(path.to_string_lossy().into_owned());
    if let Some(notes_name) = notes_file {
        let notes_path = store.dir.join(&notes_name);
        let notes_md = format!(
            "# {} — Notes\n\n{}\n\n[Transcript]({}.md)\n",
            meeting.title,
            meeting.notes.clone().unwrap_or_default(),
            stem
        );
        std::fs::write(&notes_path, notes_md)?;
        meeting
            .exported_files
            .push(notes_path.to_string_lossy().into_owned());
    }
    store.upsert(meeting)?;
    Ok(path)
}

/// Parse a "3d"/"today"/date value for meetings (reuses history parsing).
pub fn parse_since(value: &str) -> Option<i64> {
    crate::history::parse_since(value, now_ms())
}

/// Build a Meeting from a provider transcription and save audio bytes.
pub fn finish_transcription(
    store: &mut MeetingStore,
    meeting: &mut Meeting,
    transcription: &ProviderTranscription,
    wav_bytes: &[u8],
    settings: &Settings,
) -> Result<()> {
    let folder = meeting_dir(&store.dir, &meeting.id);
    std::fs::create_dir_all(&folder)?;
    let audio_name = "audio.wav";
    std::fs::write(folder.join(audio_name), wav_bytes)?;
    meeting.audio_file = Some(audio_name.into());
    meeting.audio_retained = true;
    meeting.ended_at_ms.get_or_insert(now_ms());
    meeting.duration_ms =
        crate::audio::wav_duration_ms(wav_bytes).max(transcription.usage.audio_ms);
    meeting.segments = segments_from_provider(
        transcription,
        settings.meetings.diarization,
        &meeting.source,
    );
    meeting.provider = Some(transcription.provider.as_str().to_owned());
    meeting.model = Some(transcription.model.clone());
    meeting.status = MeetingStatus::Finished;
    meeting.error = None;
    if let Some(lang) = &transcription.language {
        meeting.language = lang.clone();
    }
    if settings.meetings.live_chapters {
        let mut chapters = heuristic_chapters(&meeting.segments, 5 * 60_000);
        close_chapters(&mut chapters, meeting.duration_ms);
        meeting.chapters = chapters;
    }
    store.upsert(meeting.clone())?;
    Ok(())
}

/// Load the current time as a duration helper for tests.
pub fn elapsed_ms(start: std::time::Instant) -> u64 {
    start.elapsed().as_millis() as u64
}

/// Human relative age ("today", "yesterday", "3 days ago").
pub fn relative_day(timestamp_ms: i64, now: i64) -> String {
    let dt = Local.timestamp_millis_opt(timestamp_ms).single();
    let now_dt = Local.timestamp_millis_opt(now).single();
    match (dt, now_dt) {
        (Some(a), Some(b)) => {
            let days = (b.date_naive() - a.date_naive()).num_days();
            match days {
                0 => "today".into(),
                1 => "yesterday".into(),
                n if n > 1 => format!("{n} days ago"),
                _ => a.format("%b %d").to_string(),
            }
        }
        _ => String::new(),
    }
}

/// Delay used by meeting auto-stop watchers (placeholder for settings).
pub const CALL_END_GRACE: Duration = Duration::from_secs(30);

/// Known call providers on Windows: (key, display label, matching tokens).
pub const CALL_PROVIDERS: &[(&str, &str, &[&str])] = &[
    ("teams", "Microsoft Teams", &["teams", "ms-teams"]),
    ("zoom", "Zoom", &["zoom"]),
    (
        "meet",
        "Google Meet",
        &["google meet", "meet.google", "meet - "],
    ),
    ("discord", "Discord", &["discord"]),
    ("slack", "Slack", &["slack", "huddle"]),
    ("webex", "Webex", &["webex"]),
    ("whatsapp", "WhatsApp", &["whatsapp"]),
    ("facetime", "FaceTime", &["facetime"]),
];

/// Heuristic call detection from running process names and visible window
/// titles. Processes that idle in the tray (Teams, Discord, Slack) only count
/// when a window title looks like an active call; Zoom counts by title too.
pub fn detect_call_apps(processes: &[String], titles: &[String]) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = Vec::new();
    let lower_procs: Vec<String> = processes.iter().map(|p| p.to_ascii_lowercase()).collect();
    let lower_titles: Vec<String> = titles.iter().map(|t| t.to_ascii_lowercase()).collect();
    let call_words = [
        "meeting",
        "call",
        "huddle",
        "zoom",
        "webex",
        "google meet",
        "meet.google",
        "facetime",
        "conference",
        "in a call",
        "通话",
        "会议",
        "视频",
    ];
    for (key, label, tokens) in CALL_PROVIDERS {
        let proc_match = tokens
            .iter()
            .any(|token| lower_procs.iter().any(|p| p.contains(token)));
        let title_match = tokens.iter().any(|token| {
            lower_titles.iter().any(|t| {
                let named = t.contains(token) && call_words.iter().any(|w| t.contains(w));
                // Teams meeting windows are titled "<Meeting> | Microsoft Teams".
                let teams_window =
                    *key == "teams" && t.contains("microsoft teams") && t.contains(" | ");
                named || teams_window
            })
        });
        let active = match *key {
            // Always-on tray apps only count when a call window exists.
            "teams" | "discord" | "slack" | "whatsapp" => title_match,
            _ => proc_match || title_match,
        };
        if active && !found.iter().any(|(k, _)| k == key) {
            found.push((key.to_string(), label.to_string()));
        }
    }
    found
}

/// Policy for a detected call provider (`ask`, `always_record`, `never_offer`).
pub fn call_policy(settings: &Settings, provider_key: &str) -> String {
    settings
        .meetings
        .providers
        .iter()
        .find(|p| p.key.eq_ignore_ascii_case(provider_key))
        .map(|p| p.policy.clone())
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| {
            if settings.meetings.default_policy.is_empty() {
                "ask".into()
            } else {
                settings.meetings.default_policy.clone()
            }
        })
}

/// Apply speaker-name heuristics on top of diarization labels: microphone
/// segments stay `You`, remote voices become `Speaker 1..N` (or the existing
/// label when one is present).
pub fn label_speakers(segments: &mut [MeetingSegment], mic_track: bool) {
    let mut map: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let mut next = 1usize;
    for seg in segments.iter_mut() {
        let trimmed = seg.text.trim().to_owned();
        if trimmed.is_empty() {
            continue;
        }
        seg.text = trimmed;
        if mic_track {
            seg.speaker = "You".into();
            continue;
        }
        let raw = seg.speaker.trim();
        let normalized = if raw.is_empty() || raw.eq_ignore_ascii_case("them") {
            let entry = map.entry("them".into()).or_insert_with(|| {
                let name = format!("Speaker {next}");
                next += 1;
                name
            });
            entry.clone()
        } else if let Some(stripped) = raw.strip_prefix("Speaker ") {
            let entry = map.entry(raw.to_ascii_lowercase()).or_insert_with(|| {
                let name = format!("Speaker {stripped}");
                next = next.max(stripped.parse::<usize>().unwrap_or(1) + 1);
                name
            });
            entry.clone()
        } else {
            normalize_speaker(raw)
        };
        seg.speaker = normalized;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::{ProviderId, TranscriptSegment, WordTiming};

    fn sample_meeting() -> Meeting {
        Meeting {
            id: "20261218-100000-abcd".into(),
            title: "Weekly sync".into(),
            started_at_ms: 1_797_500_000_000,
            ended_at_ms: None,
            duration_ms: 125_000,
            language: "en".into(),
            status: MeetingStatus::Finished,
            source: "microphone".into(),
            tags: vec!["release".into(), "sync".into()],
            notes: Some("The team reviewed the release schedule. Launch stays on Friday.".into()),
            segments: vec![
                MeetingSegment {
                    speaker: "You".into(),
                    start_ms: 0,
                    end_ms: 4000,
                    text: "Let's review the release schedule for Friday.".into(),
                },
                MeetingSegment {
                    speaker: "Speaker 2".into(),
                    start_ms: 5000,
                    end_ms: 9000,
                    text: "The parser tests are passing now.".into(),
                },
            ],
            ..Default::default()
        }
    }

    fn sample_transcript() -> ProviderTranscription {
        ProviderTranscription {
            provider: ProviderId::Gemini,
            model: "gemini-transcribe-1".into(),
            text: "Hello there. How are you?".into(),
            language: Some("en".into()),
            latency_ms: 100,
            words: vec![
                WordTiming {
                    word: "Hello".into(),
                    start_ms: 0,
                    end_ms: 400,
                    language: None,
                    speaker: Some("spk:0".into()),
                },
                WordTiming {
                    word: "there.".into(),
                    start_ms: 400,
                    end_ms: 900,
                    language: None,
                    speaker: Some("spk:0".into()),
                },
                WordTiming {
                    word: "How".into(),
                    start_ms: 1500,
                    end_ms: 1800,
                    language: None,
                    speaker: Some("spk:1".into()),
                },
                WordTiming {
                    word: "are".into(),
                    start_ms: 1800,
                    end_ms: 2000,
                    language: None,
                    speaker: Some("spk:1".into()),
                },
                WordTiming {
                    word: "you?".into(),
                    start_ms: 2000,
                    end_ms: 2400,
                    language: None,
                    speaker: Some("spk:1".into()),
                },
            ],
            segments: vec![
                TranscriptSegment {
                    speaker: Some("spk:0".into()),
                    start_ms: 0,
                    end_ms: 900,
                    text: "Hello there.".into(),
                },
                TranscriptSegment {
                    speaker: Some("spk:1".into()),
                    start_ms: 1500,
                    end_ms: 2400,
                    text: "How are you?".into(),
                },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn markdown_export_has_frontmatter_speakers_and_notes() {
        let m = sample_meeting();
        let md = to_markdown(&m, true, None);
        assert!(md.starts_with("---\ntags: [release, sync]\n---\n"));
        assert!(md.contains("# Weekly sync"));
        assert!(md.contains("## Notes"));
        assert!(md.contains("**You** `00:00`"));
        assert!(md.contains("**Speaker 2** `00:05`"));
        let md_no_tags = to_markdown(&m, false, None);
        assert!(!md_no_tags.starts_with("---"));
    }

    #[test]
    fn srt_and_vtt_have_expected_time_formats() {
        let m = sample_meeting();
        let srt = to_srt(&m);
        assert!(srt.starts_with("1\n00:00:00,000 --> 00:00:04,000\nYou: "));
        let vtt = to_vtt(&m);
        assert!(vtt.starts_with("WEBVTT\n\n00:00:00.000 --> 00:00:04.000\n<v You>"));
    }

    #[test]
    fn search_is_stemmed_fuzzy_and_respects_quotes() {
        let dir = tempfile::tempdir().expect("dir");
        let mut store = MeetingStore::load(dir.path());
        store.upsert(sample_meeting()).expect("save");
        let hits = store.search("release schedule", None, 10);
        assert!(!hits.is_empty());
        assert_eq!(hits[0].meeting_id, "20261218-100000-abcd");
        // Stemmed: "test" matches "tests"; fuzzy: "parsr" matches "parser".
        assert!(!store.search("test", None, 10).is_empty());
        assert!(!store.search("parsr", None, 10).is_empty());
        // Exact phrase in quotes.
        assert!(!store.search("\"release schedule\"", None, 10).is_empty());
        assert!(store.search("\"schedule release\"", None, 10).is_empty());
        // Tags are searchable through title/notes meta.
        assert!(!store.search("sync", None, 10).is_empty());
    }

    #[test]
    fn provider_segments_normalize_speakers() {
        let tx = sample_transcript();
        let segs = segments_from_provider(&tx, true, "microphone+system");
        assert_eq!(segs.len(), 2, "got {segs:?}");
        assert_eq!(segs[0].speaker, "Speaker 1");
        assert_eq!(segs[1].speaker, "Speaker 2");
        let collapsed = segments_from_provider(&tx, false, "microphone");
        // With diarization off, nearby segments collapse into one "You" turn.
        assert_eq!(collapsed.len(), 1, "got {collapsed:?}");
        assert!(collapsed.iter().all(|s| s.speaker == "You"));
        assert!(
            collapsed[0].text.contains("Hello there.")
                && collapsed[0].text.contains("How are you?")
        );
    }

    #[test]
    fn notes_response_parses_title_summary_chapters() {
        let parsed = parse_notes_response(
            "TITLE: Release planning\nSUMMARY: The team reviewed the schedule. Launch stays on Friday. Extra sentence dropped.\nCHAPTERS: 00:00 Schedule — Review the release timeline; 02:05 Testing — Parser tests now pass",
        );
        assert_eq!(parsed.title.as_deref(), Some("Release planning"));
        let notes = parsed.notes.expect("notes");
        assert_eq!(
            notes,
            "The team reviewed the schedule. Launch stays on Friday."
        );
        assert_eq!(parsed.chapters.len(), 2);
        assert_eq!(parsed.chapters[1].title, "Testing");
        assert_eq!(parsed.chapters[1].start_ms, 125_000);
    }

    #[test]
    fn heuristic_chapters_split_long_meetings() {
        let segs = vec![
            MeetingSegment {
                speaker: "You".into(),
                start_ms: 0,
                end_ms: 1000,
                text: "We discuss the parser architecture and tests.".into(),
            },
            MeetingSegment {
                speaker: "You".into(),
                start_ms: 131_000,
                end_ms: 132_000,
                text: "Next we plan the release schedule and deployment.".into(),
            },
        ];
        let chapters = heuristic_chapters(&segs, 60_000);
        assert_eq!(chapters.len(), 2);
        assert!(chapters[0].title.contains("Parser"));
    }

    #[test]
    fn retention_and_audio_retention_work() {
        let dir = tempfile::tempdir().expect("dir");
        let mut store = MeetingStore::load(dir.path());
        let mut m = sample_meeting();
        m.id = "m1".into();
        std::fs::create_dir_all(dir.path().join("m1")).expect("dir");
        std::fs::write(dir.path().join("m1/audio.wav"), b"wav").expect("audio");
        m.audio_file = Some("audio.wav".into());
        store.upsert(m).expect("save");
        let now = 1_797_500_000_000 + 10 * 86_400_000;
        // Retention month keeps meeting, audio retention day removes the file.
        let removed = store.prune(Retention::Month, Some(Retention::Day), now);
        assert_eq!(removed, 0);
        let stored = store.get("m1").expect("meeting");
        assert!(!stored.audio_retained);
        assert!(!dir.path().join("m1/audio.wav").exists());
        // After > 30 days the meeting folder is removed.
        let later = 1_797_500_000_000 + 40 * 86_400_000;
        assert_eq!(store.prune(Retention::Month, None, later), 1);
        assert!(!dir.path().join("m1").exists());
    }

    #[test]
    fn exports_write_markdown_and_notes_files_and_delete_cleans_them() {
        let dir = tempfile::tempdir().expect("dir");
        let mut store = MeetingStore::load(dir.path());
        store.upsert(sample_meeting()).expect("save");
        let mut settings = Settings::default();
        settings.meetings.export_notes_file = true;
        settings.meetings.export_descriptive_filenames = true;
        let path = export_markdown(&mut store, "20261218-100000-abcd", &settings).expect("export");
        assert!(path.exists());
        let text = std::fs::read_to_string(&path).expect("md");
        assert!(text.contains("Notes are in"));
        assert!(
            text.contains("Weekly-sync")
                || text.contains("Weekly-sync.md")
                || text.contains("Notes.md")
        );
        let meeting = store.get("20261218-100000-abcd").expect("meeting");
        assert_eq!(meeting.exported_files.len(), 2);
        let exported = meeting.exported_files[0].clone();
        store.delete("20261218-100000-abcd").expect("delete");
        assert!(!Path::new(&exported).exists());
    }

    #[test]
    fn clock_parsers_round_trip() {
        assert_eq!(parse_clock_ms("1:05"), Some(65_000));
        assert_eq!(parse_clock_ms("01:02:03"), Some(3_723_000));
        assert_eq!(format_clock(65_000), "01:05");
        assert_eq!(format_clock(3_723_000), "1:02:03");
    }

    #[test]
    fn call_detection_respects_active_call_windows() {
        // Idle Teams in the tray with no call window is not a call.
        let idle = detect_call_apps(
            &["ms-teams.exe".into(), "explorer.exe".into()],
            &["Microsoft Teams".into(), "Inbox".into()],
        );
        assert!(idle.is_empty());
        let meeting = detect_call_apps(
            &["ms-teams.exe".into(), "chrome.exe".into()],
            &[
                "Weekly sync | Microsoft Teams".into(),
                "Google Meet - abc-defg".into(),
            ],
        );
        let keys: Vec<&str> = meeting.iter().map(|(k, _)| k.as_str()).collect();
        assert!(keys.contains(&"teams"));
        assert!(keys.contains(&"meet"));
        assert!(detect_call_apps(&["Zoom.exe".into()], &[])
            .iter()
            .any(|(k, _)| k == "zoom"));
    }

    #[test]
    fn call_policy_uses_provider_override_then_default() {
        let mut settings = Settings::default();
        assert_eq!(call_policy(&settings, "zoom"), "ask");
        settings.meetings.default_policy = "never_offer".into();
        assert_eq!(call_policy(&settings, "zoom"), "never_offer");
        settings
            .meetings
            .providers
            .push(crate::settings::MeetingProvider {
                key: "zoom".into(),
                label: "Zoom".into(),
                policy: "always_record".into(),
            });
        assert_eq!(call_policy(&settings, "zoom"), "always_record");
        assert_eq!(call_policy(&settings, "teams"), "never_offer");
    }

    #[test]
    fn label_speakers_assigns_them_and_you() {
        let mut remote = vec![
            MeetingSegment {
                speaker: "Them".into(),
                start_ms: 0,
                end_ms: 1000,
                text: " hi ".into(),
            },
            MeetingSegment {
                speaker: "Speaker 2".into(),
                start_ms: 1000,
                end_ms: 2000,
                text: "yo".into(),
            },
            MeetingSegment {
                speaker: "them".into(),
                start_ms: 2000,
                end_ms: 3000,
                text: "again".into(),
            },
        ];
        label_speakers(&mut remote, false);
        assert_eq!(remote[0].speaker, "Speaker 1");
        assert_eq!(remote[0].text, "hi");
        assert_eq!(remote[1].speaker, "Speaker 2");
        assert_eq!(remote[2].speaker, "Speaker 1");
        let mut mic = vec![MeetingSegment {
            speaker: "Speaker 9".into(),
            start_ms: 0,
            end_ms: 1,
            text: "x".into(),
        }];
        label_speakers(&mut mic, true);
        assert_eq!(mic[0].speaker, "You");
    }
}
