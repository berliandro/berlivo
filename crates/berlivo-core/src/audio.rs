//! Audio helpers: WAV encoding/decoding, resampling, pause shortening and
//! file import (WAV natively; other formats through `ffmpeg` when installed).

use std::io::Cursor;
use std::path::Path;
use std::process::Command;

use anyhow::{bail, Context, Result};
use hound::{SampleFormat, WavReader, WavSpec, WavWriter};

/// Dictation sample rate sent to providers (16 kHz mono PCM16).
pub const DICTATION_RATE: u32 = 16_000;

/// Decoded PCM audio.
#[derive(Clone, Debug)]
pub struct DecodedAudio {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
}

impl DecodedAudio {
    pub fn duration_ms(&self) -> u64 {
        if self.sample_rate == 0 {
            return 0;
        }
        (self.samples.len() as u64 * 1000) / u64::from(self.sample_rate)
    }
}

/// Encode mono f32 samples as 16-bit PCM WAV at `sample_rate`.
pub fn encode_wav(samples: &[f32], sample_rate: u32) -> Result<Vec<u8>> {
    let spec = WavSpec {
        channels: 1,
        sample_rate,
        bits_per_sample: 16,
        sample_format: SampleFormat::Int,
    };
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut writer = WavWriter::new(&mut cursor, spec).context("creating WAV writer")?;
        for &sample in samples {
            let clamped = sample.clamp(-1.0, 1.0);
            writer.write_sample((clamped * i16::MAX as f32) as i16)?;
        }
        writer.finalize().context("finalizing WAV")?;
    }
    Ok(cursor.into_inner())
}

/// Encode interleaved multi-channel samples to mono 16 kHz WAV.
pub fn encode_mono_16k(interleaved: &[f32], channels: u16, sample_rate: u32) -> Result<Vec<u8>> {
    let mono = downmix(interleaved, channels);
    let resampled = resample_linear(&mono, sample_rate, DICTATION_RATE);
    encode_wav(&resampled, DICTATION_RATE)
}

/// Average interleaved channels into mono.
pub fn downmix(interleaved: &[f32], channels: u16) -> Vec<f32> {
    let channels = usize::from(channels.max(1));
    if channels == 1 {
        return interleaved.to_vec();
    }
    interleaved
        .chunks_exact(channels)
        .map(|frame| frame.iter().sum::<f32>() / channels as f32)
        .collect()
}

/// Linear-interpolation resampler. Dictation audio is speech at 16 kHz; this
/// keeps resampling dependency-free and is only used before cloud STT.
pub fn resample_linear(samples: &[f32], from_rate: u32, to_rate: u32) -> Vec<f32> {
    if from_rate == to_rate || samples.is_empty() || to_rate == 0 {
        return samples.to_vec();
    }
    let ratio = f64::from(from_rate) / f64::from(to_rate);
    let out_len = ((samples.len() as f64) / ratio).ceil() as usize;
    let mut out = Vec::with_capacity(out_len);
    for index in 0..out_len {
        let position = index as f64 * ratio;
        let left = position.floor() as usize;
        let frac = (position - left as f64) as f32;
        let a = samples.get(left).copied().unwrap_or(0.0);
        let b = samples.get(left + 1).copied().unwrap_or(a);
        out.push(a + (b - a) * frac);
    }
    out
}

/// One slice of a recording, encoded as a standalone WAV for a provider call.
#[derive(Clone, Debug, PartialEq)]
pub struct AudioChunk {
    pub wav: Vec<u8>,
    /// Offset of this slice in the original recording.
    pub start_ms: u64,
    pub duration_ms: u64,
}

/// Split a recording into slices no longer than `max_ms`, preferring quiet
/// pauses near each cut so words are not clipped. Each slice is resampled to
/// 16 kHz mono, matching the dictation format providers expect.
pub fn split_wav_at_pauses(wav: &[u8], max_ms: u64) -> Result<Vec<AudioChunk>> {
    let decoded = decode_wav(wav)?;
    let samples = resample_linear(&decoded.samples, decoded.sample_rate, DICTATION_RATE);
    let duration_ms = (samples.len() as u64 * 1000) / u64::from(DICTATION_RATE);
    if samples.is_empty() || max_ms == 0 || duration_ms <= max_ms {
        return Ok(vec![AudioChunk {
            wav: wav.to_vec(),
            start_ms: 0,
            duration_ms,
        }]);
    }
    let ranges = split_ranges_at_pauses(&samples, DICTATION_RATE, max_ms);
    if ranges.len() <= 1 {
        return Ok(vec![AudioChunk {
            wav: wav.to_vec(),
            start_ms: 0,
            duration_ms,
        }]);
    }
    let mut chunks = Vec::with_capacity(ranges.len());
    for (start, end) in ranges {
        if end <= start {
            continue;
        }
        let start_ms = start as u64 * 1000 / u64::from(DICTATION_RATE);
        let duration_ms = (end - start) as u64 * 1000 / u64::from(DICTATION_RATE);
        chunks.push(AudioChunk {
            wav: encode_wav(&samples[start..end], DICTATION_RATE)?,
            start_ms,
            duration_ms,
        });
    }
    Ok(chunks)
}

