//! KDE Plasma / KWin backend (Wayland).
//!
//! KWin shows other windows only to its own scripts. So a small script
//! (`kwin_bridge.js`) is loaded over D-Bus; it reports windows and pointer to
//! a D-Bus object of this process and fetches the moves it should carry out.
//! Only calls from KWin itself are taken. The idea and the script's groundwork
//! come from OtakuSoul.
//!
//! KWin counts in logical pixels, everything else here in those of XWayland,
//! where the stage runs: logical times the highest monitor scale.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use nudgeling_protocol::{ScreenPoint, ScreenRect, WindowId};
use serde::{Deserialize, Serialize};
use zbus::blocking::Connection;
use zbus::blocking::connection::Builder;

use crate::{BackendKind, Capabilities, DesktopAdapter, DesktopError, Picture, Result, WindowInfo};

const KWIN: &str = "org.kde.KWin";
const SCRIPT: &str = include_str!("kwin_bridge.js");
/// Without a report for this long the script counts as gone (it says
/// something every 2 s).
const ALIVE: Duration = Duration::from_secs(6);
/// Moves are fetched at full rate until this long after the last one.
const LIVELY: Duration = Duration::from_millis(600);

/// A window as the script reports it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
struct Seen {
    id: String,
    title: String,
    app: String,
    pid: i64,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    fixed: bool,
    fullscreen: bool,
    active: bool,
}

#[derive(Debug, Deserialize)]
struct Report {
    scale: f64,
    windows: Vec<Seen>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct Move {
    id: String,
    x: f64,
    y: f64,
}

#[derive(Debug, Serialize)]
struct Orders<'a> {
    moves: Vec<Move>,
    lively: bool,
    hidden: &'a [u32],
}

/// What is known and what is to be done.
#[derive(Debug, Default)]
struct State {
    scale: f64,
    /// Topmost first.
    windows: Vec<Seen>,
    cursor: Option<(f64, f64)>,
    heard: Option<Instant>,
    /// The latest wish per window.
    moves: Vec<Move>,
    moved: Option<Instant>,
    hidden: Vec<u32>,
}

/// Stable number for KWin's window id (a UUID).
fn window_id(id: &str) -> WindowId {
    // FNV-1a
    WindowId(id.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    }))
}

#[allow(clippy::cast_possible_truncation)] // saturates, and screens are small
fn pixels(value: f64) -> i32 {
    value.round() as i32
}

impl State {
    fn describe(&self, seen: &Seen) -> WindowInfo {
        let at = |v: f64| pixels(v * self.scale);
        WindowInfo {
            id: window_id(&seen.id),
            title: seen.title.clone(),
            app_id: seen.app.clone(),
            process_id: u32::try_from(seen.pid).unwrap_or(0),
            rect: ScreenRect::new(at(seen.x), at(seen.y), at(seen.width), at(seen.height)),
            is_maximized: seen.fixed,
            is_foreground: seen.active,
        }
    }

    fn report(&mut self, report: Report) {
        self.scale = if report.scale.is_finite() && report.scale > 0.0 {
            report.scale
        } else {
            1.0
        };
        self.windows = report.windows;
        self.heard = Some(Instant::now());
    }

    fn orders(&mut self) -> String {
        let orders = Orders {
            moves: std::mem::take(&mut self.moves),
            lively: self.moved.is_some_and(|at| at.elapsed() < LIVELY),
            hidden: &self.hidden,
        };
        serde_json::to_string(&orders).unwrap_or_default()
    }

