//! The bridge to Kotlin (`nudgeling.Native` in `mobile/android`).
//!
//! The room lives on the thread that draws; Kotlin calls everything from there.
//! So neither pointers nor locks cross the bridge. Only `play` and `hear` belong
//! to threads of their own, see [`Sound`].

use std::cell::RefCell;
use std::ffi::CString;
use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

use glam::vec2;
use jni::errors::ThrowRuntimeExAndDefault;
use jni::objects::{JByteArray, JClass, JObject, JShortArray, JString};
use jni::sys::{jboolean, jfloat, jint};
use jni::{Env, EnvUnowned};
use ndk::native_window::NativeWindow;
use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle,
};

use crate::room::language;
use crate::{Resident, Room, Sound, Touch, View};

// It is `const`; clippy does not see that for Android.
#[allow(clippy::missing_const_for_thread_local)]
mod drawing_thread {
    use super::{RefCell, Room};

    thread_local! {
        pub(super) static ROOM: RefCell<Option<Room>> = const { RefCell::new(None) };
    }
}
use drawing_thread::ROOM;

#[derive(Debug, thiserror::Error)]
enum BridgeError {
    #[error(transparent)]
    Java(#[from] jni::errors::Error),
    #[error("{0}")]
    Room(String),
}

/// The surface of the app; wgpu asks for the display as well.
struct Screen(NativeWindow);

impl HasWindowHandle for Screen {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        self.0.window_handle()
    }
}

impl HasDisplayHandle for Screen {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        Ok(DisplayHandle::android())
    }
}

fn bridge<'a, T: Default>(
    mut env: EnvUnowned<'a>,
    act: impl FnOnce(&mut Env<'a>) -> Result<T, BridgeError>,
) -> T {
    env.with_env(act).resolve::<ThrowRuntimeExAndDefault>()
}

/// `None`: no figure is open.
fn with_room<T>(act: impl FnOnce(&mut Room) -> T) -> Option<T> {
    ROOM.with_borrow_mut(|room| room.as_mut().map(act))
}

fn text_or_null<'a>(env: &mut Env<'a>, text: Option<String>) -> Result<JString<'a>, BridgeError> {
    Ok(match text {
        Some(text) => JString::from_str(env, text)?,
        None => JString::default(),
    })
}

fn size(width: jint, height: jint) -> (u32, u32) {
    (width.max(1).unsigned_abs(), height.max(1).unsigned_abs())
}

/// Reads the figure; takes a moment. `saved`: what `takeSaved` gave, or `null`;
/// `folder`: private to the app; `device`: name of the phone.
/// `true`: that could not be read, it starts afresh.
// SAFETY: the name is that of the native method in Kotlin and of nothing else.
#[unsafe(no_mangle)]
extern "system" fn Java_nudgeling_Native_open<'a>(
    env: EnvUnowned<'a>,
    _: JClass<'a>,
    figure: JByteArray<'a>,
    file: JString<'a>,
    saved: JString<'a>,
    tag: JString<'a>,
    folder: JString<'a>,
    device: JString<'a>,
    width: jint,
    height: jint,
    is_lean: jboolean,
) -> jboolean {
    log_to_system();
    bridge(env, |env| {
        let bytes = env.convert_byte_array(&figure)?;
        let file = file.try_to_string(env)?;
        let saved = if saved.is_null() {
            None
        } else {
            Some(saved.try_to_string(env)?)
        };
        let resident = Resident {
            figure: &bytes,
            file: &file,
            saved: saved.as_deref(),
            language: language(&tag.try_to_string(env)?),
        };
        let folder = PathBuf::from(folder.try_to_string(env)?);
        let device = device.try_to_string(env)?;
        let room = Room::with_home(resident, size(width, height), is_lean, &folder, &device)
            .map_err(|err| BridgeError::Room(format!("{err:#}")))?;
        let has_lost_state = room.has_lost_state();
        Sound::share(room.sound());
        ROOM.set(Some(room));
        Ok(has_lost_state)
    })
}

// SAFETY: as above.
#[unsafe(no_mangle)]
extern "system" fn Java_nudgeling_Native_close<'a>(_: EnvUnowned<'a>, _: JClass<'a>) {
    Sound::share(None);
    ROOM.set(None);
}

// SAFETY: as above.
#[unsafe(no_mangle)]
extern "system" fn Java_nudgeling_Native_attach<'a>(
    env: EnvUnowned<'a>,
    _: JClass<'a>,
    surface: JObject<'a>,
    width: jint,
    height: jint,
) {
    bridge(env, |env| {
        // SAFETY: Java handed over both for this call: its environment and a
        // `Surface`. What comes out holds a reference of its own.
        let window =
            unsafe { NativeWindow::from_surface(env.get_raw().cast(), surface.as_raw().cast()) };
        let window = window.ok_or_else(|| BridgeError::Room("the surface is gone".into()))?;
        with_room(|room| room.attach(Screen(window), size(width, height)))
            .unwrap_or(Ok(()))
            .map_err(|err| BridgeError::Room(err.to_string()))
    });
}

// SAFETY: as above.
#[unsafe(no_mangle)]
extern "system" fn Java_nudgeling_Native_detach<'a>(_: EnvUnowned<'a>, _: JClass<'a>) {
    with_room(Room::detach);
}

// SAFETY: as above.
#[unsafe(no_mangle)]
extern "system" fn Java_nudgeling_Native_frame<'a>(env: EnvUnowned<'a>, _: JClass<'a>) {
    bridge(env, |_| {
        with_room(Room::frame)
            .unwrap_or(Ok(()))
            .map_err(|err| BridgeError::Room(err.to_string()))
    });
}