/// Windows shorter than ~160 ms are treated as possible pauses.
const PAUSE_WINDOW_FRAMES: usize = 8;
const PAUSE_RMS: f32 = 0.02;

/// Split sample ranges at the quietest 160 ms window in the last quarter of
/// each provider-sized block. Falls back to a hard cut at the size limit when
/// the recording has no usable pause (e.g. continuous music or noise).
fn split_ranges_at_pauses(samples: &[f32], rate: u32, max_ms: u64) -> Vec<(usize, usize)> {
    let max = (u64::from(rate) * max_ms / 1000) as usize;
    if max == 0 || samples.len() <= max {
        return vec![(0, samples.len())];
    }
    let frame = ((rate as usize) * 20 / 1000).max(1);
    let mut ranges = Vec::new();
    let mut start = 0;
    while start < samples.len() {
        if samples.len() - start <= max {
            ranges.push((start, samples.len()));
            break;
        }
        let limit = start + max;
        let search_from = start + max * 3 / 4;
        let first_frame = search_from / frame;
        let last_frame = (limit / frame).min(samples.len() / frame);
        let mut split = limit;
        if last_frame > first_frame + PAUSE_WINDOW_FRAMES {
            let mut energies = Vec::with_capacity(last_frame - first_frame);
            for index in first_frame..last_frame {
                let from = index * frame;
                let to = (from + frame).min(samples.len());
                let rms = rms_level(&samples[from..to]);
                energies.push(f64::from(rms) * f64::from(rms));
            }
            let mut sum: f64 = energies[..PAUSE_WINDOW_FRAMES].iter().sum();
            let mut best_sum = sum;
            let mut best = 0usize;
            for index in PAUSE_WINDOW_FRAMES..energies.len() {
                sum += energies[index] - energies[index - PAUSE_WINDOW_FRAMES];
                if sum < best_sum {
                    best_sum = sum;
                    best = index - PAUSE_WINDOW_FRAMES + 1;
                }
            }
            let quietest_rms = (best_sum / PAUSE_WINDOW_FRAMES as f64).sqrt() as f32;
            if quietest_rms <= PAUSE_RMS {
                // Use the middle of the whole quiet run, not the middle of the
                // first 160 ms window that happens to dip below the threshold.
                // A long pause then yields a cut well away from both word ends.
                let threshold_sq = f64::from(PAUSE_RMS) * f64::from(PAUSE_RMS);
                let best_start = first_frame + best;
                let best_end = best_start + PAUSE_WINDOW_FRAMES;
                let mut quiet_start = best_start;
                while quiet_start > first_frame
                    && energies[quiet_start - first_frame - 1] <= threshold_sq
                {
                    quiet_start -= 1;
                }
                let mut quiet_end = best_end;
                while quiet_end < last_frame && energies[quiet_end - first_frame] <= threshold_sq {
                    quiet_end += 1;
                }
                let center = (quiet_start + quiet_end) / 2;
                split = (center * frame).clamp(search_from, limit);
            }
        }
        if split <= start {
            split = limit;
        }
        ranges.push((start, split));
        start = split;
    }
    ranges
}

/// A 16 kHz mono silent WAV of `ms` milliseconds (used in tests).
pub fn silence_wav(ms: u64) -> Vec<u8> {
    let count = (DICTATION_RATE as u64 * ms / 1000) as usize;
    encode_wav(&vec![0.0; count.max(1)], DICTATION_RATE).unwrap_or_default()
}

/// A 16 kHz mono tone WAV. Groq only includes its audio-seconds rate-limit
/// headers when a clip is longer than about a second, so the quota probe uses
/// a 1.2 s quiet tone rather than a tiny silent clip.
pub fn tone_wav(ms: u64, frequency_hz: f32) -> Vec<u8> {
    let count = ((DICTATION_RATE as u64 * ms / 1000) as usize).max(1);
    let samples: Vec<f32> = (0..count)
        .map(|i| {
            let t = i as f32 / DICTATION_RATE as f32;
            (std::f32::consts::TAU * frequency_hz * t).sin() * 0.05
        })
        .collect();
    encode_wav(&samples, DICTATION_RATE).unwrap_or_default()
}

