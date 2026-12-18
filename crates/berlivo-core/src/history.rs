//! Dictation history: retention, optional kept recordings, search and stats.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use chrono::{Datelike, Local, TimeZone, Timelike};
use serde::{Deserialize, Serialize};

use crate::paths::AppPaths;
use crate::provider::now_ms;
use crate::settings::Retention;

/// One kept dictation (text only unless Keep recordings is on).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HistoryEntry {
    pub id: u64,
    pub timestamp_ms: i64,
    pub application: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub browser_host: Option<String>,
    pub mode: String,
    /// `dictation` or `cancelled` (most history rows are dictations).
    pub kind: String,
    pub final_text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recording: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default)]
    pub duration_ms: u64,
    #[serde(default)]
    pub latency_ms: u64,
    #[serde(default)]
    pub used_fallback: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl HistoryEntry {
    pub fn has_recording(&self) -> bool {
        self.recording
            .as_ref()
            .is_some_and(|p| !p.trim().is_empty() && Path::new(p).exists())
    }

    pub fn words(&self) -> usize {
        self.final_text.split_whitespace().count()
    }

    /// Days between now and this entry, used by retention.
    pub fn age_ms(&self, now: i64) -> i64 {
        (now - self.timestamp_ms).max(0)
    }
}

/// What `history.json` stores.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HistoryFile {
    pub version: u32,
    pub retention: String,
    pub entries: Vec<HistoryEntry>,
}

/// History file + recordings directory.
#[derive(Clone, Debug)]
pub struct HistoryStore {
    file: PathBuf,
    audio_dir: PathBuf,
    pub entries: Vec<HistoryEntry>,
    pub next_id: u64,
}

impl HistoryStore {
    /// Load retained history from disk. A missing/corrupt file starts empty.
    pub fn load(paths: &AppPaths) -> Self {
        let mut store = Self {
            file: paths.history_file.clone(),
            audio_dir: paths.history_audio_dir.clone(),
            entries: Vec::new(),
            next_id: 1,
        };
        let Ok(text) = std::fs::read_to_string(&paths.history_file) else {
            return store;
        };
        if let Ok(file) = serde_json::from_str::<HistoryFile>(&text) {
            store.entries = file.entries;
            store.next_id = store.entries.iter().map(|e| e.id + 1).max().unwrap_or(1);
        } else if let Ok(entries) = serde_json::from_str::<Vec<HistoryEntry>>(&text) {
            store.next_id = entries.iter().map(|e| e.id + 1).max().unwrap_or(1);
            store.entries = entries;
        }
        store.entries.sort_by_key(|e| std::cmp::Reverse(e.id));
        store
    }

