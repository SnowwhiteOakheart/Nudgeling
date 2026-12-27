//! Whether a game needs the graphics card for itself, and what follows from it.
//!
//! A program in front that has a monitor to itself counts as a game, unless it
//! is known to show films, pages or slides. The game goes on while its window
//! is minimized. The figure watches it as long as it fills a monitor. Titles are only compared, never stored or logged.

use std::time::Duration;

use nudgeling_desktop::{DesktopAdapter, GraphicsMemory, WindowInfo};
use nudgeling_protocol::{MakesRoom, ScreenRect, WindowId};
use tokio::time::Instant;

use crate::senses::Scene;

/// How often to look.
pub const LOOK_EVERY: Duration = Duration::from_secs(2);
/// Something has to fill the screen this long before it counts.
const SETTLED: Duration = Duration::from_secs(5);
/// Games replace their window when they start or change the resolution.
const GONE: Duration = Duration::from_secs(10);
/// It is a window among others now, so it may not have been a game.
const SMALL: Duration = Duration::from_secs(120);
/// Nobody goes back to a game that was put away for so long.
const PUT_AWAY: Duration = Duration::from_secs(30 * 60);

/// Window classes or titles of programs that fill the screen without needing
/// the card: browsers and what is built on them, players, slides, other
/// computers, the lock screen. In lower case.
#[rustfmt::skip]
const NO_GAMES: &[&str] = &[
    "chrome_widgetwin", "mozillawindowclass", "firefox", "chromium", "google-chrome", "brave", "vivaldi", "msedge",
    "vlc", "mpv", "mediaplayer", "media player", "medienwiedergabe", "kodi", "plex", "jellyfin", "celluloid", "totem",
    "screenclass", "powerpnt", "powerpoint", "impress",
    "tscshellcontainerclass", "vmware", "virtualbox", "moonlight", "parsec",
    "lockapp", "windowsscreensaverclass", "nudgeling",
];

fn may_be_game(window: &WindowInfo) -> bool {
    match Scene::of(&window.title, &window.app_id) {
        Some(Scene::Game) => return true,
        Some(_) => return false,
        None => {}
    }
    let (title, app) = (window.title.to_lowercase(), window.app_id.to_lowercase());
    !NO_GAMES
        .iter()
        .any(|name| title.contains(name) || app.contains(name))
}

/// At least this much stays free beside a game.
const RESERVE: u64 = 3 << 29;
/// The memory has to be short this many times in a row; games fill it in
/// bursts while they load.
const SHORT_LOOKS: u32 = 2;

/// Whether less is free than should be once `need` more bytes are taken.
#[must_use]
pub fn is_short(memory: GraphicsMemory, need: u64) -> bool {
    memory.free < need.saturating_add(RESERVE.max(memory.total / 10))
}

/// Decides whether the models make room. Once they did, they stay away until
/// the game is over; otherwise they would come and go.
#[derive(Debug, Default)]
pub struct Room {
    is_made: bool,
    short_looks: u32,
}

impl Room {
    /// The models are not loaded yet and need `need` bytes.
    pub fn at_start(
        &mut self,
        wish: MakesRoom,
        is_playing: bool,
        memory: impl FnOnce() -> Option<GraphicsMemory>,
        need: u64,
    ) -> bool {
        self.is_made = is_playing
            && match wish {
                MakesRoom::Always => true,
                MakesRoom::Auto => memory().is_none_or(|m| is_short(m, need)),
                MakesRoom::Never => false,
            };
        self.is_made
    }

    /// Whether [`Self::decide`] wants to know how full the card is.
    #[must_use]
    pub fn asks_for_memory(&self, wish: MakesRoom, is_playing: bool) -> bool {
        is_playing && !self.is_made && wish == MakesRoom::Auto
    }

    /// A card that does not tell how full it is counts as full: the game goes
    /// first.
    pub fn decide(
        &mut self,
        wish: MakesRoom,
        is_playing: bool,
        memory: Option<GraphicsMemory>,
    ) -> bool {
        if !is_playing || wish == MakesRoom::Never {
            *self = Self::default();
        } else if wish == MakesRoom::Always {
            self.is_made = true;
        } else if !self.is_made {
            let is_short = memory.is_none_or(|m| is_short(m, 0));
            self.short_looks = if is_short { self.short_looks + 1 } else { 0 };
            self.is_made = self.short_looks >= SHORT_LOOKS;
        }
        self.is_made
    }
}

/// Watches for games.
#[derive(Debug, Default)]
pub struct Playtime {
    /// Fills the screen since then.
    candidate: Option<(WindowId, Instant)>,
    game: Option<WindowId>,
    /// The game does not fill the screen, for which reason and since when.
    away: Option<(Duration, Instant)>,
    /// The monitor it filled last.
    screen: Option<ScreenRect>,
}

