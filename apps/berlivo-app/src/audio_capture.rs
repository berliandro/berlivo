//! Microphone capture through cpal (WASAPI on Windows).
//!
//! `MicCapture` keeps the input stream warm: while idle the callback feeds a
//! small rolling pre-roll buffer (320 ms); `begin_recording` promotes that
//! pre-roll into the active buffer and `end_recording` takes the recording.
//! This powers Hex-style pre-roll, release tails, keep-mic-open and muting a
//! meeting microphone while dictating.

use std::sync::{Arc, Mutex};

use anyhow::{bail, Context, Result};
use berlivo_core::audio;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

/// Raw interleaved audio from one recording.
#[derive(Clone, Debug)]
pub struct RecordedAudio {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
    pub channels: u16,
}

impl RecordedAudio {
    /// Duration of the raw capture in milliseconds.
    pub fn duration_ms(&self) -> u64 {
        let channels = u64::from(self.channels.max(1));
        if self.sample_rate == 0 {
            return 0;
        }
        (self.samples.len() as u64 / channels) * 1000 / u64::from(self.sample_rate)
    }

    /// Encode to 16 kHz mono PCM16 WAV, optionally shortening long pauses.
    /// Returns (wav bytes, effective duration ms, trimmed ms).
    pub fn to_wav_16k(&self, shorten_pauses: bool) -> Result<(Vec<u8>, u64, u64)> {
        let mut mono = audio::downmix(&self.samples, self.channels);
        let mut trimmed = 0u64;
        if shorten_pauses && self.sample_rate > 0 {
            let (short, cut) = audio::shorten_pauses(&mono, self.sample_rate, 0.004, 240);
            mono = short;
            trimmed = cut;
        }
        let resampled = audio::resample_linear(&mono, self.sample_rate, audio::DICTATION_RATE);
        let duration_ms = (resampled.len() as u64 * 1000) / u64::from(audio::DICTATION_RATE);
        let wav = audio::encode_wav(&resampled, audio::DICTATION_RATE)?;
        Ok((wav, duration_ms, trimmed))
    }
}

#[derive(Default)]
struct CaptureState {
    rolling: Vec<f32>,
    active: Vec<f32>,
    recording: bool,
    muted: bool,
}

impl CaptureState {
    fn push(&mut self, data: &[f32], rolling_cap: usize) {
        if self.muted {
            return;
        }
        if self.recording {
            self.active.extend_from_slice(data);
        } else {
            self.rolling.extend_from_slice(data);
            if self.rolling.len() > rolling_cap {
                let cut = self.rolling.len() - rolling_cap;
                self.rolling.drain(..cut);
            }
        }
    }
}

/// A warm, reusable microphone stream.
pub struct MicCapture {
    stream: cpal::Stream,
    state: Arc<Mutex<CaptureState>>,
    sample_rate: u32,
    channels: u16,
    preroll_samples: usize,
    rolling_cap: usize,
    pub device_name: String,
}

impl MicCapture {
    /// Open an input device by name (exact or substring, case-insensitive) or
    /// the system default. `avoid_bluetooth` prefers a non-Bluetooth input.
    pub fn open(desired: Option<&str>, avoid_bluetooth: bool) -> Result<Self> {
        let host = cpal::default_host();
        let default = host.default_input_device();
        let devices: Vec<cpal::Device> = host
            .input_devices()
            .map(|iter| iter.collect())
            .unwrap_or_default();
        if devices.is_empty() {
            bail!("no microphone input devices found");
        }
        let names: Vec<String> = devices
            .iter()
            .map(|d| d.name().unwrap_or_else(|_| "Microphone".into()))
            .collect();
        let mut chosen: Option<usize> = None;
        if let Some(desired) = desired.map(str::trim).filter(|d| !d.is_empty()) {
            let lower = desired.to_lowercase();
            chosen = names.iter().position(|n| n.to_lowercase() == lower);
            if chosen.is_none() {
                chosen = names.iter().position(|n| n.to_lowercase().contains(&lower));
            }
            if chosen.is_none() {
                bail!("microphone not found: {desired}");
            }
        }
        if chosen.is_none() {
            if let Some(default) = &default {
                let default_name = default.name().unwrap_or_default();
                chosen = names.iter().position(|n| n == &default_name);
            }
        }
        let chosen = chosen.unwrap_or(0);
        let looks_bluetooth = |name: &str| {
            let n = name.to_lowercase();
            [
                "bluetooth",
                "hands-free",
                "handsfree",
                "airpods",
                "wireless",
                "bt ",
            ]
            .iter()
            .any(|k| n.contains(k))
        };
        let mut chosen = chosen;
        if avoid_bluetooth && looks_bluetooth(&names[chosen]) {
            if let Some(alt) = names.iter().position(|n| !looks_bluetooth(n)) {
                chosen = alt;
            }
        }
        let device = &devices[chosen];
        let device_name = names[chosen].clone();
        let supported = device
            .default_input_config()
            .with_context(|| format!("reading input config for {device_name}"))?;
        let sample_rate = supported.sample_rate().0;
        let channels = supported.channels();
        let channels_usize = usize::from(channels.max(1));
        let preroll_samples = (sample_rate as usize * channels_usize) * 320 / 1000;
        let rolling_cap = preroll_samples.saturating_add(sample_rate as usize * channels_usize);
        let state = Arc::new(Mutex::new(CaptureState::default()));
        let err_fn = |error| {
            crate::hotkeys::log_line(&format!("audio stream error: {error}"));
        };
        let shared = Arc::clone(&state);
        let config: cpal::StreamConfig = supported.config();
        let push_f32 = move |data: &[f32]| {
            if let Ok(mut buffer) = shared.lock() {
                buffer.push(data, rolling_cap);
            }
        };
        let stream = match supported.sample_format() {
            cpal::SampleFormat::F32 => device
                .build_input_stream(&config, move |data: &[f32], _| push_f32(data), err_fn, None)
                .with_context(|| format!("opening {device_name} (f32)"))?,
            cpal::SampleFormat::I16 => {
                let shared = Arc::clone(&state);
                device
                    .build_input_stream(
                        &config,
                        move |data: &[i16], _| {
                            if let Ok(mut buffer) = shared.lock() {
                                let converted: Vec<f32> =
                                    data.iter().map(|&s| f32::from(s) / 32_768.0).collect();
                                buffer.push(&converted, rolling_cap);
                            }
                        },
                        err_fn,
                        None,
                    )
                    .with_context(|| format!("opening {device_name} (i16)"))?
            }
            cpal::SampleFormat::U16 => {
                let shared = Arc::clone(&state);
                device
                    .build_input_stream(
                        &config,
                        move |data: &[u16], _| {
                            if let Ok(mut buffer) = shared.lock() {
                                let converted: Vec<f32> = data
                                    .iter()
                                    .map(|&s| (f32::from(s) - 32_768.0) / 32_768.0)
                                    .collect();
                                buffer.push(&converted, rolling_cap);
                            }
                        },
                        err_fn,
                        None,
                    )
                    .with_context(|| format!("opening {device_name} (u16)"))?
            }
            other => bail!("unsupported microphone sample format {other:?} on {device_name}"),
        };
        stream.play().context("starting microphone stream")?;
        Ok(Self {
            stream,
            state,
            sample_rate,
            channels,
            preroll_samples,
            rolling_cap,
            device_name,
        })
    }

