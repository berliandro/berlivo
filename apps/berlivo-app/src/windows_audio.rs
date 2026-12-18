//! Windows audio beyond the microphone: WASAPI loopback capture for meeting
//! system audio, endpoint volume ducking/muting and asynchronous WAV playback.
//!
//! All COM objects are created and released on the thread that uses them.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use anyhow::{bail, Context, Result};

use crate::audio_capture::RecordedAudio;

/// Non-default behavior applied while recording, with what is needed to undo it.
#[derive(Clone, Copy, Debug, Default)]
pub struct AudioRestore {
    previous_volume: Option<f32>,
    muted_by_us: bool,
    media_paused: bool,
}

/// Apply Hex's "What other audio does while you dictate" behavior.
pub fn apply_audio_behavior(
    behavior: berlivo_core::settings::AudioBehavior,
    duck_volume: f32,
) -> Option<AudioRestore> {
    use berlivo_core::settings::AudioBehavior;
    match behavior {
        AudioBehavior::DoNothing => None,
        AudioBehavior::PauseMedia => {
            crate::platform::send_media_key();
            Some(AudioRestore {
                media_paused: true,
                ..Default::default()
            })
        }
        AudioBehavior::Mute | AudioBehavior::Duck => {
            let previous = set_endpoint_volume(if behavior == AudioBehavior::Mute {
                0.0
            } else {
                duck_volume.clamp(0.0, 1.0)
            });
            previous.map(|previous_volume| AudioRestore {
                previous_volume: Some(previous_volume),
                muted_by_us: behavior == AudioBehavior::Mute,
                ..Default::default()
            })
        }
    }
}

/// Restore whatever [`apply_audio_behavior`] changed.
pub fn restore_audio_behavior(restore: Option<AudioRestore>) {
    let Some(restore) = restore else {
        return;
    };
    if let Some(previous) = restore.previous_volume {
        let _ = set_endpoint_volume(previous);
    }
    if restore.media_paused {
        crate::platform::send_media_key();
    }
    let _ = restore.muted_by_us;
}

/// Set the default render endpoint's master volume on a fresh COM apartment.
/// Returns the previous scalar volume on success.
fn set_endpoint_volume(level: f32) -> Option<f32> {
    if let Ok(previous) = try_set_endpoint_volume(level) {
        Some(previous)
    } else {
        crate::hotkeys::log_line("audio ducking: endpoint volume unavailable");
        None
    }
}

#[cfg(windows)]
fn try_set_endpoint_volume(level: f32) -> Result<f32> {
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{eConsole, eRender, MMDeviceEnumerator};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
    };
    // SAFETY: standard COM apartment setup on this worker/UI thread; balanced
    // by CoUninitialize below.
    unsafe {
        let init = CoInitializeEx(None, COINIT_MULTITHREADED);
        let needs_uninit = init.is_ok();
        let result = (|| -> Result<f32> {
            let enumerator: windows::Win32::Media::Audio::IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let endpoint: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
            let previous = endpoint.GetMasterVolumeLevelScalar()?;
            endpoint.SetMasterVolumeLevelScalar(level.clamp(0.0, 1.0), std::ptr::null())?;
            Ok(previous)
        })();
        if needs_uninit {
            CoUninitialize();
        }
        result
    }
}

#[cfg(not(windows))]
fn try_set_endpoint_volume(_level: f32) -> Result<f32> {
    bail!("endpoint volume is Windows-only")
}

/// Active WASAPI loopback capture of an output device (default unless a
/// device id fragment is given).
pub struct LoopbackCapture {
    stop: Arc<AtomicBool>,
    samples: Arc<Mutex<Vec<f32>>>,
    thread: Option<std::thread::JoinHandle<()>>,
    sample_rate: u32,
    channels: u16,
    #[allow(dead_code)]
    pub device_id: String,
}

impl LoopbackCapture {
    /// Start capturing the default render device's loopback stream (what the
    /// computer is playing). Device selection supports a substring of a render
    /// endpoint id (from [`render_endpoints`]).
    pub fn start(device_filter: Option<&str>) -> Result<Self> {
        let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<(u32, u16, String)>>(1);
        let stop = Arc::new(AtomicBool::new(false));
        let samples: Arc<Mutex<Vec<f32>>> = Arc::new(Mutex::new(Vec::new()));
        let filter = device_filter.map(str::to_owned);
        let stop_thread = Arc::clone(&stop);
        let samples_thread = Arc::clone(&samples);
        let thread = std::thread::Builder::new()
            .name("berlivo-loopback".into())
            .spawn(move || {
                let result = run_loopback(filter.as_deref(), stop_thread, samples_thread, ready_tx);
                if let Err(error) = result {
                    crate::hotkeys::log_line(&format!("loopback capture stopped: {error}"));
                }
            })
            .context("spawning loopback thread")?;
        let (sample_rate, channels, device_id) = match ready_rx.recv_timeout(Duration::from_secs(5))
        {
            Ok(Ok(info)) => info,
            Ok(Err(error)) => bail!("system audio loopback: {error}"),
            Err(_) => bail!("system audio loopback did not start in time"),
        };
        Ok(Self {
            stop,
            samples,
            thread: Some(thread),
            sample_rate,
            channels,
            device_id,
        })
    }

