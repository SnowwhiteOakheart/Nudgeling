//! In-memory [`DesktopAdapter`] for tests and headless development.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use nudgeling_protocol::{ScreenPoint, ScreenRect, WindowId};

use crate::{
    BackendKind, Capabilities, Control, DesktopAdapter, DesktopError, DesktopIcon, Hit, Picture,
    Playing, Power, ProcessorTime, Result, WindowInfo,
};

#[derive(Debug, Default)]
struct MockState {
    clock: Option<ScreenRect>,
    /// `None`: nobody listens.
    flashed: Option<Vec<WindowId>>,
    buttons: HashMap<WindowId, ScreenRect>,
    windows: Vec<WindowInfo>,
    cursor: ScreenPoint,
    fullscreen: bool,
    fullscreen_windows: Vec<ScreenRect>,
    idle: Duration,
    keys: Option<u64>,
    power: Option<Power>,
    processors: ProcessorTime,
    output: f32,
    playing: Option<Playing>,
    copied: Option<String>,
    excluded: HashSet<u32>,
    moves: Vec<(WindowId, ScreenPoint)>,
    min_width: i32,
    started: HashMap<u32, u64>,
    screen_only: bool,
    icons: Vec<DesktopIcon>,
    arranges_icons: bool,
    is_pressed: bool,
    controls: HashMap<WindowId, Vec<Control>>,
    frames: Vec<ScreenRect>,
}

/// Fake desktop that stores windows in memory and records every move.
#[derive(Debug, Default)]
pub struct MockDesktop {
    state: Mutex<MockState>,
}

impl MockDesktop {
    /// Creates an empty mock desktop.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> MutexGuard<'_, MockState> {
        // A poisoned mutex only means a test panicked mid-update; the data is
        // still usable for diagnostics.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The taskbar has a clock there.
    pub fn set_taskbar_clock(&self, clock: Option<ScreenRect>) {
        self.lock().clock = clock;
    }

    /// This window flashes, and the taskbar has a button for it there.
    pub fn flash(&self, id: WindowId, button: Option<ScreenRect>) {
        let mut state = self.lock();
        if let Some(flashed) = &mut state.flashed {
            flashed.push(id);
        }
        if let Some(button) = button {
            state.buttons.insert(id, button);
        }
    }

    /// The user holds the primary button, or lets go of it.
    pub fn hold_primary_button(&self, is_pressed: bool) {
        self.lock().is_pressed = is_pressed;
    }

    /// The icons on the desktop; `arranges`: it keeps them in order by itself.
    pub fn set_icons(&self, icons: Vec<DesktopIcon>, arranges: bool) {
        let mut state = self.lock();
        state.icons = icons;
        state.arranges_icons = arranges;
    }

    /// Adds (or replaces) a window.
    pub fn insert_window(&self, info: WindowInfo) {
        let mut state = self.lock();
        state.windows.retain(|w| w.id != info.id);
        state.windows.push(info);
    }

    /// What the window `id` shows from now on.
    pub fn set_controls(&self, id: WindowId, controls: Vec<Control>) {
        self.lock().controls.insert(id, controls);
    }

    /// The frames that were drawn.
    #[must_use]
    pub fn frames(&self) -> Vec<ScreenRect> {
        self.lock().frames.clone()
    }

    /// The window `id` is closed.
    pub fn remove_window(&self, id: WindowId) {
        self.lock().windows.retain(|w| w.id != id);
    }

    /// No window gets narrower than this.
    pub fn set_min_width(&self, width: i32) {
        self.lock().min_width = width;
    }

    /// The process `id` started then.
    pub fn set_process_started(&self, id: u32, started: u64) {
        self.lock().started.insert(id, started);
    }

    /// Only the screen can be pictured, as on Wayland.
    pub fn set_screen_pictures_only(&self) {
        self.lock().screen_only = true;
    }

    /// Sets the reported cursor position.
    pub fn set_cursor(&self, point: ScreenPoint) {
        self.lock().cursor = point;
    }

    /// Sets the reported fullscreen flag.
    pub fn set_fullscreen(&self, fullscreen: bool) {
        self.lock().fullscreen = fullscreen;
    }

    /// Sets the windows that cover a monitor.
    pub fn set_fullscreen_windows(&self, windows: Vec<ScreenRect>) {
        self.lock().fullscreen_windows = windows;
    }