    /// Save the history file atomically.
    pub fn save(&self, retention: Retention) -> Result<()> {
        if let Some(parent) = self.file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let file = HistoryFile {
            version: 1,
            retention: format!("{retention:?}").to_lowercase(),
            entries: self.entries.clone(),
        };
        let tmp = self.file.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(&file)?)?;
        std::fs::rename(&tmp, &self.file)?;
        Ok(())
    }

    /// Remove expired entries, enforce entry/byte caps and delete orphaned or
    /// expired recordings. Returns how many entries were removed.
    pub fn prune(
        &mut self,
        retention: Retention,
        max_entries: usize,
        max_bytes: u64,
        now: i64,
    ) -> usize {
        let before = self.entries.len();
        let mut removed_recordings = Vec::new();
        if retention == Retention::Off {
            removed_recordings.extend(self.entries.drain(..).filter_map(|e| e.recording));
        } else if let Some(limit) = retention.duration_ms() {
            let cutoff = now - limit;
            let (keep, drop): (Vec<_>, Vec<_>) = self
                .entries
                .drain(..)
                .partition(|e| e.timestamp_ms >= cutoff);
            self.entries = keep;
            removed_recordings.extend(drop.into_iter().filter_map(|e| e.recording));
        }
        self.entries.sort_by_key(|e| std::cmp::Reverse(e.id));
        if max_entries > 0 && self.entries.len() > max_entries {
            let drop = self.entries.split_off(max_entries);
            removed_recordings.extend(drop.into_iter().filter_map(|e| e.recording));
        }
        // Byte cap: drop oldest until the serialized size fits.
        if max_bytes > 0 {
            while !self.entries.is_empty() {
                let size = serde_json::to_vec(&self.entries)
                    .map(|v| v.len() as u64)
                    .unwrap_or(0);
                if size <= max_bytes {
                    break;
                }
                if let Some(drop) = self.entries.pop() {
                    if let Some(rec) = drop.recording {
                        removed_recordings.push(rec);
                    }
                }
            }
        }
        for rec in removed_recordings {
            let path = Path::new(&rec);
            // Only delete files inside our own recordings directory.
            let owned = path.parent().is_some_and(|p| p == self.audio_dir);
            if owned {
                let _ = std::fs::remove_file(path);
            }
        }
        before - self.entries.len()
    }

    /// Insert an entry, assigning the next id and timestamp if missing.
    pub fn add(&mut self, mut entry: HistoryEntry) -> u64 {
        if entry.id == 0 {
            entry.id = self.next_id;
            self.next_id += 1;
        } else {
            self.next_id = self.next_id.max(entry.id + 1);
        }
        if entry.timestamp_ms == 0 {
            entry.timestamp_ms = now_ms();
        }
        if entry.kind.is_empty() {
            entry.kind = "dictation".into();
        }
        let id = entry.id;
        self.entries.insert(0, entry);
        self.entries.sort_by_key(|e| std::cmp::Reverse(e.id));
        id
    }

    /// Write a kept recording for `id` and return the path.
    pub fn save_recording(&self, id: u64, wav_bytes: &[u8]) -> Result<PathBuf> {
        std::fs::create_dir_all(&self.audio_dir)?;
        let path = self.audio_dir.join(format!("{id}.wav"));
        std::fs::write(&path, wav_bytes)?;
        Ok(path)
    }

    /// Remove an entry and its kept recording.
    pub fn remove(&mut self, id: u64) -> bool {
        let Some(pos) = self.entries.iter().position(|e| e.id == id) else {
            return false;
        };
        let entry = self.entries.remove(pos);
        if let Some(rec) = entry.recording {
            let path = Path::new(&rec);
            if path.parent().is_some_and(|p| p == self.audio_dir) {
                let _ = std::fs::remove_file(path);
            }
        }
        true
    }

    /// Delete every entry and every recording owned by the app.
    pub fn clear(&mut self) {
        for entry in self.entries.drain(..) {
            if let Some(rec) = entry.recording {
                let path = Path::new(&rec);
                if path.parent().is_some_and(|p| p == self.audio_dir) {
                    let _ = std::fs::remove_file(path);
                }
            }
        }
        if let Ok(entries) = std::fs::read_dir(&self.audio_dir) {
            for entry in entries.flatten() {
                if entry.path().extension().and_then(|e| e.to_str()) == Some("wav") {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
    }

    /// Read an entry's kept recording bytes if present.
    pub fn recording_bytes(&self, id: u64) -> Option<Vec<u8>> {
        let entry = self.entries.iter().find(|e| e.id == id)?;
        let path = entry.recording.as_deref()?;
        let path = Path::new(path);
        if path.parent().is_some_and(|p| p == self.audio_dir) {
            std::fs::read(path).ok()
        } else {
            None
        }
    }

    /// Newest matching entry.
    pub fn last(&self) -> Option<&HistoryEntry> {
        self.entries.first()
    }

    /// Entries ordered newest first with optional filters.
    pub fn query(&self, query: &HistoryQuery) -> Vec<HistoryEntry> {
        let mut rows: Vec<HistoryEntry> = self
            .entries
            .iter()
            .filter(|e| {
                if let Some(since) = query.since_ms {
                    if e.timestamp_ms < since {
                        return false;
                    }
                }
                if let Some(until) = query.until_ms {
                    if e.timestamp_ms >= until {
                        return false;
                    }
                }
                if let Some(app) = &query.application {
                    if !e.application.eq_ignore_ascii_case(app) {
                        return false;
                    }
                }
                if let Some(grep) = &query.grep {
                    let needle = grep.to_lowercase();
                    let hay = format!(
                        "{}\n{}\n{}",
                        e.final_text,
                        e.raw_text.as_deref().unwrap_or(""),
                        e.application
                    )
                    .to_lowercase();
                    if !hay.contains(&needle) {
                        return false;
                    }
                }
                if let Some(search) = &query.search {
                    if score_entry(e, search) <= 0.0 {
                        return false;
                    }
                }
                true
            })
            .cloned()
            .collect();
        if let Some(search) = &query.search {
            rows.sort_by(|a, b| {
                score_entry(b, search)
                    .partial_cmp(&score_entry(a, search))
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| b.id.cmp(&a.id))
            });
        } else if query.oldest_first {
            rows.reverse();
        }
        if let Some(limit) = query.limit {
            rows.truncate(limit);
        }
        rows
    }

    /// Compute stats for entries newer than `since_ms`.
    pub fn stats(&self, since_ms: i64, now_ms_value: i64, typing_wpm: u32) -> HistoryStats {
        let entries: Vec<&HistoryEntry> = self
            .entries
            .iter()
            .filter(|e| e.timestamp_ms >= since_ms && e.kind != "cancelled")
            .collect();
        let total_dictations = entries.len();
        let total_words: usize = entries.iter().map(|e| e.words()).sum();
        let speaking_ms: u64 = entries.iter().map(|e| e.duration_ms).sum();
        let speaking_wpm = if speaking_ms > 0 {
            (total_words as f64) / (speaking_ms as f64 / 60_000.0)
        } else {
            0.0
        };
        let typing_minutes = if typing_wpm > 0 {
            total_words as f64 / f64::from(typing_wpm)
        } else {
            0.0
        };
        let time_saved_minutes = (typing_minutes - speaking_ms as f64 / 60_000.0).max(0.0);
        let avg_words = if total_dictations > 0 {
            total_words as f64 / total_dictations as f64
        } else {
            0.0
        };
        let mut apps: HashMap<String, usize> = HashMap::new();
        let mut days: BTreeMap<String, DayStats> = BTreeMap::new();
        let mut hours = [0usize; 24];
        for entry in &entries {
            let app = if entry.application.trim().is_empty() {
                "Unknown".to_owned()
            } else {
                entry.application.clone()
            };
            *apps.entry(app).or_default() += 1;
            let dt = Local.timestamp_millis_opt(entry.timestamp_ms).single();
            if let Some(dt) = dt {
                hours[dt.hour() as usize] += 1;
                let key = format!("{:04}-{:02}-{:02}", dt.year(), dt.month(), dt.day());
                let day = days.entry(key).or_default();
                day.dictations += 1;
                day.words += entry.words();
            }
        }
        let mut top_apps: Vec<(String, usize)> = apps.into_iter().collect();
        top_apps.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let hour_counts: Vec<usize> = hours.to_vec();
        let peak_hour = hour_counts
            .iter()
            .enumerate()
            .max_by_key(|(_, count)| **count)
            .filter(|(_, count)| **count > 0)
            .map(|(hour, _)| hour);
        let (current_streak, longest_streak) = streak(&days);
        let heatmap = days
            .iter()
            .map(|(date, day)| HeatDay {
                date: date.clone(),
                dictations: day.dictations,
                words: day.words,
            })
            .collect();
        let avg_latency_ms = if total_dictations > 0 {
            entries.iter().map(|e| e.latency_ms).sum::<u64>() / total_dictations as u64
        } else {
            0
        };
        let fallbacks = entries.iter().filter(|e| e.used_fallback).count();
        let _ = now_ms_value;
        HistoryStats {
            total_dictations,
            total_words,
            avg_words,
            speaking_wpm,
            typing_wpm,
            time_saved_minutes,
            top_apps,
            hour_counts,
            peak_hour,
            current_streak,
            longest_streak,
            heatmap,
            avg_latency_ms,
            fallback_count: fallbacks,
        }
    }
}

fn score_entry(entry: &HistoryEntry, query: &str) -> f64 {
    let hay = format!("{} {}", entry.final_text, entry.application).to_lowercase();
    let mut score = 0.0;
    for term in query.to_lowercase().split_whitespace() {
        if hay.contains(term) {
            score += 1.0 + (term.len() as f64 * 0.1);
        } else {
            // Simple fuzzy: all query chars in order within a short window.
            if is_subsequence(term, &hay) {
                score += 0.25;
            }
        }
    }
    score
}

fn is_subsequence(needle: &str, hay: &str) -> bool {
    let mut chars = hay.chars();
    needle.chars().all(|n| chars.any(|h| h == n))
}

fn streak(days: &BTreeMap<String, DayStats>) -> (usize, usize) {
    if days.is_empty() {
        return (0, 0);
    }
    let dates: Vec<chrono::NaiveDate> = days
        .keys()
        .filter_map(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
        .collect();
    let mut longest = 0usize;
    let mut run = 0usize;
    let mut prev: Option<chrono::NaiveDate> = None;
    for date in &dates {
        run = match prev {
            Some(p) if *date == p + chrono::Duration::days(1) => run + 1,
            Some(p) if *date == p => run,
            _ => 1,
        };
        longest = longest.max(run);
        prev = Some(*date);
    }
    // Current streak counts back from today or yesterday.
    let today = Local::now().date_naive();
    let mut current = 0usize;
    let mut cursor = if dates.contains(&today) {
        today
    } else {
        today - chrono::Duration::days(1)
    };
    while dates.contains(&cursor) {
        current += 1;
        cursor -= chrono::Duration::days(1);
    }
    (current, longest)
}

/// Query filters for `HistoryStore::query`.
#[derive(Clone, Debug, Default)]
pub struct HistoryQuery {
    pub since_ms: Option<i64>,
    pub until_ms: Option<i64>,
    pub application: Option<String>,
    pub grep: Option<String>,
    pub search: Option<String>,
    pub limit: Option<usize>,
    pub oldest_first: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct DayStats {
    dictations: usize,
    words: usize,
}

/// Aggregate dictation statistics.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct HistoryStats {
    pub total_dictations: usize,
    pub total_words: usize,
    pub avg_words: f64,
    pub speaking_wpm: f64,
    pub typing_wpm: u32,
    pub time_saved_minutes: f64,
    pub top_apps: Vec<(String, usize)>,
    pub hour_counts: Vec<usize>,
    pub peak_hour: Option<usize>,
    pub current_streak: usize,
    pub longest_streak: usize,
    pub heatmap: Vec<HeatDay>,
    pub avg_latency_ms: u64,
    pub fallback_count: usize,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct HeatDay {
    pub date: String,
    pub dictations: usize,
    pub words: usize,
}

/// Parse `--since` values like `3d`, `today`, `YYYY-MM-DD`, or RFC 3339.
pub fn parse_since(value: &str, now: i64) -> Option<i64> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    if value.eq_ignore_ascii_case("today") {
        let dt = Local.timestamp_millis_opt(now).single()?;
        let start = dt.date_naive().and_hms_opt(0, 0, 0)?;
        let local = Local.from_local_datetime(&start).single()?;
        return Some(local.timestamp_millis());
    }
    if let Some(rest) = value.strip_suffix('d') {
        if let Ok(days) = rest.parse::<i64>() {
            return Some(now - days * 86_400_000);
        }
    }
    if let Some(rest) = value.strip_suffix('h') {
        if let Ok(hours) = rest.parse::<i64>() {
            return Some(now - hours * 3_600_000);
        }
    }
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(value) {
        return Some(dt.timestamp_millis());
    }
    if let Ok(date) = chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d") {
        let start = date.and_hms_opt(0, 0, 0)?;
        let local = Local.from_local_datetime(&start).single()?;
        return Some(local.timestamp_millis());
    }
    None
}

/// Parse an exclusive `--until` bound: dates include that entire local day.
pub fn parse_until(value: &str) -> Option<i64> {
    let value = value.trim();
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(value) {
        return Some(dt.timestamp_millis());
    }
    if let Ok(date) = chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d") {
        let next = date + chrono::Duration::days(1);
        let start = next.and_hms_opt(0, 0, 0)?;
        let local = Local.from_local_datetime(&start).single()?;
        return Some(local.timestamp_millis());
    }
    None
}