/// Decode a PCM/float WAV file.
pub fn decode_wav(bytes: &[u8]) -> Result<DecodedAudio> {
    let mut reader = WavReader::new(Cursor::new(bytes)).context("reading WAV header")?;
    let spec = reader.spec();
    let raw: Vec<f32> = match spec.sample_format {
        SampleFormat::Float => reader
            .samples::<f32>()
            .collect::<Result<Vec<_>, _>>()
            .context("reading float WAV samples")?,
        SampleFormat::Int => {
            let scale = match spec.bits_per_sample {
                8 => 128.0,
                16 => 32_768.0,
                24 => 8_388_608.0,
                32 => 2_147_483_648.0,
                bits => bail!("unsupported WAV bit depth: {bits}"),
            };
            reader
                .samples::<i32>()
                .map(|s| s.map(|v| v as f32 / scale))
                .collect::<Result<Vec<_>, _>>()
                .context("reading integer WAV samples")?
        }
    };
    let samples = downmix(&raw, spec.channels);
    Ok(DecodedAudio {
        samples,
        sample_rate: spec.sample_rate,
    })
}

/// Decode WAV bytes and convert to 16 kHz mono f32.
pub fn decode_wav_16k_mono(bytes: &[u8]) -> Result<Vec<f32>> {
    let decoded = decode_wav(bytes)?;
    let _ = decoded.samples.len();
    Ok(resample_linear(
        &decoded.samples,
        decoded.sample_rate,
        DICTATION_RATE,
    ))
}

/// Duration of a WAV byte buffer in milliseconds.
pub fn wav_duration_ms(bytes: &[u8]) -> u64 {
    decode_wav(bytes).map(|a| a.duration_ms()).unwrap_or(0)
}

/// Root-mean-square level of a sample window in 0.0..=1.0.
pub fn rms_level(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum: f64 = samples.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
    ((sum / samples.len() as f64).sqrt() as f32).clamp(0.0, 1.0)
}

/// Shorten long silent stretches in speech so files upload and transcribe
/// faster (Hex Labs: Skip pauses). Speech samples are untouched; any silent
/// run longer than `keep_ms` is shortened to `keep_ms`. Returns the new
/// samples and the amount trimmed in milliseconds.
pub fn shorten_pauses(
    samples: &[f32],
    sample_rate: u32,
    silence_threshold: f32,
    keep_ms: u64,
) -> (Vec<f32>, u64) {
    if sample_rate == 0 || samples.is_empty() || keep_ms == 0 {
        return (samples.to_vec(), 0);
    }
    let frame = ((sample_rate as usize) * 20 / 1000).max(1); // 20 ms frames
    let keep_frames = (keep_ms as usize / 20).max(1);
    let mut out = Vec::with_capacity(samples.len());
    let mut silent_run = 0usize;
    let mut trimmed_samples = 0u64;
    let mut any_speech = false;
    for chunk in samples.chunks(frame) {
        let silent = rms_level(chunk) < silence_threshold;
        if silent && any_speech {
            silent_run += 1;
            if silent_run <= keep_frames {
                out.extend_from_slice(chunk);
            } else {
                trimmed_samples += chunk.len() as u64;
            }
        } else {
            if !silent {
                any_speech = true;
            }
            silent_run = 0;
            out.extend_from_slice(chunk);
        }
    }
    let trimmed_ms = trimmed_samples * 1000 / u64::from(sample_rate);
    (out, trimmed_ms)
}

/// Load any supported audio/video file as a 16 kHz mono WAV byte buffer.
///
/// WAV is decoded natively. MP3, M4A, MP4, MOV, FLAC, OGG, WebM, Opus and
/// similar formats are converted with `ffmpeg` when it is available on PATH.
pub fn file_to_wav_16k(path: &Path) -> Result<Vec<u8>> {
    let is_wav = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("wav"));
    if is_wav {
        let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
        if let Ok(decoded) = decode_wav(&bytes) {
            let samples = resample_linear(&decoded.samples, decoded.sample_rate, DICTATION_RATE);
            return encode_wav(&samples, DICTATION_RATE);
        }
    }
    ffmpeg_to_wav(path)
}

#[cfg(windows)]
fn hidden_command(program: &str) -> Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut cmd = Command::new(program);
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

#[cfg(not(windows))]
fn hidden_command(program: &str) -> Command {
    Command::new(program)
}