/// `action`: 0 down, 1 moved, 2 up.
// SAFETY: as above.
#[unsafe(no_mangle)]
extern "system" fn Java_nudgeling_Native_touch<'a>(
    _: EnvUnowned<'a>,
    _: JClass<'a>,
    action: jint,
    x: jfloat,
    y: jfloat,
) {
    let touch = match action {
        0 => Touch::Down,
        1 => Touch::Moved,
        _ => Touch::Up,
    };
    with_room(|room| room.touch(touch, vec2(x, y)));
}

// SAFETY: as above.
#[unsafe(no_mangle)]
extern "system" fn Java_nudgeling_Native_showPod<'a>(
    _: EnvUnowned<'a>,
    _: JClass<'a>,
    is_pod: jboolean,
    flips_x: jboolean,
    flips_y: jboolean,
) {
    let view = if is_pod {
        View::Pod { flips_x, flips_y }
    } else {
        View::Room
    };
    with_room(|room| room.set_view(view));
}

// SAFETY: as above.
#[unsafe(no_mangle)]
extern "system" fn Java_nudgeling_Native_act<'a>(
    env: EnvUnowned<'a>,
    _: JClass<'a>,
    what: JString<'a>,
) -> jboolean {
    bridge(env, |env| {
        let what = what.try_to_string(env)?;
        Ok(with_room(|room| room.act(&what)).unwrap_or(false))
    })
}

/// See [`Room::home`].
// SAFETY: as above.
#[unsafe(no_mangle)]
extern "system" fn Java_nudgeling_Native_home<'a>(
    env: EnvUnowned<'a>,
    _: JClass<'a>,
    what: JString<'a>,
    text: JString<'a>,
) -> jboolean {
    bridge(env, |env| {
        let (what, text) = (what.try_to_string(env)?, text.try_to_string(env)?);
        Ok(with_room(|room| room.home(&what, &text)).unwrap_or(false))
    })
}

/// See [`Sound::fill`]; from the thread that plays. `false`: silence.
// SAFETY: as above.
#[unsafe(no_mangle)]
extern "system" fn Java_nudgeling_Native_play<'a>(
    env: EnvUnowned<'a>,
    _: JClass<'a>,
    samples: JShortArray<'a>,
    rate: jint,
    waiting_ms: jint,
) -> jboolean {
    bridge(env, |env| {
        let mut out = vec![0; samples.len(env)?];
        let waiting = Duration::from_millis(waiting_ms.max(0).unsigned_abs().into());
        let plays = Sound::shared()
            .is_some_and(|sound| sound.fill(&mut out, rate.max(1).unsigned_abs(), waiting));
        samples.set_region(env, 0, &out)?;
        Ok(plays)
    })
}

/// See [`Sound::hears`]; from the thread that records. The first `count` count.
// SAFETY: as above.
#[unsafe(no_mangle)]
extern "system" fn Java_nudgeling_Native_hear<'a>(
    env: EnvUnowned<'a>,
    _: JClass<'a>,
    samples: JShortArray<'a>,
    count: jint,
) {
    bridge(env, |env| {
        let there = samples.len(env)?;
        let count = usize::try_from(count).unwrap_or(0).min(there);
        let mut heard = vec![0; count];
        samples.get_region(env, 0, &mut heard)?;
        if let Some(sound) = Sound::shared() {
            sound.hears(&heard);
        }
        Ok(())
    });
}

/// See [`Room::news`]; `null`: no figure is open.
// SAFETY: as above.
#[unsafe(no_mangle)]
extern "system" fn Java_nudgeling_Native_news<'a>(
    env: EnvUnowned<'a>,
    _: JClass<'a>,
) -> JString<'a> {
    let news = with_room(|room| room.news());
    bridge(env, |env| text_or_null(env, news))
}

/// See [`Room::take_saved`]; `null`: nothing changed.
// SAFETY: as above.
#[unsafe(no_mangle)]
extern "system" fn Java_nudgeling_Native_takeSaved<'a>(
    env: EnvUnowned<'a>,
    _: JClass<'a>,
) -> JString<'a> {
    let saved = with_room(Room::take_saved).flatten();
    bridge(env, |env| text_or_null(env, saved))
}

/// Pictures per second, longest pause (ms), work per picture (ms), late pictures.
// SAFETY: as above.
#[unsafe(no_mangle)]
extern "system" fn Java_nudgeling_Native_report<'a>(
    env: EnvUnowned<'a>,
    _: JClass<'a>,
) -> JString<'a> {
    let report = with_room(|room| room.report()).unwrap_or_default();
    bridge(env, |env| {
        let text = format!(
            "{:.1};{:.1};{:.1};{}",
            report.frames_per_second, report.longest_ms, report.work_ms, report.late
        );
        Ok(JString::from_str(env, text)?)
    })
}

/// `adb logcat -s nudgeling`.
struct SystemLog;

impl Write for SystemLog {
    fn write(&mut self, line: &[u8]) -> std::io::Result<usize> {
        let text: Vec<u8> = line.iter().copied().filter(|b| *b != 0).collect();
        if let Ok(text) = CString::new(text) {
            let priority = ndk_sys::android_LogPriority::ANDROID_LOG_INFO.0;
            #[allow(clippy::cast_possible_wrap)]
            // SAFETY: both texts end with a zero and live until the call is over.
            unsafe {
                ndk_sys::__android_log_write(priority as _, c"nudgeling".as_ptr(), text.as_ptr());
            }
        }
        Ok(line.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn log_to_system() {
    use tracing_subscriber::EnvFilter;
    // Fails if the app was opened before in this process.
    let _ = tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::new(
            "info,wgpu_core=warn,wgpu_hal=warn,naga=warn",
        ))
        .with_ansi(false)
        .without_time()
        .with_writer(|| SystemLog)
        .try_init();
}