    fn request_move(&mut self, id: WindowId, to: ScreenPoint) -> Result<()> {
        let scale = self.scale;
        let Some(seen) = self.windows.iter_mut().find(|w| window_id(&w.id) == id) else {
            return Err(DesktopError::WindowNotFound(id));
        };
        if seen.fixed {
            return Err(DesktopError::WindowStateRefused {
                window: id,
                reason: "maximized or fixed",
            });
        }
        let wish = Move {
            id: seen.id.clone(),
            x: f64::from(to.x) / scale,
            y: f64::from(to.y) / scale,
        };
        // Already where it will be with the next report, so that whoever moves
        // it step by step does not take the delay for the user's hand.
        (seen.x, seen.y) = (wish.x, wish.y);
        self.moves.retain(|m| m.id != wish.id);
        self.moves.push(wish);
        self.moved = Some(Instant::now());
        Ok(())
    }
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The D-Bus object the script talks to. Arguments are JSON, because KWin's
/// JavaScript sends whole numbers as another type than fractions.
struct Bridge {
    state: Arc<Mutex<State>>,
    /// Unique bus name of KWin.
    kwin: String,
}

impl Bridge {
    fn sent_by_kwin(&self, header: &zbus::message::Header<'_>) -> bool {
        header.sender().is_some_and(|s| s.as_str() == self.kwin)
    }
}

#[zbus::interface(name = "org.nudgeling.Bridge")]
impl Bridge {
    #[allow(clippy::needless_pass_by_value)] // required by the macro
    fn cursor(&self, #[zbus(header)] header: zbus::message::Header<'_>, json: String) {
        if self.sent_by_kwin(&header)
            && let Ok(at) = serde_json::from_str(&json)
        {
            lock(&self.state).cursor = Some(at);
        }
    }

    #[allow(clippy::needless_pass_by_value)] // required by the macro
    fn windows(&self, #[zbus(header)] header: zbus::message::Header<'_>, json: String) {
        if !self.sent_by_kwin(&header) {
            return;
        }
        match serde_json::from_str(&json) {
            Ok(report) => lock(&self.state).report(report),
            Err(err) => tracing::warn!(%err, "KWin script sent something unreadable"),
        }
    }

    fn orders(&self, #[zbus(header)] header: zbus::message::Header<'_>) -> String {
        if self.sent_by_kwin(&header) {
            lock(&self.state).orders()
        } else {
            String::new()
        }
    }
}

/// KWin adapter. Unloads its script when dropped.
#[derive(Debug)]
pub struct KWinDesktop {
    bus: Connection,
    state: Arc<Mutex<State>>,
    excluded: Mutex<HashSet<u32>>,
}

fn bus_error(err: impl std::fmt::Display) -> DesktopError {
    DesktopError::Ipc(format!("KWin: {err}"))
}

fn plugin() -> String {
    format!("nudgeling_{}", std::process::id())
}

impl KWinDesktop {
    /// Loads the script into the running KWin of this session.
    ///
    /// # Errors
    /// No session bus, no KWin, or it refuses the script.
    pub fn connect() -> Result<Self> {
        // Private to the user, unlike /tmp: KWin runs what is in there.
        let dir = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .ok_or_else(|| bus_error("XDG_RUNTIME_DIR is not set"))?;
        Self::connect_with(Builder::session, &dir)
    }

    /// Like [`Self::connect`] with the bus at `address`; the script goes
    /// through `dir`, which must be private to the user.
    ///
    /// # Errors
    /// As [`Self::connect`].
    pub fn connect_to(address: &str, dir: &Path) -> Result<Self> {
        Self::connect_with(|| Builder::address(address), dir)
    }

    fn connect_with<'a>(bus: impl Fn() -> zbus::Result<Builder<'a>>, dir: &Path) -> Result<Self> {
        let service = format!("org.nudgeling.Bridge.p{}", std::process::id());
        let probe = bus().and_then(Builder::build).map_err(bus_error)?;
        let kwin = zbus::blocking::fdo::DBusProxy::new(&probe)
            .map_err(bus_error)?
            .get_name_owner(KWIN.try_into().map_err(bus_error)?)
            .map_err(bus_error)?
            .to_string();
        let state = Arc::new(Mutex::new(State {
            scale: 1.0,
            ..State::default()
        }));
        let bridge = Bridge {
            state: Arc::clone(&state),
            kwin,
        };
        let bus = bus()
            .and_then(|b| b.name(service.as_str()))
            .and_then(|b| b.serve_at("/Bridge", bridge))
            .and_then(Builder::build)
            .map_err(bus_error)?;
        let desktop = Self {
            bus,
            state,
            excluded: Mutex::default(),
        };
        desktop.load_script(&service, dir)?;
        Ok(desktop)
    }