    /// Compat: open a microphone and immediately begin recording (one-shot).
    pub fn start(desired: Option<&str>, avoid_bluetooth: bool) -> Result<Self> {
        let capture = Self::open(desired, avoid_bluetooth)?;
        capture.begin_recording();
        Ok(capture)
    }

    /// Compat alias for [`MicCapture::snapshot_active`].
    pub fn snapshot(&self) -> RecordedAudio {
        self.snapshot_active()
    }

    /// Promote the rolling pre-roll into a new active recording.
    pub fn begin_recording(&self) {
        if let Ok(mut state) = self.state.lock() {
            state.active.clear();
            let start = state.rolling.len().saturating_sub(self.preroll_samples);
            let pre: Vec<f32> = state.rolling[start..].to_vec();
            state.active.extend_from_slice(&pre);
            state.rolling.clear();
            state.recording = true;
        }
    }

    /// Finish the active recording and return everything captured (pre-roll
    /// plus the held recording).
    pub fn end_recording(&self) -> RecordedAudio {
        let samples = if let Ok(mut state) = self.state.lock() {
            state.recording = false;
            std::mem::take(&mut state.active)
        } else {
            Vec::new()
        };
        RecordedAudio {
            samples,
            sample_rate: self.sample_rate,
            channels: self.channels,
        }
    }

    /// Copy the samples captured so far in the active recording (live text).
    pub fn snapshot_active(&self) -> RecordedAudio {
        let samples = self
            .state
            .lock()
            .map(|s| s.active.clone())
            .unwrap_or_default();
        RecordedAudio {
            samples,
            sample_rate: self.sample_rate,
            channels: self.channels,
        }
    }

    /// Mute/unmute the stream without closing it (meeting mic mute).
    pub fn set_muted(&self, muted: bool) {
        if let Ok(mut state) = self.state.lock() {
            state.muted = muted;
        }
    }

    /// Current RMS level of the last ~80 ms of the active/rolling buffer.
    pub fn level(&self) -> f32 {
        let Ok(state) = self.state.lock() else {
            return 0.0;
        };
        let source = if state.recording {
            &state.active
        } else {
            &state.rolling
        };
        let window = (self.sample_rate as usize / 12).max(1) * usize::from(self.channels.max(1));
        let start = source.len().saturating_sub(window);
        audio::rms_level(&source[start..])
    }

    /// Release the capture stream immediately.
    pub fn close(self) {
        let _ = self.stream.pause();
        drop(self.stream);
    }

    #[allow(dead_code)]
    fn rolling_cap(&self) -> usize {
        self.rolling_cap
    }
}

/// Input device names on the default host.
pub fn input_devices() -> Vec<String> {
    let host = cpal::default_host();
    host.input_devices()
        .map(|iter| iter.filter_map(|d| d.name().ok()).collect())
        .unwrap_or_default()
}

/// Default input device name.
pub fn default_input_device() -> Option<String> {
    cpal::default_host()
        .default_input_device()
        .and_then(|d| d.name().ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pre_roll_is_promoted_and_trimmed_to_capacity() {
        let mut state = CaptureState::default();
        let cap = 8;
        // idle: rolling keeps the last 8 samples
        for value in 0..12 {
            state.push(&[value as f32], cap);
        }
        assert_eq!(
            state.rolling,
            vec![4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0]
        );
        let pre = state.rolling[state.rolling.len() - 4..].to_vec();
        state.active = pre;
        state.rolling.clear();
        state.recording = true;
        state.push(&[100.0, 101.0], cap);
        assert_eq!(state.active, vec![8.0, 9.0, 10.0, 11.0, 100.0, 101.0]);
        state.muted = true;
        state.push(&[999.0], cap);
        assert_eq!(
            state.active.len(),
            6,
            "muted samples must not enter the recording"
        );
    }

    #[test]
    fn muted_idle_does_not_fill_rolling() {
        let mut state = CaptureState {
            muted: true,
            ..Default::default()
        };
        state.push(&[0.5; 10], 8);
        assert!(state.rolling.is_empty());
    }
}