    pub fn level(&self) -> f32 {
        let Ok(buffer) = self.samples.lock() else {
            return 0.0;
        };
        let window = (self.sample_rate as usize / 10).max(1) * usize::from(self.channels.max(1));
        let start = buffer.len().saturating_sub(window);
        berlivo_core::audio::rms_level(&buffer[start..])
    }

    pub fn snapshot(&self) -> RecordedAudio {
        let samples = self.samples.lock().map(|s| s.clone()).unwrap_or_default();
        RecordedAudio {
            samples,
            sample_rate: self.sample_rate,
            channels: self.channels,
        }
    }

    /// Stop capturing and return everything heard from the output device.
    pub fn stop(mut self) -> RecordedAudio {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        self.snapshot()
    }
}

impl Drop for LoopbackCapture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

#[cfg(windows)]
fn run_loopback(
    device_filter: Option<&str>,
    stop: Arc<AtomicBool>,
    samples: Arc<Mutex<Vec<f32>>>,
    ready: mpsc::SyncSender<Result<(u32, u16, String)>>,
) -> Result<()> {
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDevice, IMMDeviceCollection,
        IMMDeviceEnumerator, MMDeviceEnumerator, AUDCLNT_SHAREMODE_SHARED,
        AUDCLNT_STREAMFLAGS_LOOPBACK, DEVICE_STATE_ACTIVE, WAVEFORMATEX,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_MULTITHREADED,
    };

    // SAFETY: the whole WASAPI lifecycle stays inside this closure on the
    // loopback thread; every COM object is released before CoUninitialize.
    let result = unsafe {
        let init = CoInitializeEx(None, COINIT_MULTITHREADED);
        let needs_uninit = init.is_ok();
        let setup = (|| -> Result<(IAudioClient, IAudioCaptureClient, u32, u16, String, u16, u16)> {
            let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device: IMMDevice = if let Some(filter) = device_filter.map(str::trim).filter(|f| !f.is_empty()) {
                let collection: IMMDeviceCollection = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
                let count = collection.GetCount()?;
                let mut found = None;
                for index in 0..count {
                    let candidate = collection.Item(index)?;
                    let id = device_id_string(&candidate)?;
                    if id.to_lowercase().contains(&filter.to_lowercase()) {
                        found = Some(candidate);
                        break;
                    }
                }
                match found {
                    Some(device) => device,
                    None => enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?,
                }
            } else {
                enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?
            };
            let id = device_id_string(&device)?;
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            let format_ptr = client.GetMixFormat()?;
            if format_ptr.is_null() {
                bail!("GetMixFormat returned null");
            }
            let format: WAVEFORMATEX = *format_ptr;
            let rate = format.nSamplesPerSec;
            let channels = format.nChannels;
            let bits = format.wBitsPerSample;
            let tag = format.wFormatTag;
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK,
                10_000_000,
                0,
                format_ptr,
                None,
            )?;
            CoTaskMemFree(Some(format_ptr as *const core::ffi::c_void));
            let capture: IAudioCaptureClient = client.GetService()?;
            client.Start()?;
            Ok((client, capture, rate, channels, id, bits, tag))
        })();
        match setup {
            Err(error) => {
                let _ = ready.send(Err(anyhow::anyhow!("{error}")));
                if needs_uninit {
                    CoUninitialize();
                }
                return Err(anyhow::anyhow!("{error}"));
            }
            Ok((client, capture, rate, channels, id, bits, tag)) => {
                let _ = ready.send(Ok((rate, channels, id)));
                let mut scratch: Vec<f32> = Vec::new();
                while !stop.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(10));
                    loop {
                        let packet = match capture.GetNextPacketSize() {
                            Ok(packet) => packet,
                            Err(_) => break,
                        };
                        if packet == 0 {
                            break;
                        }
                        let mut data: *mut u8 = std::ptr::null_mut();
                        let mut frames = 0u32;
                        let mut flags = 0u32;
                        if capture
                            .GetBuffer(&mut data, &mut frames, &mut flags, None, None)
                            .is_err()
                        {
                            break;
                        }
                        // AUDCLNT_BUFFERFLAGS_SILENT = 0x2
                        if flags & 0x2 != 0 || data.is_null() {
                            scratch.clear();
                            scratch.resize(frames as usize * channels as usize, 0.0);
                        } else {
                            decode_packet(
                                data,
                                frames as usize,
                                channels as usize,
                                bits,
                                tag,
                                &mut scratch,
                            );
                        }
                        if let Ok(mut buffer) = samples.lock() {
                            buffer.extend_from_slice(&scratch);
                        }
                        let _ = capture.ReleaseBuffer(frames);
                    }
                }
                let _ = client.Stop();
                if needs_uninit {
                    CoUninitialize();
                }
                Ok(())
            }
        }
    };
    result
}