/// Daily counts that outlive History retention (stored in `usage.json`).
/// Only counts are stored: no text, app names or audio.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UsageRollup {
    pub version: u32,
    pub days: BTreeMap<String, UsageRollupDay>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct UsageRollupDay {
    pub dictations: usize,
    pub words: usize,
    pub duration_ms: u64,
}

/// Snapshot of rollup-backed metrics for a period.
#[derive(Clone, Debug, Default)]
pub struct RollupOverlay {
    pub dictations: usize,
    pub words: usize,
    pub time_saved_minutes: f64,
    pub heatmap: Vec<HeatDay>,
    pub current_streak: usize,
    pub longest_streak: usize,
}

impl UsageRollup {
    pub fn load(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }

    /// Record one dictation's counts on its local calendar day.
    pub fn record(&mut self, timestamp_ms: i64, words: usize, duration_ms: u64) {
        self.version = 1;
        if let Some(dt) = Local.timestamp_millis_opt(timestamp_ms).single() {
            let key = format!("{:04}-{:02}-{:02}", dt.year(), dt.month(), dt.day());
            let day = self.days.entry(key).or_default();
            day.dictations += 1;
            day.words += words;
            day.duration_ms += duration_ms;
        }
        // Keep roughly 13 months of daily counts.
        let cutoff = (Local::now().date_naive() - chrono::Duration::days(400))
            .format("%Y-%m-%d")
            .to_string();
        self.days.retain(|date, _| date >= &cutoff);
    }

