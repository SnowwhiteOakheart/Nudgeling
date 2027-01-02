//! Keeps an eye on a window for the user: until something is finished, gone or
//! there. Without any model.

use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::Duration;

use nudgeling_desktop::{Control, ControlKind, DesktopAdapter, DesktopError};
use nudgeling_protocol::{ScreenRect, WindowId};
use tokio_util::sync::CancellationToken;

use crate::apps::plain;

/// How often it looks.
const EVERY: Duration = Duration::from_secs(5);
/// Then it gives up.
const AT_MOST: Duration = Duration::from_secs(6 * 60 * 60);
/// So many windows at once.
const MOST: usize = 3;
/// It has to look the same this often: windows flicker while they change.
const SURE_AFTER: u8 = 2;

/// What the user waits for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Until {
    /// Something that shows its progress is over.
    Finished,
    /// These words are not there any more.
    Gone(String),
    /// These words are there.
    Appears(String),
}

/// How the window looks right now.
#[derive(Debug)]
enum Look {
    Closed,
    /// Minimized, or it does not answer: nobody can tell.
    Unknown,
    Shows(Vec<Control>),
}

/// How it ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum End {
    /// What the user waited for.
    Happened,
    /// The window was closed.
    Closed,
    /// It took too long.
    GaveUp,
}

/// Why it does not watch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// It watches enough already.
    TooMany,
    /// Nothing there shows its progress.
    NoProgress,
    /// What should go away is not there.
    NotThere,
    /// What should appear is there already.
    ThereAlready,
    /// The window or the system does not tell.
    Unknown,
}

#[derive(Debug)]
struct Watch {
    until: Until,
    /// The most that ran at the same time. Some programs always show a bar.
    most_running: usize,
    hits: u8,
}

fn running(controls: &[Control]) -> usize {
    let runs = |c: &&Control| matches!(c.kind, ControlKind::Progress(p) if p != Some(100));
    controls.iter().filter(runs).count()
}

fn shows(controls: &[Control], words: &str) -> bool {
    let words = format!(" {} ", plain(words));
    controls
        .iter()
        .any(|c| format!(" {} ", plain(&c.name)).contains(&words))
}

impl Watch {
    fn begin(until: Until, controls: &[Control]) -> Result<Self, Refusal> {
        let most_running = running(controls);
        match &until {
            Until::Finished if most_running == 0 => return Err(Refusal::NoProgress),
            Until::Gone(words) if !shows(controls, words) => return Err(Refusal::NotThere),
            Until::Appears(words) if shows(controls, words) => return Err(Refusal::ThereAlready),
            _ => {}
        }
        Ok(Self {
            until,
            most_running,
            hits: 0,
        })
    }

    fn sees(&mut self, look: &Look) -> Option<End> {
        let controls = match look {
            Look::Closed => return Some(End::Closed),
            Look::Shows(controls) if !controls.is_empty() => controls,
            _ => return None,
        };
        let is_so = match &self.until {
            Until::Finished => {
                let now = running(controls);
                self.most_running = self.most_running.max(now);
                now < self.most_running
            }
            Until::Gone(words) => !shows(controls, words),
            Until::Appears(words) => shows(controls, words),
        };
        self.hits = if is_so { self.hits + 1 } else { 0 };
        (self.hits >= SURE_AFTER).then_some(End::Happened)
    }
}

/// Blocks for as long as the window needs to answer.
fn look(desktop: &dyn DesktopAdapter, window: WindowId) -> Look {
    match desktop.controls(window) {
        Err(DesktopError::WindowNotFound(_)) => Look::Closed,
        Err(err) => {
            tracing::debug!(%err, "the window does not tell what it shows");
            Look::Unknown
        }
        // A minimized window shows nothing, but nothing is over.
        Ok(controls) => match desktop.get_visible_windows() {
            Ok(windows) if windows.iter().any(|w| w.id == window) => Look::Shows(controls),
            _ => Look::Unknown,
        },
    }
}

/// A progress bar that is running.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Bar {
    pub area: ScreenRect,
    pub percent: Option<u8>,
}

/// The widest bar that runs: small ones show parts of the work.
fn bar(controls: &[Control]) -> Option<Bar> {
    let bars = controls.iter().filter_map(|c| match c.kind {
        ControlKind::Progress(percent) if percent != Some(100) => Some(Bar {
            area: c.area,
            percent,
        }),
        _ => None,
    });
    bars.max_by_key(|bar| bar.area.width)
}

/// Everything it watches right now; all of it ends with this.
#[derive(Debug, Default)]
pub(crate) struct Watches(Mutex<Running>);

#[derive(Debug, Default)]
struct Running {
    stop: CancellationToken,
    /// Alive as long as somebody watches.
    each: Vec<Weak<()>>,
}

