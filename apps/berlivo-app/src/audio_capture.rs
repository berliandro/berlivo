//! Microphone capture through cpal (WASAPI on Windows) into a shared sample
//! buffer. Dictation and meeting recording both use `MicRecorder`.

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

/// Active microphone stream.
pub struct MicRecorder {
    stream: cpal::Stream,
    samples: Arc<Mutex<Vec<f32>>>,
    sample_rate: u32,
    channels: u16,
    pub device_name: String,
}

impl MicRecorder {
    /// Open an input device by name (case-insensitive exact or substring) or
    /// the system default. `avoid_bluetooth` prefers a non-Bluetooth input
    /// when the chosen/default device looks like a Bluetooth headset.
    pub fn start(desired: Option<&str>, avoid_bluetooth: bool) -> Result<Self> {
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
        let samples: Arc<Mutex<Vec<f32>>> =
            Arc::new(Mutex::new(Vec::with_capacity(sample_rate as usize * 30)));
        let err_fn = |error| {
            crate::hotkeys::log_line(&format!("audio stream error: {error}"));
        };
        let shared = Arc::clone(&samples);
        let config: cpal::StreamConfig = supported.config();
        let stream = match supported.sample_format() {
            cpal::SampleFormat::F32 => device
                .build_input_stream(
                    &config,
                    move |data: &[f32], _| {
                        if let Ok(mut buffer) = shared.lock() {
                            buffer.extend_from_slice(data);
                        }
                    },
                    err_fn,
                    None,
                )
                .with_context(|| format!("opening {device_name} (f32)"))?,
            cpal::SampleFormat::I16 => device
                .build_input_stream(
                    &config,
                    move |data: &[i16], _| {
                        if let Ok(mut buffer) = shared.lock() {
                            buffer.extend(data.iter().map(|&s| f32::from(s) / 32_768.0));
                        }
                    },
                    err_fn,
                    None,
                )
                .with_context(|| format!("opening {device_name} (i16)"))?,
            cpal::SampleFormat::U16 => device
                .build_input_stream(
                    &config,
                    move |data: &[u16], _| {
                        if let Ok(mut buffer) = shared.lock() {
                            buffer
                                .extend(data.iter().map(|&s| (f32::from(s) - 32_768.0) / 32_768.0));
                        }
                    },
                    err_fn,
                    None,
                )
                .with_context(|| format!("opening {device_name} (u16)"))?,
            other => bail!("unsupported microphone sample format {other:?} on {device_name}"),
        };
        stream.play().context("starting microphone stream")?;
        Ok(Self {
            stream,
            samples,
            sample_rate,
            channels,
            device_name,
        })
    }

    /// Current RMS level of the last ~80 ms for the HUD / meter.
    pub fn level(&self) -> f32 {
        let Ok(buffer) = self.samples.lock() else {
            return 0.0;
        };
        let window = (self.sample_rate as usize / 12).max(1) * usize::from(self.channels.max(1));
        let start = buffer.len().saturating_sub(window);
        audio::rms_level(&buffer[start..])
    }

    /// Copy a snapshot of samples captured so far (for live text).
    pub fn snapshot(&self) -> RecordedAudio {
        let samples = self.samples.lock().map(|s| s.clone()).unwrap_or_default();
        RecordedAudio {
            samples,
            sample_rate: self.sample_rate,
            channels: self.channels,
        }
    }

    /// Stop the stream and return everything captured.
    pub fn stop(self) -> RecordedAudio {
        let Self {
            stream,
            samples,
            sample_rate,
            channels,
            device_name: _,
        } = self;
        let _ = stream.pause();
        let captured = samples.lock().map(|s| s.clone()).unwrap_or_default();
        drop(stream);
        RecordedAudio {
            samples: captured,
            sample_rate,
            channels,
        }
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
