//! Remembers a window that is narrower for the figure, so that it gets its size
//! back even if this program ends without a chance to tidy up.
//!
//! The note is a small file. It is written before the window is touched and
//! removed when the window has its size back. At the next start the window is
//! only changed if it is certainly the same one and still as it was left;
//! everything else belongs to the user by now.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread::JoinHandle;

use nudgeling_desktop::{DesktopAdapter, WindowInfo};
use nudgeling_protocol::{ScreenRect, WindowId};
use serde::{Deserialize, Serialize};

/// Name of the file in the data folder.
pub const FILE: &str = "narrowed.json";
/// While it is pushed, the edge moves this far between two notes at most.
const STEP_PX: i32 = 24;

/// A narrowed window. More than its handle, as the system uses those again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    window: WindowId,
    process_id: u32,
    /// See [`DesktopAdapter::process_started`].
    process_started: u64,
    app_id: String,
    /// How the user left it.
    was: ScreenRect,
    /// How the figure left it.
    now: ScreenRect,
    /// The figure is still pushing.
    is_moving: bool,
}

impl Note {
    /// Notes `window` before it is touched; `None` if the system tells too
    /// little to know it again.
    #[must_use]
    pub fn of(desktop: &dyn DesktopAdapter, window: &WindowInfo) -> Option<Self> {
        let started = desktop.process_started(window.process_id);
        Some(Self {
            window: window.id,
            process_id: window.process_id,
            process_started: started.ok()?,
            app_id: window.app_id.clone(),
            was: window.rect,
            now: window.rect,
            is_moving: true,
        })
    }

    /// The same window on its way.
    #[must_use]
    pub fn moved_to(&self, now: ScreenRect) -> Self {
        Self {
            now,
            ..self.clone()
        }
    }

    /// The same window as it stays.
    #[must_use]
    pub fn left_at(self, now: ScreenRect) -> Self {
        Self {
            now,
            is_moving: false,
            ..self
        }
    }

    /// Whether `window` is still as the figure left it.
    fn is_as_left(&self, window: &WindowInfo) -> bool {
        let (rect, now, was) = (window.rect, self.now, self.was);
        if window.is_maximized || rect == was {
            return false;
        }
        if rect == now {
            return true;
        }
        // Between two notes: one edge a little further in, nothing else.
        let further = now.width - rect.width;
        self.is_moving
            && (1..=STEP_PX).contains(&further)
            && (rect.y, rect.height) == (was.y, was.height)
            && [
                [rect.x, now.x, was.x],
                [rect.right(), now.right(), was.right()],
            ]
            .iter()
            // The edge that is not pushed.
            .any(|[rect, now, was]| rect == was && now == was)
    }
}

/// Gives the window of the last run its size back if that run could not, and
/// forgets it in any case. Blocks shortly.
pub fn recover(file: &Path, desktop: &dyn DesktopAdapter) {
    let Ok(json) = std::fs::read(file) else {
        return;
    };
    remove(file);
    let note: Note = match serde_json::from_slice(&json) {
        Ok(note) => note,
        Err(err) => {
            tracing::debug!(%err, "no use for the note about a window");
            return;
        }
    };
    let is_ours = |info: &WindowInfo| {
        info.process_id == note.process_id
            && info.app_id == note.app_id
            && desktop
                .process_started(info.process_id)
                .is_ok_and(|started| started == note.process_started)
            && note.is_as_left(info)
    };
    if !desktop
        .window_info(note.window)
        .is_ok_and(|info| is_ours(&info))
    {
        tracing::debug!(window = %note.window, "the narrowed window is gone or changed");
        return;
    }
    match desktop.set_window_rect(note.window, note.was) {
        Ok(()) => {
            tracing::info!(window = %note.window, "a window of the last run has its size back")
        }
        Err(err) => tracing::warn!(%err, "cannot give a window of the last run its size back"),
    }
}

fn remove(file: &Path) {
    if let Err(err) = std::fs::remove_file(file)
        && err.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!(%err, "the note about a window stays");
    }
}

/// Replaced as a whole: half a note would be none.
fn write(file: &Path, note: &Note) -> anyhow::Result<()> {
    let fresh = file.with_extension("new");
    std::fs::write(&fresh, serde_json::to_vec(note)?)?;
    std::fs::rename(&fresh, file)?;
    Ok(())
}

enum Order {
    Write(Note),
    Clear,
    /// Tells once everything before it is done.
    Flush(tokio::sync::oneshot::Sender<()>),
}

/// Writes the notes one after the other, on a thread of its own: the window
/// moves on meanwhile.
#[derive(Debug)]
pub struct Notebook {
    orders: Option<mpsc::Sender<Order>>,
    thread: Option<JoinHandle<()>>,
}