impl Playtime {
    /// The game and the monitor it fills. One that vanished may be back in a
    /// moment.
    #[must_use]
    pub fn shown(&self) -> Option<(WindowId, ScreenRect)> {
        let is_there = self.away.is_none_or(|(patience, _)| patience == GONE);
        self.game.zip(self.screen).filter(|_| is_there)
    }

    /// Looks at the desktop when the program starts: a game that is there
    /// already counts at once.
    pub fn first_look(&mut self, desktop: &dyn DesktopAdapter) -> bool {
        let full = desktop.fullscreen_windows().unwrap_or_default();
        let shown = desktop.get_visible_windows().unwrap_or_default();
        self.game = Self::in_front(&full, &shown);
        self.game.is_some()
    }

    /// Looks again; `true` while a game goes on.
    pub fn look(&mut self, desktop: &dyn DesktopAdapter) -> bool {
        let now = Instant::now();
        let full = desktop.fullscreen_windows().unwrap_or_default();
        let shown = if full.is_empty() && self.game.is_none() {
            Vec::new()
        } else {
            desktop.get_visible_windows().unwrap_or_default()
        };
        if let Some(window) = Self::in_front(&full, &shown) {
            let since = match self.candidate {
                Some((same, since)) if same == window => since,
                _ => now,
            };
            self.candidate = Some((window, since));
            if self.game.is_some() || now - since >= SETTLED {
                self.game = Some(window);
                self.away = None;
            }
        } else {
            self.candidate = None;
        }
        let Some(game) = self.game else { return false };
        match Self::whereabouts(desktop, &full, &shown, game) {
            Ok(screen) => {
                self.away = None;
                self.screen = Some(screen);
            }
            Err(patience) => {
                let since = match self.away {
                    Some((same, since)) if same == patience => since,
                    _ => now,
                };
                self.away = Some((patience, since));
                if now - since >= patience {
                    self.game = None;
                    self.away = None;
                }
            }
        }
        self.game.is_some()
    }

    fn in_front(full: &[ScreenRect], shown: &[WindowInfo]) -> Option<WindowId> {
        shown
            .iter()
            .find(|w| w.is_foreground)
            .filter(|w| full.contains(&w.rect) && may_be_game(w))
            .map(|w| w.id)
    }