    fn load_script(&self, service: &str, dir: &Path) -> Result<()> {
        let name = plugin();
        let file = dir.join(format!("{name}.js"));
        let script = SCRIPT
            .replace("%SERVICE%", service)
            .replace("%PLUGIN%", &name);
        std::fs::write(&file, script).map_err(bus_error)?;
        let loaded = self
            .bus
            .call_method(
                Some(KWIN),
                "/Scripting",
                Some("org.kde.kwin.Scripting"),
                "loadScript",
                &(file.to_string_lossy().as_ref(), name.as_str()),
            )
            .and_then(|reply| reply.body().deserialize::<i32>());
        let started = match loaded {
            Ok(id) if id >= 0 => self
                .bus
                .call_method(
                    Some(KWIN),
                    format!("/Scripting/Script{id}"),
                    Some("org.kde.kwin.Script"),
                    "run",
                    &(),
                )
                .map(drop)
                .map_err(bus_error),
            Ok(_) => Err(bus_error("the script was refused")),
            Err(err) => Err(bus_error(err)),
        };
        // KWin has read it by now.
        let _ = std::fs::remove_file(&file);
        started
    }

    /// The state, if the script still reports.
    fn live(&self) -> Result<MutexGuard<'_, State>> {
        let state = lock(&self.state);
        if state.heard.is_some_and(|at| at.elapsed() < ALIVE) {
            Ok(state)
        } else {
            Err(bus_error("the script does not report"))
        }
    }

    fn is_excluded(&self, seen: &Seen) -> bool {
        u32::try_from(seen.pid).is_ok_and(|pid| {
            self.excluded
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .contains(&pid)
        })
    }
}

impl Drop for KWinDesktop {
    fn drop(&mut self) {
        let _ = self.bus.call_method(
            Some(KWIN),
            "/Scripting",
            Some("org.kde.kwin.Scripting"),
            "unloadScript",
            &plugin(),
        );
    }
}

impl DesktopAdapter for KWinDesktop {
    fn backend(&self) -> BackendKind {
        BackendKind::KWin
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            idle_time: false,
            key_presses: false,
            capture: false,
            capture_screen: super::portal::found(),
            ..Capabilities::FULL
        }
    }

    fn capture_screen(&self) -> Result<Picture> {
        super::portal::capture(self.backend())
    }

    fn get_visible_windows(&self) -> Result<Vec<WindowInfo>> {
        let state = self.live()?;
        Ok(state
            .windows
            .iter()
            .filter(|w| !self.is_excluded(w))
            .map(|w| state.describe(w))
            .collect())
    }

    fn set_window_position(&self, id: WindowId, top_left: ScreenPoint) -> Result<()> {
        self.live()?.request_move(id, top_left)
    }

    fn is_fullscreen_active(&self) -> Result<bool> {
        Ok(self
            .live()?
            .windows
            .iter()
            .any(|w| w.active && w.fullscreen && !self.is_excluded(w)))
    }

    fn fullscreen_windows(&self) -> Result<Vec<ScreenRect>> {
        let state = self.live()?;
        Ok(state
            .windows
            .iter()
            .filter(|w| w.fullscreen && !self.is_excluded(w))
            .map(|w| state.describe(w).rect)
            .collect())
    }

    fn get_cursor_position(&self) -> Result<ScreenPoint> {
        let state = self.live()?;
        let (x, y) = state
            .cursor
            .ok_or_else(|| bus_error("pointer not reported yet"))?;
        Ok(ScreenPoint::new(
            pixels(x * state.scale),
            pixels(y * state.scale),
        ))
    }

    fn exclude_process(&self, process_id: u32) {
        self.excluded
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(process_id);
    }

    fn hide_overlay_from_taskbar(&self, process_id: u32) -> Result<()> {
        let mut state = lock(&self.state);
        if !state.hidden.contains(&process_id) {
            state.hidden.push(process_id);
        }
        Ok(())
    }
}