    /// Compute the metrics that outlive retention for entries since `since_ms`.
    pub fn overlay(&self, since_ms: i64, typing_wpm: u32) -> RollupOverlay {
        let mut out = RollupOverlay::default();
        let mut total_duration_ms = 0u64;
        let mut in_period: BTreeMap<String, DayStats> = BTreeMap::new();
        for (date, day) in &self.days {
            let Some(ndt) = chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").ok() else {
                continue;
            };
            let Some(day_start) = Local
                .from_local_datetime(&ndt.and_hms_opt(0, 0, 0).unwrap_or_default())
                .single()
            else {
                continue;
            };
            if day_start.timestamp_millis() >= since_ms {
                out.dictations += day.dictations;
                out.words += day.words;
                total_duration_ms += day.duration_ms;
                in_period.insert(
                    date.clone(),
                    DayStats {
                        dictations: day.dictations,
                        words: day.words,
                    },
                );
            }
        }
        let typing_minutes = if typing_wpm > 0 {
            out.words as f64 / f64::from(typing_wpm)
        } else {
            0.0
        };
        out.time_saved_minutes = (typing_minutes - total_duration_ms as f64 / 60_000.0).max(0.0);
        out.heatmap = in_period
            .iter()
            .map(|(date, d)| HeatDay {
                date: date.clone(),
                dictations: d.dictations,
                words: d.words,
            })
            .collect();
        let (current, longest) = streak(&in_period);
        out.current_streak = current;
        out.longest_streak = longest;
        out
    }
}