impl Notebook {
    /// Notes go to `file`.
    #[must_use]
    pub fn new(file: PathBuf) -> Self {
        let (orders, todo) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("nudgeling-notes".into())
            .spawn(move || {
                for order in todo {
                    match order {
                        Order::Write(note) => {
                            if let Err(err) = write(&file, &note) {
                                tracing::warn!("narrowed window not noted: {err:#}");
                            }
                        }
                        Order::Clear => remove(&file),
                        Order::Flush(done) => {
                            let _ = done.send(());
                        }
                    }
                }
            });
        let thread = thread
            .inspect_err(|err| tracing::warn!(%err, "narrowed windows are not noted"))
            .ok();
        Self {
            orders: thread.is_some().then_some(orders),
            thread,
        }
    }

    fn order(&self, order: Order) {
        if let Some(orders) = &self.orders {
            let _ = orders.send(order);
        }
    }

    /// Replaces the note.
    pub fn write(&self, note: Note) {
        self.order(Order::Write(note));
    }

    /// The window is as the user wants it.
    pub fn clear(&self) {
        self.order(Order::Clear);
    }

    /// Waits until everything is on the disk.
    pub async fn flush(&self) {
        let (done, is_done) = tokio::sync::oneshot::channel();
        self.order(Order::Flush(done));
        let _ = is_done.await;
    }
}

impl Drop for Notebook {
    fn drop(&mut self) {
        self.orders = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nudgeling_desktop::MockDesktop;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// A file in a folder that is gone afterwards.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let id = (std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
            let folder = std::env::temp_dir().join(format!("nudgeling-note-{}-{}", id.0, id.1));
            std::fs::create_dir_all(&folder).expect("folder");
            Self(folder)
        }

        fn file(&self) -> PathBuf {
            self.0.join(FILE)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const WAS: ScreenRect = ScreenRect::new(1000, 100, 900, 400);
    const NOW: ScreenRect = ScreenRect::new(1000, 100, 700, 400);

    fn window(rect: ScreenRect) -> WindowInfo {
        WindowInfo {
            id: WindowId(5),
            title: "t".into(),
            app_id: "editor".into(),
            process_id: 7,
            rect,
            is_maximized: false,
            is_foreground: false,
        }
    }

    /// What becomes of `window` after a crash that left it at `NOW`.
    fn after(is_moving: bool, change: impl Fn(&MockDesktop, &mut WindowInfo)) -> ScreenRect {
        let folder = Scratch::new();
        let file = folder.file();
        let desk = MockDesktop::new();
        desk.set_process_started(7, 1234);
        let note = Note::of(&desk, &window(WAS)).expect("note");
        write(
            &file,
            &Note {
                now: NOW,
                is_moving,
                ..note
            },
        )
        .expect("write");
        let mut info = window(NOW);
        change(&desk, &mut info);
        desk.insert_window(info);
        recover(&file, &desk);
        assert!(!file.exists(), "forgotten in any case");
        desk.window_info(WindowId(5)).expect("window").rect
    }

    #[test]
    fn gives_the_window_back_only_if_it_is_untouched() {
        assert_eq!(after(false, |_, _| {}), WAS);
        let moved = ScreenRect::new(1001, 100, 700, 400);
        assert_eq!(after(false, |_, w| w.rect = moved), moved);
        let wider = ScreenRect::new(1000, 100, 710, 400);
        assert_eq!(after(false, |_, w| w.rect = wider), wider);
        assert_eq!(after(false, |_, w| w.is_maximized = true), NOW);
    }

    #[test]
    fn never_touches_another_window() {
        assert_eq!(after(false, |_, w| w.app_id = "other".into()), NOW);
        assert_eq!(
            after(false, |d, w| {
                w.process_id = 8;
                d.set_process_started(8, 1234);
            }),
            NOW
        );
        assert_eq!(after(false, |d, _| d.set_process_started(7, 99)), NOW);
    }

    #[test]
    fn finds_it_in_the_middle_of_the_push() {
        let further = ScreenRect::new(1000, 100, 690, 400);
        assert_eq!(after(true, |_, w| w.rect = further), WAS);
        assert_eq!(after(false, |_, w| w.rect = further), further, "at rest");
        for changed in [
            ScreenRect::new(1000, 100, 710, 400),
            ScreenRect::new(1000, 100, 600, 400),
            ScreenRect::new(1000, 100, 690, 410),
            ScreenRect::new(1005, 100, 690, 400),
        ] {
            assert_eq!(after(true, |_, w| w.rect = changed), changed);
        }
    }

    #[test]
    fn a_broken_note_does_no_harm() {
        let folder = Scratch::new();
        let file = folder.file();
        let desk = MockDesktop::new();
        recover(&file, &desk);
        std::fs::write(&file, "{").expect("write");
        recover(&file, &desk);
        assert!(!file.exists());
        assert!(desk.recorded_moves().is_empty());
        // Without evidence nothing is noted at all.
        assert!(Note::of(&desk, &window(WAS)).is_none());
    }
}
