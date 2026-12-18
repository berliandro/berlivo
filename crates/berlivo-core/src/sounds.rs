//! Synthesized mechanical / tape-machine feedback sounds.
//!
//! Every sound theme in Labs › Sounds is generated locally as a tiny PCM WAV:
//! no sample files, no downloads. The app plays a cached temp file through
//! Windows PlaySound, so the sound_effect_volume setting actually scales output.

use serde::{Deserialize, Serialize};

use crate::audio;

/// When a feedback tone plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToneKind {
    Start,
    Stop,
    Cancel,
    Error,
    Done,
}

/// Available sound themes (Hex's list plus fallbacks).
pub const THEMES: &[&str] = &[
    "classic",
    "signature",
    "click",
    "soft",
    "rise_and_fall",
    "wood",
    "analog",
    "thock",
];

fn haptic_click(
    samples: &mut Vec<f32>,
    rate: u32,
    at_ms: u32,
    freq: f32,
    gain: f32,
    decay_ms: f32,
) {
    let rate_f = rate as f32;
    let start = (rate as u64 * at_ms as u64 / 1000) as usize;
    let len = (rate_f * decay_ms / 1000.0) as usize;
    if samples.len() < start + len {
        samples.resize(start + len, 0.0);
    }
    let mut seed = (freq as u32).wrapping_mul(2_654_435_761) ^ at_ms;
    for i in 0..len {
        let t = i as f32 / rate_f;
        let env = (-t * 1000.0 / decay_ms * 4.5).exp();
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let noise = ((seed >> 8) as f32 / 16_777_216.0) - 0.5;
        let attack = (i as f32 / (rate_f * 0.004).max(1.0)).min(1.0);
        let body = (std::f32::consts::TAU * freq * t).sin();
        let click = noise * 0.55 * (-t * 380.0).exp();
        samples[start + i] += gain * attack * env * (body * 0.7 + click);
    }
}

fn tone(
    samples: &mut Vec<f32>,
    rate: u32,
    at_ms: u32,
    dur_ms: u32,
    f0: f32,
    f1: f32,
    gain: f32,
    pluck: bool,
) {
    let rate_f = rate as f32;
    let start = (rate as u64 * at_ms as u64 / 1000) as usize;
    let len = (rate_f * dur_ms as f32 / 1000.0) as usize;
    if samples.len() < start + len {
        samples.resize(start + len, 0.0);
    }
    let mut phase = 0.0f32;
    for i in 0..len {
        let p = i as f32 / len as f32;
        let t = i as f32 / rate_f;
        let freq = f0 + (f1 - f0) * p;
        phase += std::f32::consts::TAU * freq / rate_f;
        let env = if pluck {
            (-t * 7.0).exp() * (t * 60.0).min(1.0)
        } else {
            let attack = (t / 0.01).min(1.0);
            let release = ((1.0 - p) * 6.0).min(1.0);
            attack * release
        };
        // A warm fundamental plus two decaying partials.
        let value = phase.sin() * 0.72
            + (phase * 2.0).sin() * 0.2 * (-t * 9.0).exp()
            + (phase * 3.01).sin() * 0.08 * (-t * 14.0).exp();
        samples[start + i] += gain * env * value;
    }
}