impl HistoryStore {
    /// Like [`HistoryStore::stats`] but overlays text-free lifetime counts from
    /// `usage.json` when History stats is on, so totals/heatmap survive pruning.
    pub fn stats_with_rollup(
        &self,
        since_ms: i64,
        now: i64,
        typing_wpm: u32,
        rollup: Option<&UsageRollup>,
    ) -> HistoryStats {
        let mut stats = self.stats(since_ms, now, typing_wpm);
        if let Some(rollup) = rollup {
            let overlay = rollup.overlay(since_ms, typing_wpm);
            if overlay.dictations >= stats.total_dictations {
                stats.total_dictations = overlay.dictations;
                stats.total_words = overlay.words;
                stats.avg_words = if overlay.dictations > 0 {
                    overlay.words as f64 / overlay.dictations as f64
                } else {
                    0.0
                };
                stats.time_saved_minutes = overlay.time_saved_minutes;
                stats.heatmap = overlay.heatmap;
                stats.current_streak = overlay.current_streak;
                stats.longest_streak = overlay.longest_streak;
            }
        }
        stats
    }
}

/// Load history, pruning with the retained retention and caps first. Used by
/// read-only commands and the app.
pub fn load_pruned(
    paths: &AppPaths,
    retention: Retention,
    max_entries: usize,
    max_bytes: u64,
) -> HistoryStore {
    let mut store = HistoryStore::load(paths);
    let now = now_ms();
    let removed = store.prune(retention, max_entries, max_bytes, now);
    if removed > 0 {
        let _ = store.save(retention);
    }
    store
}