    /// The screen that `game` still fills, otherwise how long to wait for it.
    fn whereabouts(
        desktop: &dyn DesktopAdapter,
        full: &[ScreenRect],
        shown: &[WindowInfo],
        game: WindowId,
    ) -> Result<ScreenRect, Duration> {
        let Some(window) = shown.iter().find(|w| w.id == game) else {
            let exists = desktop.window_info(game).is_ok();
            return Err(if exists { PUT_AWAY } else { GONE });
        };
        full.contains(&window.rect)
            .then_some(window.rect)
            .ok_or(SMALL)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nudgeling_desktop::MockDesktop;

    const SCREEN: ScreenRect = ScreenRect::new(0, 0, 2560, 1440);

    fn window(id: u64, title: &str, app_id: &str, rect: ScreenRect) -> WindowInfo {
        WindowInfo {
            id: WindowId(id),
            title: title.into(),
            app_id: app_id.into(),
            process_id: 7,
            rect,
            is_maximized: false,
            is_foreground: true,
        }
    }

    async fn after(p: &mut Playtime, desktop: &MockDesktop, wait: Duration) -> bool {
        let end = Instant::now() + wait;
        while Instant::now() < end {
            tokio::time::advance(LOOK_EVERY).await;
            p.look(desktop);
        }
        p.look(desktop)
    }

    #[test]
    fn films_pages_and_slides_are_no_games() {
        for (title, app, is_game) in [
            ("Cyberpunk 2077", "W2ViewportClass", true),
            ("Unknown", "UnrealWindow", true),
            ("ELDEN RING", "Chrome_WidgetWin_1", true),
            (
                "Etwas - YouTube - Mozilla Firefox",
                "MozillaWindowClass",
                false,
            ),
            ("Ein Artikel - Google Chrome", "Chrome_WidgetWin_1", false),
            ("film.mkv - VLC media player", "Qt5QWindowIcon", false),
            ("Medienwiedergabe", "ApplicationFrameWindow", false),
            ("Bildschirmpräsentation", "screenClass", false),
            ("main.rs - Visual Studio Code", "Chrome_WidgetWin_1", false),
        ] {
            assert_eq!(
                may_be_game(&window(1, title, app, SCREEN)),
                is_game,
                "{title}"
            );
        }
    }

    #[test]
    fn models_stay_while_there_is_room() {
        const GB: u64 = 1 << 30;
        let card = |free: u64| {
            Some(GraphicsMemory {
                total: 24 * GB,
                free,
            })
        };
        let (always, auto, never) = (MakesRoom::Always, MakesRoom::Auto, MakesRoom::Never);
        let mut room = Room::default();
        assert!(!room.asks_for_memory(auto, false) && room.asks_for_memory(auto, true));
        assert!(!room.decide(auto, true, card(6 * GB)));
        assert!(!room.decide(auto, true, card(GB)), "only for a moment");
        assert!(!room.decide(auto, true, card(6 * GB)));
        assert!(!room.decide(auto, true, card(GB)));
        assert!(room.decide(auto, true, card(GB)));
        assert!(!room.asks_for_memory(auto, true));
        assert!(room.decide(auto, true, card(20 * GB)), "until it is over");
        assert!(!room.decide(auto, false, None));

        assert!(room.decide(always, true, None));
        assert!(
            room.decide(auto, true, card(20 * GB)),
            "no coming and going"
        );
        assert!(!room.decide(never, true, card(0)));
        assert!(!room.decide(auto, true, None));
        assert!(room.decide(auto, true, None), "nobody knows");

        let start = |wish, free| Room::default().at_start(wish, true, || card(free), 12 * GB);
        assert!(start(auto, 13 * GB) && !start(auto, 15 * GB));
        assert!(start(always, 24 * GB) && !start(never, 0));
        assert!(!Room::default().at_start(always, false, || None, 0));
    }

    #[tokio::test(start_paused = true)]
    async fn knows_which_monitor_the_game_fills() {
        let desktop = MockDesktop::new();
        let mut p = Playtime::default();
        desktop.insert_window(window(1, "Cyberpunk 2077", "W2ViewportClass", SCREEN));
        desktop.set_fullscreen_windows(vec![SCREEN]);
        assert!(!p.look(&desktop) && p.shown().is_none());
        assert!(after(&mut p, &desktop, SETTLED).await);
        assert_eq!(p.shown(), Some((WindowId(1), SCREEN)));
        // Put away: the game goes on, but there is nothing to see.
        desktop.set_fullscreen_windows(Vec::new());
        assert!(after(&mut p, &desktop, LOOK_EVERY).await);
        assert_eq!(p.shown(), None);
    }

    #[tokio::test(start_paused = true)]
    async fn a_game_begins_and_ends() {
        let desktop = MockDesktop::new();
        let mut p = Playtime::default();
        assert!(!p.first_look(&desktop));
        desktop.insert_window(window(1, "Spiel", "UnityWndClass", SCREEN));
        assert!(!after(&mut p, &desktop, SETTLED * 2).await, "only large");
        desktop.set_fullscreen_windows(vec![SCREEN]);
        assert!(!p.look(&desktop), "not at once");
        assert!(after(&mut p, &desktop, SETTLED).await);
        assert!(Playtime::default().first_look(&desktop), "at the start");

        // The user looks something up on the other monitor, for long.
        let mut game = window(1, "Spiel", "UnityWndClass", SCREEN);
        game.is_foreground = false;
        desktop.insert_window(game);
        assert!(after(&mut p, &desktop, PUT_AWAY).await);

        // In a small window it ends after a while, but not if it comes back.
        desktop.set_fullscreen_windows(Vec::new());
        assert!(after(&mut p, &desktop, SMALL / 2).await);
        desktop.set_fullscreen_windows(vec![SCREEN]);
        assert!(p.look(&desktop));
        desktop.set_fullscreen_windows(Vec::new());
        assert!(after(&mut p, &desktop, SMALL / 2).await);
        assert!(!after(&mut p, &desktop, SMALL).await);
    }

    #[tokio::test(start_paused = true)]
    async fn a_closed_game_is_over_soon() {
        let desktop = MockDesktop::new();
        let game = window(1, "Spiel", "UnityWndClass", SCREEN);
        desktop.insert_window(game.clone());
        desktop.set_fullscreen_windows(vec![SCREEN]);
        let mut p = Playtime::default();
        assert!(p.first_look(&desktop));
        // Its launcher makes room for the game itself.
        desktop.remove_window(game.id);
        assert!(p.look(&desktop));
        desktop.insert_window(WindowInfo {
            id: WindowId(2),
            ..game
        });
        assert!(after(&mut p, &desktop, GONE * 3).await);
        desktop.remove_window(WindowId(2));
        assert!(p.look(&desktop));
        assert!(!after(&mut p, &desktop, GONE).await);
    }
}