fn ffmpeg_to_wav(path: &Path) -> Result<Vec<u8>> {
    let output = hidden_command("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-i"])
        .arg(path)
        .args(["-ar", "16000", "-ac", "1", "-f", "wav", "-"])
        .output();
    let output = match output {
        Ok(output) => output,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            bail!(
                "ffmpeg is required to import non-WAV files; install ffmpeg or convert {} to WAV",
                path.display()
            );
        }
        Err(error) => return Err(error).context("running ffmpeg"),
    };
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!(
            "ffmpeg could not convert {}: {}",
            path.display(),
            stderr.trim()
        );
    }
    if output.stdout.len() < 44 {
        bail!("ffmpeg produced no audio for {}", path.display());
    }
    Ok(output.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_round_trip_keeps_audio() {
        let samples: Vec<f32> = (0..1600).map(|i| (i as f32 * 0.05).sin() * 0.5).collect();
        let wav = encode_wav(&samples, DICTATION_RATE).expect("encode");
        assert_eq!(wav_duration_ms(&wav), 100);
        let decoded = decode_wav(&wav).expect("decode");
        assert_eq!(decoded.sample_rate, DICTATION_RATE);
        assert_eq!(decoded.samples.len(), samples.len());
        assert!(rms_level(&decoded.samples) > 0.1);
    }

    #[test]
    fn silence_wav_has_expected_duration() {
        let wav = silence_wav(200);
        assert_eq!(wav_duration_ms(&wav), 200);
        assert_eq!(rms_level(&decode_wav(&wav).expect("decode").samples), 0.0);
    }

    #[test]
    fn shortens_only_long_pauses() {
        // 1 s tone, 2 s silence, 1 s tone at 1 kHz.
        let rate = 1000;
        let tone = |n: usize| -> Vec<f32> {
            (0..n)
                .map(|i| ((i as f32) * 0.2).sin() * 0.7)
                .collect::<Vec<_>>()
        };
        let mut samples = tone(1000);
        samples.extend(vec![0.0; 2000]);
        samples.extend(tone(1000));
        let (short, trimmed) = shorten_pauses(&samples, rate, 0.02, 300);
        assert!(trimmed > 1500 && trimmed < 1800, "trimmed={trimmed}");
        assert!(short.len() < samples.len());
        // First and last speech are preserved.
        assert!(rms_level(&short[..400]) > 0.1);
        assert!(rms_level(&short[short.len() - 400..]) > 0.1);
    }

    #[test]
    fn resampling_preserves_duration() {
        let samples = vec![0.25; 48_000];
        let out = resample_linear(&samples, 48_000, 16_000);
        assert_eq!(out.len(), 16_000);
        assert!((out[100] - 0.25).abs() < 1e-5);
    }

    #[test]
    fn split_prefers_quiet_pauses_and_covers_audio() {
        let rate = 1000;
        let mut samples = vec![0.0f32; 20_000];
        let tone =
            |n: usize| -> Vec<f32> { (0..n).map(|i| ((i as f32) * 0.2).sin() * 0.7).collect() };
        for (start, end) in [(0, 6500), (7500, 14_000), (15_000, 20_000)] {
            samples[start..end].copy_from_slice(&tone(end - start));
        }
        let ranges = split_ranges_at_pauses(&samples, rate, 8000);
        assert!(ranges.len() >= 3, "ranges={ranges:?}");
        assert_eq!(ranges.first().map(|r| r.0), Some(0));
        assert_eq!(ranges.last().map(|r| r.1), Some(samples.len()));
        for pair in ranges.windows(2) {
            assert_eq!(pair[0].1, pair[1].0, "chunks must be contiguous");
        }
        for &(start, end) in &ranges {
            assert!(end > start);
            assert!(end - start <= 8000);
        }
        // Each cut lands inside the synthetic silence, not on a word.
        for &(_, end) in ranges.iter().take(ranges.len() - 1) {
            let from = end.saturating_sub(100);
            let to = (end + 100).min(samples.len());
            assert!(
                rms_level(&samples[from..to]) < 0.05,
                "cut at {end} landed on speech"
            );
        }
    }

    #[test]
    fn split_hard_cuts_continuous_audio_at_limit() {
        let rate = 1000;
        let samples = vec![0.5f32; 16_000];
        let ranges = split_ranges_at_pauses(&samples, rate, 7000);
        assert_eq!(ranges, vec![(0, 7000), (7000, 14_000), (14_000, 16_000)]);
    }

    #[test]
    fn split_wav_keeps_short_recordings_intact() {
        let samples: Vec<f32> = (0..48_000)
            .map(|i| ((i as f32) * 0.05).sin() * 0.4)
            .collect();
        let wav = encode_wav(&samples, DICTATION_RATE).expect("encode");
        let chunks = split_wav_at_pauses(&wav, 60_000).expect("split");
        assert_eq!(chunks.len(), 1);
        assert_eq!(chunks[0].wav, wav);
        assert_eq!(chunks[0].start_ms, 0);
        assert_eq!(chunks[0].duration_ms, 3000);
    }
}