/// Synthesize one feedback sound as 24 kHz mono 16-bit WAV bytes, scaled by
/// `volume` (0.0–1.0). Returns empty bytes when volume is effectively zero.
pub fn pattern(theme: &str, kind: ToneKind, volume: f32) -> Vec<u8> {
    let volume = volume.clamp(0.0, 1.0);
    if volume <= 0.01 {
        return Vec::new();
    }
    let rate = 24_000u32;
    let mut samples: Vec<f32> = Vec::new();
    let rise_fall = theme == "rise_and_fall";
    match theme {
        "click" => {
            let (at, freq) = match kind {
                ToneKind::Start => (0, 1500.0),
                ToneKind::Stop => (0, 1100.0),
                ToneKind::Cancel => (0, 900.0),
                ToneKind::Error => (0, 420.0),
                ToneKind::Done => (0, 1700.0),
            };
            haptic_click(&mut samples, rate, at, freq, 0.55, 22.0);
            if kind == ToneKind::Error {
                haptic_click(&mut samples, rate, 90, 380.0, 0.45, 26.0);
            }
        }
        "thock" => {
            haptic_click(&mut samples, rate, 0, 92.0, 0.75, 55.0);
            if kind == ToneKind::Error {
                haptic_click(&mut samples, rate, 70, 80.0, 0.55, 70.0);
            }
        }
        "wood" => {
            haptic_click(&mut samples, rate, 0, 180.0, 0.65, 38.0);
            haptic_click(&mut samples, rate, 6, 640.0, 0.2, 14.0);
            if kind == ToneKind::Error {
                haptic_click(&mut samples, rate, 110, 150.0, 0.55, 55.0);
            }
        }
        "signature" => match kind {
            ToneKind::Start => {
                tone(&mut samples, rate, 0, 380, 392.0, 392.0, 0.32, true);
                tone(&mut samples, rate, 70, 420, 523.25, 523.25, 0.26, true);
            }
            ToneKind::Stop => {
                tone(&mut samples, rate, 0, 520, 523.25, 523.25, 0.26, true);
                tone(&mut samples, rate, 90, 480, 392.0, 392.0, 0.24, true);
            }
            ToneKind::Done => {
                tone(&mut samples, rate, 0, 420, 659.25, 659.25, 0.22, true);
                tone(&mut samples, rate, 80, 500, 783.99, 783.99, 0.18, true);
            }
            ToneKind::Cancel => {
                tone(&mut samples, rate, 0, 260, 392.0, 392.0, 0.22, true);
                tone(&mut samples, rate, 70, 260, 329.63, 329.63, 0.2, true);
            }
            ToneKind::Error => {
                for i in 0..3 {
                    tone(&mut samples, rate, i * 90, 150, 196.0, 185.0, 0.28, true);
                }
            }
        },
        "soft" => match kind {
            ToneKind::Start => tone(&mut samples, rate, 0, 170, 523.25, 659.25, 0.26, false),
            ToneKind::Stop => tone(&mut samples, rate, 0, 170, 659.25, 493.88, 0.24, false),
            ToneKind::Done => tone(&mut samples, rate, 0, 220, 587.33, 783.99, 0.2, false),
            ToneKind::Cancel => tone(&mut samples, rate, 0, 150, 440.0, 392.0, 0.22, false),
            ToneKind::Error => {
                tone(&mut samples, rate, 0, 180, 260.0, 220.0, 0.28, false);
                tone(&mut samples, rate, 130, 200, 240.0, 200.0, 0.24, false);
            }
        },
        "analog" => match kind {
            ToneKind::Start => {
                tone(&mut samples, rate, 0, 150, 220.0, 330.0, 0.28, false);
                haptic_click(&mut samples, rate, 0, 480.0, 0.25, 16.0);
            }
            ToneKind::Stop => {
                tone(&mut samples, rate, 0, 170, 330.0, 196.0, 0.26, false);
                haptic_click(&mut samples, rate, 0, 320.0, 0.25, 18.0);
            }
            ToneKind::Done => tone(&mut samples, rate, 0, 200, 392.0, 523.0, 0.22, false),
            ToneKind::Cancel => {
                haptic_click(&mut samples, rate, 0, 260.0, 0.4, 30.0);
                tone(&mut samples, rate, 10, 160, 294.0, 220.0, 0.24, false);
            }
            ToneKind::Error => {
                tone(&mut samples, rate, 0, 240, 140.0, 110.0, 0.36, false);
                haptic_click(&mut samples, rate, 0, 170.0, 0.35, 28.0);
            }
        },
        _ => {
            // classic + rise_and_fall + unknown themes
            match kind {
                ToneKind::Start => {
                    if rise_fall {
                        tone(&mut samples, rate, 0, 240, 480.0, 880.0, 0.3, false);
                    } else {
                        haptic_click(&mut samples, rate, 0, 1200.0, 0.32, 18.0);
                        tone(&mut samples, rate, 12, 110, 880.0, 880.0, 0.26, false);
                    }
                }
                ToneKind::Stop => {
                    if rise_fall {
                        tone(&mut samples, rate, 0, 260, 660.0, 330.0, 0.3, false);
                    } else {
                        haptic_click(&mut samples, rate, 0, 900.0, 0.3, 18.0);
                        tone(&mut samples, rate, 10, 110, 587.33, 587.33, 0.24, false);
                    }
                }
                ToneKind::Done => tone(&mut samples, rate, 0, 200, 659.25, 783.99, 0.22, false),
                ToneKind::Cancel => {
                    haptic_click(&mut samples, rate, 0, 520.0, 0.45, 26.0);
                    tone(&mut samples, rate, 8, 150, 520.0, 390.0, 0.24, false);
                }
                ToneKind::Error => {
                    haptic_click(&mut samples, rate, 0, 300.0, 0.4, 30.0);
                    tone(&mut samples, rate, 0, 210, 230.0, 180.0, 0.3, false);
                }
            }
        }
    }
    // Soft-clip and apply the volume setting.
    for sample in &mut samples {
        *sample = (*sample * volume).clamp(-1.0, 1.0);
    }
    audio::encode_wav(&samples, rate).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_theme_and_kind_produces_audio_scaled_by_volume() {
        for theme in THEMES {
            for kind in [
                ToneKind::Start,
                ToneKind::Stop,
                ToneKind::Cancel,
                ToneKind::Error,
                ToneKind::Done,
            ] {
                let quiet = pattern(theme, kind, 0.2);
                let loud = pattern(theme, kind, 1.0);
                assert!(quiet.len() > 500, "{theme} {kind:?} too short");
                assert_eq!(
                    quiet.len(),
                    loud.len(),
                    "{theme} {kind:?} size should not depend on volume"
                );
                let q = audio::decode_wav(&quiet).expect("decode quiet");
                let l = audio::decode_wav(&loud).expect("decode loud");
                let peak_q = q.samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
                let peak_l = l.samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
                assert!(peak_q > 0.01, "{theme} {kind:?} silent");
                assert!(peak_l >= peak_q, "{theme} {kind:?} volume not applied");
            }
        }
        assert!(pattern("classic", ToneKind::Start, 0.0).is_empty());
    }

    #[test]
    fn themes_are_distinct() {
        let a = pattern("wood", ToneKind::Stop, 0.8);
        let b = pattern("signature", ToneKind::Stop, 0.8);
        assert_ne!(a, b);
    }
}