impl Drop for Watches {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Watches {
    /// Watches `window` and tells `tell` how it ended. `may_look` is asked
    /// before every look; without it this ends silently. While it waits for a
    /// progress to be over, `along` hears how far it is.
    pub(crate) async fn start(
        &self,
        desktop: Arc<dyn DesktopAdapter>,
        window: WindowId,
        until: Until,
        may_look: impl Fn() -> bool + Send + 'static,
        along: impl Fn(Bar) + Send + 'static,
        tell: impl FnOnce(End) + Send + 'static,
    ) -> Result<(), Refusal> {
        let looks = async move |desktop: Arc<dyn DesktopAdapter>| {
            tokio::task::spawn_blocking(move || look(desktop.as_ref(), window))
                .await
                .unwrap_or(Look::Unknown)
        };
        let Look::Shows(controls) = looks(Arc::clone(&desktop)).await else {
            return Err(Refusal::Unknown);
        };
        let is_progress = until == Until::Finished;
        let along = move |look: &Look| {
            if let Look::Shows(controls) = look
                && is_progress
                && let Some(bar) = bar(controls)
            {
                along(bar);
            }
        };
        let mut watch = Watch::begin(until, &controls)?;
        let (stop, alive) = {
            let mut running = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            running.each.retain(|watch| watch.strong_count() > 0);
            if running.each.len() >= MOST {
                return Err(Refusal::TooMany);
            }
            let alive = Arc::new(());
            running.each.push(Arc::downgrade(&alive));
            (running.stop.clone(), alive)
        };
        along(&Look::Shows(controls));
        tokio::spawn(async move {
            let _alive = alive;
            let since = tokio::time::Instant::now();
            let end = loop {
                tokio::select! {
                    () = stop.cancelled() => return,
                    () = tokio::time::sleep(EVERY) => {}
                }
                if !may_look() {
                    return;
                }
                let look = looks(Arc::clone(&desktop)).await;
                if let Some(end) = watch.sees(&look) {
                    break end;
                }
                along(&look);
                if since.elapsed() >= AT_MOST {
                    break End::GaveUp;
                }
            };
            // The user may have changed their mind during the last look.
            if !stop.is_cancelled() {
                tell(end);
            }
        });
        Ok(())
    }

    /// Stops watching; `false` if there was nothing to stop.
    pub(crate) fn stop(&self) -> bool {
        let mut running = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let had_any = running.each.iter().any(|watch| watch.strong_count() > 0);
        std::mem::take(&mut *running).stop.cancel();
        had_any
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nudgeling_desktop::{MockDesktop, WindowInfo};

    const WINDOW: WindowId = WindowId(7);

    fn control(name: &str, kind: ControlKind) -> Control {
        Control {
            name: name.into(),
            kind,
            area: ScreenRect::new(0, 0, 10, 10),
            is_enabled: true,
        }
    }

    fn bar(percent: Option<u8>) -> Control {
        control("", ControlKind::Progress(percent))
    }

    fn text(words: &str) -> Control {
        control(words, ControlKind::Text)
    }

    #[test]
    fn notices_the_end_of_a_progress() {
        let begin = |controls: &[Control]| Watch::begin(Until::Finished, controls);
        assert_eq!(begin(&[text("Hallo")]).err(), Some(Refusal::NoProgress));
        assert_eq!(begin(&[bar(Some(100))]).err(), Some(Refusal::NoProgress));
        let mut watch = begin(&[bar(Some(40))]).expect("it runs");
        let mut sees = |controls: Vec<Control>| watch.sees(&Look::Shows(controls));
        assert_eq!(sees(vec![bar(Some(100))]), None);
        // The next step begins.
        assert_eq!(sees(vec![bar(Some(3)), bar(Some(10))]), None);
        assert_eq!(sees(vec![text("Fertig")]), None);
        assert_eq!(sees(vec![]), None);
        assert_eq!(sees(vec![text("Fertig")]), Some(End::Happened));
        assert_eq!(watch.sees(&Look::Unknown), None);
        assert_eq!(watch.sees(&Look::Closed), Some(End::Closed));
    }

    #[test]
    fn notices_words() {
        let shown = [text("Bitte warten, es lädt")];
        let gone = |words: &str| Watch::begin(Until::Gone(words.into()), &shown);
        assert_eq!(gone("wart").err(), Some(Refusal::NotThere));
        let mut watch = gone("bitte warten").expect("there");
        assert_eq!(watch.sees(&Look::Shows(shown.to_vec())), None);
        assert_eq!(watch.sees(&Look::Shows(vec![text("x")])), None);
        assert_eq!(
            watch.sees(&Look::Shows(vec![text("x")])),
            Some(End::Happened)
        );
        let there = Watch::begin(Until::Appears("lädt".into()), &shown);
        assert_eq!(there.err(), Some(Refusal::ThereAlready));
    }

    #[tokio::test(start_paused = true)]
    async fn tells_once_and_can_be_stopped() {
        let desktop = Arc::new(MockDesktop::new());
        desktop.insert_window(WindowInfo {
            id: WINDOW,
            title: "Installer".into(),
            app_id: "x".into(),
            process_id: 1,
            rect: ScreenRect::new(0, 0, 100, 100),
            is_maximized: false,
            is_foreground: true,
        });
        desktop.set_controls(WINDOW, vec![bar(Some(10))]);
        let watches = Watches::default();
        let bars = Arc::new(Mutex::new(Vec::new()));
        let start = async || {
            let (tx, rx) = tokio::sync::oneshot::channel();
            let tell = move |end| {
                let _ = tx.send(end);
            };
            let system: Arc<dyn DesktopAdapter> = desktop.clone();
            let heard = Arc::clone(&bars);
            let along = move |bar: Bar| heard.lock().expect("bars").push(bar.percent);
            let started = watches.start(system, WINDOW, Until::Finished, || true, along, tell);
            started.await.map(|()| rx)
        };
        let told = start().await.expect("it watches");
        desktop.set_controls(WINDOW, vec![text("Fertig")]);
        assert_eq!(told.await, Ok(End::Happened));
        assert_eq!(*bars.lock().expect("bars"), [Some(10)]);
        assert!(!watches.stop());

        desktop.set_controls(WINDOW, vec![bar(None)]);
        let mut all = Vec::new();
        for _ in 0..MOST {
            all.push(start().await.expect("it watches"));
        }
        assert_eq!(start().await.err(), Some(Refusal::TooMany));
        assert!(watches.stop());
        for told in all {
            assert!(told.await.is_err(), "it was stopped");
        }
        let told = start().await.expect("it watches again");
        desktop.remove_window(WINDOW);
        assert_eq!(told.await, Ok(End::Closed));
    }
}