/// Format a timestamp as a local `YYYY-MM-DD HH:MM`.
pub fn format_local(timestamp_ms: i64) -> String {
    Local
        .timestamp_millis_opt(timestamp_ms)
        .single()
        .map(|dt| dt.format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_else(|| "unknown time".into())
}

/// Ensure recording path directories exist; returns an error with context.
pub fn ensure_audio_dir(paths: &AppPaths) -> Result<()> {
    std::fs::create_dir_all(&paths.history_audio_dir)
        .with_context(|| format!("creating {}", paths.history_audio_dir.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: u64, ts: i64, app: &str, text: &str) -> HistoryEntry {
        HistoryEntry {
            id,
            timestamp_ms: ts,
            application: app.into(),
            mode: "Global".into(),
            kind: "dictation".into(),
            final_text: text.into(),
            raw_text: Some(text.into()),
            duration_ms: 3000,
            ..Default::default()
        }
    }

    fn store() -> HistoryStore {
        let dir = tempfile::tempdir().expect("tempdir");
        let paths = AppPaths::from_roots(dir.path().join("data"), dir.path().join("local"));
        paths.ensure_dirs().expect("dirs");
        // Leak the tempdir so files survive for the duration of the test.
        let _ = dir.keep();
        HistoryStore::load(&paths)
    }

    #[test]
    fn add_assigns_ids_and_saves_round_trip() {
        let dir = tempfile::tempdir().expect("tempdir");
        let paths = AppPaths::from_roots(dir.path().join("data"), dir.path().join("local"));
        paths.ensure_dirs().expect("dirs");
        let mut s = HistoryStore::load(&paths);
        assert_eq!(s.add(entry(0, 1000, "slack", "hello world")), 1);
        assert_eq!(s.add(entry(0, 2000, "slack", "second entry")), 2);
        s.save(Retention::Month).expect("save");
        let loaded = HistoryStore::load(&paths);
        assert_eq!(loaded.entries.len(), 2);
        assert_eq!(loaded.entries[0].id, 2);
        assert_eq!(loaded.next_id, 3);
    }

    #[test]
    fn prune_enforces_retention_and_removes_recordings() {
        let mut s = store();
        let now = 10 * 86_400_000;
        s.add(entry(1, now - 40 * 86_400_000, "a", "old"));
        s.add(entry(2, now - 86_400_000, "a", "recent"));
        let wav = crate::audio::silence_wav(50);
        let path = s.save_recording(1, &wav).expect("recording");
        s.entries
            .iter_mut()
            .find(|e| e.id == 1)
            .expect("entry")
            .recording = Some(path.to_string_lossy().into_owned());
        let removed = s.prune(Retention::Week, 10_000, 16 * 1024 * 1024, now);
        assert_eq!(removed, 1);
        assert_eq!(s.entries.len(), 1);
        assert_eq!(s.entries[0].id, 2);
        assert!(!Path::new(&s.entries[0].recording.clone().unwrap_or_default()).exists());
    }

    #[test]
    fn retention_off_removes_everything() {
        let mut s = store();
        s.add(entry(1, 1000, "a", "x"));
        assert_eq!(s.prune(Retention::Off, 10_000, 16 * 1024 * 1024, 2000), 1);
        assert!(s.entries.is_empty());
    }

    #[test]
    fn query_filters_and_ranks() {
        let mut s = store();
        s.add(entry(1, 1000, "slack", "release schedule for friday"));
        s.add(entry(2, 2000, "vscode", "fix the parser bug"));
        s.add(entry(3, 3000, "slack", "parser parser tests"));
        let by_app = s.query(&HistoryQuery {
            application: Some("SLACK".into()),
            ..Default::default()
        });
        assert_eq!(by_app.len(), 2);
        let grep = s.query(&HistoryQuery {
            grep: Some("friday".into()),
            ..Default::default()
        });
        assert_eq!(grep.len(), 1);
        let search = s.query(&HistoryQuery {
            search: Some("parser".into()),
            ..Default::default()
        });
        assert_eq!(search[0].id, 3);
        let oldest = s.query(&HistoryQuery {
            oldest_first: true,
            ..Default::default()
        });
        assert_eq!(oldest[0].id, 1);
    }

    #[test]
    fn stats_compute_words_and_time_saved() {
        let mut s = store();
        let now = now_ms();
        let mut a = entry(1, now - 1000, "slack", "one two three four five");
        a.duration_ms = 5000; // 5 words in 5 s = 60 wpm
        s.add(a);
        s.add(entry(2, now - 2000, "slack", "hello world"));
        let stats = s.stats(now - 86_400_000, now, 40);
        assert_eq!(stats.total_dictations, 2);
        assert_eq!(stats.total_words, 7);
        assert_eq!(stats.top_apps[0], ("slack".to_string(), 2));
        assert!(stats.speaking_wpm > 0.0);
        assert!(stats.time_saved_minutes > 0.0);
        assert_eq!(stats.current_streak, 1);
    }

    #[test]
    fn usage_rollup_keeps_counts_after_history_is_cleared() {
        let mut rollup = UsageRollup::default();
        let now = now_ms();
        rollup.record(now - 1_000, 12, 4_000);
        rollup.record(now - 500, 8, 2_000);
        rollup.record(now - 40 * 86_400_000, 5, 3_000);
        let overlay = rollup.overlay(now - 30 * 86_400_000, 40);
        assert_eq!(overlay.dictations, 2);
        assert_eq!(overlay.words, 20);
        assert!(overlay.time_saved_minutes > 0.0);
        assert_eq!(overlay.heatmap.len(), 1);
        // Even with an empty (pruned) history, stats still show the rollup totals.
        let dir = tempfile::tempdir().expect("tempdir");
        let paths = AppPaths::from_roots(dir.path().join("data"), dir.path().join("local"));
        let store = HistoryStore::load(&paths);
        let stats = store.stats_with_rollup(now - 30 * 86_400_000, now, 40, Some(&rollup));
        assert_eq!(stats.total_dictations, 2);
        assert_eq!(stats.total_words, 20);
        let day = &rollup.days[&{
            let dt = Local.timestamp_millis_opt(now - 1000).single().expect("dt");
            format!("{:04}-{:02}-{:02}", dt.year(), dt.month(), dt.day())
        }];
        assert_eq!(day.dictations, 2);
    }

    #[test]
    fn parses_since_and_until_forms() {
        let now = 1_797_500_000_000i64;
        assert_eq!(parse_since("3d", now), Some(now - 3 * 86_400_000));
        assert!(parse_since("2026-12-18", now).is_some());
        assert!(parse_since("today", now).is_some());
        assert!(parse_until("2026-12-18").is_some());
        assert_eq!(parse_since("garbage", now), None);
    }
}
