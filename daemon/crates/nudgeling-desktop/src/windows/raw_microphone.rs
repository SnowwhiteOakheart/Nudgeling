//! Microphone sound before the effects of the driver, through WASAPI.
//!
//! Some drivers take away noise so eagerly that words lose their first sounds.
//! After `raw_mic.rs` of BUA Dive by Ali Sharjeell,
//! <https://github.com/AliSharjeell/BUADive>, MIT.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_E_DEVICE_INVALIDATED, AUDCLNT_E_UNSUPPORTED_FORMAT,
    AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMOPTIONS_RAW,
    AudioCategory_Other, AudioClientProperties, IAudioCaptureClient, IAudioClient2, IMMDevice,
    IMMDeviceEnumerator, MMDeviceEnumerator, eCapture, eConsole,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize,
};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::core::HSTRING;

use crate::{DesktopError, Result};

const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;
const WAVE_FORMAT_EXTENSIBLE: u16 = 0xFFFE;
/// 200 ms, in units of 100 ns.
const BUFFER: i64 = 2_000_000;
/// So long it waits for sound before it looks whether to stop.
const WAIT_MS: u32 = 200;
/// So often it looks whether the system uses another microphone.
const LOOK_EVERY: Duration = Duration::from_secs(3);

/// A thread that records until this is dropped.
#[derive(Debug)]
pub(crate) struct Recording {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Recording {
    pub(crate) fn open(
        id: Option<&str>,
        mut hear: impl FnMut(&[f32], usize, u32) + Send + 'static,
        gone: impl FnOnce() + Send + 'static,
    ) -> Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let its_stop = Arc::clone(&stop);
        let id = id.map(HSTRING::from);
        let (tx, rx) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("nudgeling-raw-mic".into())
            .spawn(move || {
                // SAFETY: this thread is new and has no COM yet.
                if let Err(err) = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok() {
                    let _ = tx.send(Err(err));
                    return;
                }
                match Capture::start(id.as_ref()) {
                    Ok(capture) => {
                        let _ = tx.send(Ok(()));
                        if let Err(err) = capture.run(&its_stop, &mut hear) {
                            tracing::warn!(%err, "the unprocessed microphone stopped");
                            gone();
                        }
                    }
                    Err(err) => {
                        let _ = tx.send(Err(err));
                    }
                }
                // SAFETY: belongs to the call above; `capture` is dropped.
                unsafe { CoUninitialize() };
            })
            .map_err(|err| DesktopError::Os {
                code: -1,
                message: err.to_string(),
            })?;
        let recording = Self {
            stop,
            thread: Some(thread),
        };
        match rx.recv() {
            Ok(Ok(())) => Ok(recording),
            Ok(Err(err)) => Err(super::os_error(&err)),
            Err(_) => Err(DesktopError::Os {
                code: -1,
                message: "the thread of the microphone ended".into(),
            }),
        }
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Event(HANDLE);

impl Drop for Event {
    fn drop(&mut self) {
        // SAFETY: the handle came from `CreateEventW` and is closed once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// The microphone of the system, which the user may change at any time.
struct OfSystem {
    all: IMMDeviceEnumerator,
    id: String,
}

impl OfSystem {
    fn now(all: &IMMDeviceEnumerator) -> windows::core::Result<(IMMDevice, String)> {
        // SAFETY: plain calls; the name is freed once, after it was copied.
        unsafe {
            let device = all.GetDefaultAudioEndpoint(eCapture, eConsole)?;
            let name = device.GetId()?;
            let id = name.to_string().unwrap_or_default();
            CoTaskMemFree(Some(name.0.cast_const().cast()));
            Ok((device, id))
        }
    }

    fn is_still(&self) -> bool {
        Self::now(&self.all).is_ok_and(|(_, id)| id == self.id)
    }
}

struct Capture {
    of_system: Option<OfSystem>,
    client: IAudioClient2,
    packets: IAudioCaptureClient,
    filled: Event,
    rate: u32,
    channels: usize,
}

impl Capture {
    fn start(id: Option<&HSTRING>) -> windows::core::Result<Self> {
        let size = u32::try_from(size_of::<AudioClientProperties>()).unwrap_or_default();
        // SAFETY: COM is initialized on this thread; `format` comes from the
        // system, is only read while it lives and is freed once.
        unsafe {
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let (device, of_system) = match id {
                Some(id) => (all.GetDevice(id)?, None),
                None => {
                    let (device, id) = OfSystem::now(&all)?;
                    (device, Some(OfSystem { all, id }))
                }
            };
            let client: IAudioClient2 = device.Activate(CLSCTX_ALL, None)?;
            client.SetClientProperties(&AudioClientProperties {
                cbSize: size,
                bIsOffload: false.into(),
                eCategory: AudioCategory_Other,
                Options: AUDCLNT_STREAMOPTIONS_RAW,
            })?;
            let format = client.GetMixFormat()?;
            let (tag, bits) = ((*format).wFormatTag, (*format).wBitsPerSample);
            let (rate, channels) = ((*format).nSamplesPerSec, usize::from((*format).nChannels));
            // The system mixes in 32-bit floating point.
            let is_float = matches!(tag, WAVE_FORMAT_IEEE_FLOAT | WAVE_FORMAT_EXTENSIBLE);
            let opened = if is_float && bits == 32 && channels > 0 {
                client.Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
                    BUFFER,
                    0,
                    format,
                    None,
                )
            } else {
                Err(AUDCLNT_E_UNSUPPORTED_FORMAT.into())
            };
            CoTaskMemFree(Some(format.cast_const().cast()));
            opened?;
            let filled = Event(CreateEventW(None, false, false, None)?);
            client.SetEventHandle(filled.0)?;
            let packets = client.GetService()?;
            client.Start()?;
            Ok(Self {
                of_system,
                client,
                packets,
                filled,
                rate,
                channels,
            })
        }
    }

    fn run(
        &self,
        stop: &AtomicBool,
        hear: &mut impl FnMut(&[f32], usize, u32),
    ) -> windows::core::Result<()> {
        let mut silence = Vec::new();
        let mut looked = Instant::now();
        while !stop.load(Ordering::Acquire) {
            if looked.elapsed() >= LOOK_EVERY {
                looked = Instant::now();
                if self.of_system.as_ref().is_some_and(|own| !own.is_still()) {
                    return Err(AUDCLNT_E_DEVICE_INVALIDATED.into());
                }
            }
            // SAFETY: the event lives as long as `self`; every packet is read
            // before it is given back, with the length the system names.
            unsafe {
                WaitForSingleObject(self.filled.0, WAIT_MS);
                while self.packets.GetNextPacketSize()? > 0 {
                    let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                    self.packets
                        .GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                    let length = usize::try_from(frames).unwrap_or_default() * self.channels;
                    let is_silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0.cast_unsigned() != 0;
                    if is_silent || data.is_null() {
                        silence.resize(length, 0.0);
                        hear(&silence, self.channels, self.rate);
                    } else {
                        let samples = std::slice::from_raw_parts(data.cast::<f32>(), length);
                        hear(samples, self.channels, self.rate);
                    }
                    self.packets.ReleaseBuffer(frames)?;
                }
            }
        }
        // SAFETY: plain call on a client that runs.
        unsafe { self.client.Stop() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Opens the real microphone for a moment, keeps nothing of it and tells
    /// only how much came: `cargo test -p nudgeling-desktop --lib
    /// real_raw_microphone -- --ignored --nocapture`
    #[test]
    #[ignore = "opens the microphone"]
    fn real_raw_microphone() {
        let (tx, rx) = mpsc::channel();
        let hear = move |samples: &[f32], channels: usize, rate: u32| {
            let _ = tx.send((samples.len() / channels, rate));
        };
        let recording = Recording::open(None, hear, || {}).expect("a microphone");
        std::thread::sleep(Duration::from_secs(1));
        drop(recording);
        let all: Vec<_> = rx.iter().collect();
        let frames: usize = all.iter().map(|(frames, _)| frames).sum();
        println!("{frames} frames, {:?}", all.first());
        assert!(frames > 0);
    }
}