#[cfg(windows)]
unsafe fn device_id_string(device: &windows::Win32::Media::Audio::IMMDevice) -> Result<String> {
    use windows::Win32::System::Com::CoTaskMemFree;
    // SAFETY: GetId returns a CoTaskMem-allocated wide string we free.
    unsafe {
        let raw = device.GetId()?;
        let text = raw.to_string().unwrap_or_default();
        CoTaskMemFree(Some(raw.0 as *const core::ffi::c_void));
        Ok(text)
    }
}

/// Decode one WASAPI mix packet into mono f32 samples. Handles 32-bit float,
/// 16-bit and 24-bit PCM; unknown layouts fall back to silence.
#[cfg(windows)]
fn decode_packet(
    data: *const u8,
    frames: usize,
    channels: usize,
    bits: u16,
    tag: u16,
    out: &mut Vec<f32>,
) {
    // SAFETY: WASAPI guarantees frames * channels * bits/8 bytes at `data`.
    unsafe {
        out.clear();
        out.reserve(frames);
        if channels == 0 {
            return;
        }
        match (tag, bits) {
            (3, 32) | (0xFFFE, 32) => {
                let slice = std::slice::from_raw_parts(data as *const f32, frames * channels);
                for frame in slice.chunks_exact(channels) {
                    out.push(frame.iter().sum::<f32>() / channels as f32);
                }
            }
            (1, 16) | (0xFFFE, 16) => {
                let slice = std::slice::from_raw_parts(data as *const i16, frames * channels);
                for frame in slice.chunks_exact(channels) {
                    let sum: f32 = frame.iter().map(|&s| f32::from(s) / 32_768.0).sum();
                    out.push(sum / channels as f32);
                }
            }
            (1, 24) => {
                for frame in 0..frames {
                    let mut sum = 0.0f32;
                    for channel in 0..channels {
                        let offset = (frame * channels + channel) * 3;
                        let b0 = *data.add(offset) as i32;
                        let b1 = *data.add(offset + 1) as i32;
                        let b2 = *data.add(offset + 2) as i8 as i32;
                        let value = (b0 | (b1 << 8) | (b2 << 16)) as f32 / 8_388_608.0;
                        sum += value;
                    }
                    out.push(sum / channels as f32);
                }
            }
            _ => out.resize(frames, 0.0),
        }
    }
}

/// List active output endpoints as (friendly label, endpoint id).
#[allow(dead_code)]
pub fn render_endpoints() -> Vec<(String, String)> {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::Media::Audio::{
            eRender, IMMDeviceCollection, IMMDeviceEnumerator, MMDeviceEnumerator,
            DEVICE_STATE_ACTIVE,
        };
        use windows::Win32::System::Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
        };
        let init = CoInitializeEx(None, COINIT_MULTITHREADED);
        let needs_uninit = init.is_ok();
        let mut out = Vec::new();
        if let Ok(enumerator) =
            CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
        {
            if let Ok(collection) = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) {
                let count = collection.GetCount().unwrap_or(0);
                for index in 0..count {
                    if let Ok(device) = collection.Item(index) {
                        let id = device_id_string(&device).unwrap_or_default();
                        let short = id.rsplit('.').next().unwrap_or(&id).replace(['{', '}'], "");
                        let short: String = short.chars().take(8).collect();
                        out.push((format!("Output {} ({short})", index + 1), id));
                    }
                }
            }
        }
        let _ = std::mem::size_of::<IMMDeviceCollection>();
        if needs_uninit {
            CoUninitialize();
        }
        out
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Play a WAV file asynchronously on the default output device; a new call
/// replaces the previous sound (used for synthesized UI tones).
#[cfg(windows)]
pub fn play_wav_async(path: &std::path::Path) -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME, SND_NODEFAULT};
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: wide is NUL-terminated for the duration of the call.
    unsafe {
        PlaySoundW(
            PCWSTR(wide.as_ptr()),
            None,
            SND_FILENAME | SND_ASYNC | SND_NODEFAULT,
        )
        .as_bool()
    }
}

#[cfg(windows)]
use std::os::windows::ffi::OsStrExt;

#[cfg(not(windows))]
pub fn play_wav_async(_path: &std::path::Path) -> bool {
    false
}

/// Stop any asynchronous UI tone.
#[cfg(windows)]
pub fn stop_sound() {
    use windows::Win32::Media::Audio::{PlaySoundW, SND_PURGE};
    // SAFETY: null sound with SND_PURGE stops playback.
    unsafe {
        let _ = PlaySoundW(windows::core::PCWSTR::null(), None, SND_PURGE);
    }
}

#[cfg(not(windows))]
pub fn stop_sound() {}