    /// Sets the reported time since the last input.
    pub fn set_idle_time(&self, idle: Duration) {
        self.lock().idle = idle;
    }

    /// Sets the reported battery.
    pub fn set_power(&self, power: Option<Power>) {
        self.lock().power = power;
    }

    /// The processors work this much more of so much more time.
    pub fn spend_processor_time(&self, busy: u64, total: u64) {
        let time = &mut self.lock().processors;
        time.busy += busy;
        time.total += total;
    }

    /// Sets how loud the speakers play.
    pub fn set_output_level(&self, level: f32) {
        self.lock().output = level;
    }

    /// The text it put into the clipboard.
    pub fn copied(&self) -> Option<String> {
        self.lock().copied.clone()
    }

    /// Sets what plays.
    pub fn set_playing(&self, playing: Option<Playing>) {
        self.lock().playing = playing;
    }

    /// Somebody presses this many keys.
    pub fn press_keys(&self, count: u64) {
        if let Some(keys) = &mut self.lock().keys {
            *keys += count;
        }
    }

    /// All positions passed to [`DesktopAdapter::set_window_position`].
    #[must_use]
    pub fn recorded_moves(&self) -> Vec<(WindowId, ScreenPoint)> {
        self.lock().moves.clone()
    }
}

impl DesktopAdapter for MockDesktop {
    fn backend(&self) -> BackendKind {
        BackendKind::Mock
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            capture: !self.lock().screen_only,
            ..Capabilities::FULL
        }
    }

    /// A small black picture.
    fn capture_screen(&self) -> Result<Picture> {
        Ok(Picture {
            width: 64,
            height: 36,
            rgb: vec![0; 64 * 36 * 3],
        })
    }

    /// A grey picture of the window's size.
    fn capture_window(&self, id: WindowId) -> Result<Picture> {
        let rect = self.window_info(id)?.rect;
        let size = |v: i32| u32::try_from(v).unwrap_or(0);
        let (width, height) = (size(rect.width), size(rect.height));
        Ok(Picture {
            width,
            height,
            rgb: vec![128; width as usize * height as usize * 3],
        })
    }

    fn get_visible_windows(&self) -> Result<Vec<WindowInfo>> {
        let state = self.lock();
        Ok(state
            .windows
            .iter()
            .filter(|w| !state.excluded.contains(&w.process_id))
            .cloned()
            .collect())
    }

    fn set_window_position(&self, id: WindowId, top_left: ScreenPoint) -> Result<()> {
        let mut state = self.lock();
        let window = state
            .windows
            .iter_mut()
            .find(|w| w.id == id)
            .ok_or(DesktopError::WindowNotFound(id))?;
        if window.is_maximized {
            return Err(DesktopError::WindowStateRefused {
                window: id,
                reason: "maximized",
            });
        }
        window.rect = window.rect.with_origin(top_left);
        state.moves.push((id, top_left));
        Ok(())
    }

    fn set_window_rect(&self, id: WindowId, rect: ScreenRect) -> Result<()> {
        self.set_window_position(id, rect.origin())?;
        let mut state = self.lock();
        let min_width = state.min_width;
        if let Some(window) = state.windows.iter_mut().find(|w| w.id == id) {
            window.rect = rect;
            window.rect.width = rect.width.max(min_width);
        }
        Ok(())
    }

    fn maximize_window(&self, id: WindowId, on: bool) -> Result<()> {
        let mut state = self.lock();
        let window = state.windows.iter_mut().find(|w| w.id == id);
        window.ok_or(DesktopError::WindowNotFound(id))?.is_maximized = on;
        Ok(())
    }

    fn taskbar_clock(&self) -> Result<Option<ScreenRect>> {
        Ok(self.lock().clock)
    }

    fn watch_flashing(&self, on: bool) -> Result<()> {
        let flashed = &mut self.lock().flashed;
        *flashed = on.then(|| flashed.take().unwrap_or_default());
        Ok(())
    }

    fn flashed(&self) -> Result<Vec<WindowId>> {
        let mut state = self.lock();
        let flashed = state.flashed.as_mut().ok_or(DesktopError::Unsupported {
            backend: BackendKind::Mock,
            operation: "flashed",
            hint: "nobody asked to listen",
        })?;
        Ok(std::mem::take(flashed))
    }

    fn taskbar_button(&self, id: WindowId) -> Result<Option<ScreenRect>> {
        Ok(self.lock().buttons.get(&id).copied())
    }

    fn is_fullscreen_active(&self) -> Result<bool> {
        Ok(self.lock().fullscreen)
    }

    fn fullscreen_windows(&self) -> Result<Vec<ScreenRect>> {
        Ok(self.lock().fullscreen_windows.clone())
    }

    fn get_cursor_position(&self) -> Result<ScreenPoint> {
        Ok(self.lock().cursor)
    }

    fn idle_time(&self) -> Result<Duration> {
        Ok(self.lock().idle)
    }

    fn watch_key_presses(&self, on: bool) -> Result<()> {
        let keys = &mut self.lock().keys;
        *keys = on.then(|| keys.unwrap_or_default());
        Ok(())
    }

    fn key_presses(&self) -> Result<u64> {
        self.lock().keys.ok_or(DesktopError::Unsupported {
            backend: self.backend(),
            operation: "key_presses",
            hint: "nobody asked to count",
        })
    }

    fn power(&self) -> Result<Option<Power>> {
        Ok(self.lock().power)
    }

    fn desktop_icons(&self) -> Result<Vec<DesktopIcon>> {
        Ok(self.lock().icons.clone())
    }

    fn place_icons(&self, places: &[(String, ScreenPoint)]) -> Result<()> {
        let mut state = self.lock();
        if state.arranges_icons {
            return Err(DesktopError::Unsupported {
                backend: BackendKind::Mock,
                operation: "place_icons",
                hint: "the desktop arranges them",
            });
        }
        for (id, to) in places {
            for icon in state.icons.iter_mut().filter(|icon| icon.id == *id) {
                (icon.rect.x, icon.rect.y) = (to.x, to.y);
            }
        }
        Ok(())
    }

    fn primary_button(&self) -> Result<bool> {
        Ok(self.lock().is_pressed)
    }

    fn hit_at(&self, point: ScreenPoint) -> Result<Hit> {
        let state = self.lock();
        let hit = state.windows.iter().find(|w| {
            (w.rect.x..w.rect.right()).contains(&point.x)
                && (w.rect.y..w.rect.bottom()).contains(&point.y)
        });
        Ok(hit.map_or(Hit::Desktop, |w| Hit::Window(w.id)))
    }

    fn process_started(&self, process_id: u32) -> Result<u64> {
        let started = self.lock().started.get(&process_id).copied();
        started.ok_or(DesktopError::Unsupported {
            backend: BackendKind::Mock,
            operation: "process_started",
            hint: "nobody said when",
        })
    }

    fn processor_time(&self) -> Result<ProcessorTime> {
        Ok(self.lock().processors)
    }

    fn output_level(&self) -> Result<f32> {
        Ok(self.lock().output)
    }

    fn controls(&self, id: WindowId) -> Result<Vec<Control>> {
        self.window_info(id)?;
        Ok(self.lock().controls.get(&id).cloned().unwrap_or_default())
    }

    fn show_frame(&self, area: ScreenRect, _: Duration) -> Result<()> {
        self.lock().frames.push(area);
        Ok(())
    }

    fn copy_text(&self, text: &str) -> Result<()> {
        self.lock().copied = Some(text.to_owned());
        Ok(())
    }

    fn now_playing(&self) -> Result<Option<Playing>> {
        Ok(self.lock().playing.clone())
    }

    fn exclude_process(&self, process_id: u32) {
        self.lock().excluded.insert(process_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(id: u64, pid: u32) -> WindowInfo {
        WindowInfo {
            id: WindowId(id),
            title: format!("w{id}"),
            app_id: "test".into(),
            process_id: pid,
            rect: ScreenRect::new(0, 0, 100, 100),
            is_maximized: false,
            is_foreground: false,
        }
    }

    #[test]
    fn moves_and_excludes() {
        let desk = MockDesktop::new();
        desk.insert_window(window(1, 10));
        desk.insert_window(window(2, 20));
        desk.exclude_process(20);
        assert_eq!(desk.get_visible_windows().expect("list").len(), 1);

        desk.set_window_position(WindowId(1), ScreenPoint::new(50, 60))
            .expect("move");
        assert_eq!(
            desk.window_info(WindowId(1)).expect("info").rect.origin(),
            ScreenPoint::new(50, 60)
        );
        assert!(matches!(
            desk.set_window_position(WindowId(99), ScreenPoint::default()),
            Err(DesktopError::WindowNotFound(_))
        ));
    }
}
