//! The X11 adapter against a real X server (Xvfb) and a tiny window manager
//! played by the test. Skipped where Xvfb is not installed.
#![cfg(target_os = "linux")]

use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use nudgeling_desktop::linux::X11Desktop;
use nudgeling_desktop::{BackendKind, DesktopAdapter, DesktopError};
use nudgeling_protocol::{ScreenPoint, ScreenRect, WindowId};
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ChangeWindowAttributesAux, ConfigureWindowAux, ConnectionExt as _,
    CreateWindowAux, EventMask, PropMode, Window, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

/// A private X server, stopped on drop.
struct Server(Child, String);

impl Server {
    fn start() -> Option<Self> {
        let mut child = Command::new("Xvfb")
            .args([
                "-displayfd",
                "1",
                "-screen",
                "0",
                "1280x800x24",
                "-noreset",
                "-nolisten",
                "tcp",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let mut number = String::new();
        BufReader::new(child.stdout.take()?)
            .read_line(&mut number)
            .ok()?;
        assert!(
            !number.trim().is_empty(),
            "Xvfb does not start (under WSLg /tmp/.X11-unix is read-only: run the tests with \
             `unshare -Urm` and an own tmpfs there)"
        );
        Some(Self(child, format!(":{}", number.trim())))
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// What a window manager does, as far as the adapter needs it.
struct Manager {
    conn: RustConnection,
    root: Window,
    clients: Vec<Window>,
}

impl Manager {
    fn new(display: &str, supported: &[&str]) -> Self {
        let (conn, screen) = x11rb::connect(Some(display)).expect("connect");
        let root = conn.setup().roots[screen].root;
        conn.change_window_attributes(
            root,
            &ChangeWindowAttributesAux::new()
                .event_mask(EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY),
        )
        .expect("select")
        .check()
        .expect("only window manager");
        let this = Self {
            conn,
            root,
            clients: vec![],
        };
        let atoms: Vec<Atom> = supported.iter().map(|n| this.atom(n)).collect();
        this.set(root, "_NET_SUPPORTED", &atoms, AtomEnum::ATOM);
        this.set(root, "_NET_CURRENT_DESKTOP", &[0], AtomEnum::CARDINAL);
        this
    }

    fn atom(&self, name: &str) -> Atom {
        self.conn
            .intern_atom(false, name.as_bytes())
            .expect("ask")
            .reply()
            .expect("atom")
            .atom
    }

    fn set(&self, window: Window, name: &str, values: &[u32], kind: AtomEnum) {
        self.conn
            .change_property32(PropMode::REPLACE, window, self.atom(name), kind, values)
            .expect("set");
        self.conn.sync().expect("sync");
    }

    fn state(&self, window: Window, names: &[&str]) {
        let atoms: Vec<Atom> = names.iter().map(|n| self.atom(n)).collect();
        self.set(window, "_NET_WM_STATE", &atoms, AtomEnum::ATOM);
    }

    fn open(&mut self, title: &str, pid: u32, rect: ScreenRect) -> Window {
        let id = self.conn.generate_id().expect("id");
        self.conn
            .create_window(
                0,
                id,
                self.root,
                i16::try_from(rect.x).expect("x"),
                i16::try_from(rect.y).expect("y"),
                u16::try_from(rect.width).expect("width"),
                u16::try_from(rect.height).expect("height"),
                0,
                WindowClass::INPUT_OUTPUT,
                0,
                &CreateWindowAux::new(),
            )
            .expect("create");
        self.conn
            .change_property8(
                PropMode::REPLACE,
                id,
                self.atom("_NET_WM_NAME"),
                self.atom("UTF8_STRING"),
                title.as_bytes(),
            )
            .expect("title");
        self.conn
            .change_property8(
                PropMode::REPLACE,
                id,
                AtomEnum::WM_CLASS,
                AtomEnum::STRING,
                b"editor\0Editor\0",
            )
            .expect("class");
        self.set(id, "_NET_WM_PID", &[pid], AtomEnum::CARDINAL);
        self.set(id, "_NET_WM_DESKTOP", &[0], AtomEnum::CARDINAL);
        self.conn.map_window(id).expect("map");
        self.clients.push(id);
        self.set(
            self.root,
            "_NET_CLIENT_LIST_STACKING",
            &self.clients.clone(),
            AtomEnum::WINDOW,
        );
        self.activate(id);
        id
    }

    fn activate(&self, window: Window) {
        self.set(self.root, "_NET_ACTIVE_WINDOW", &[window], AtomEnum::WINDOW);
    }

    /// Next request: message name, window, numbers. Moves are carried out.
    fn serve(&self) -> (String, Window, Vec<i32>) {
        for _ in 0..200 {
            while let Some(event) = self.conn.poll_for_event().expect("event") {
                match event {
                    Event::ClientMessage(m) => {
                        let name = self
                            .conn
                            .get_atom_name(m.type_)
                            .expect("ask")
                            .reply()
                            .expect("name")
                            .name;
                        let data = m
                            .data
                            .as_data32()
                            .map(|v| i32::from_ne_bytes(v.to_ne_bytes()))
                            .to_vec();
                        let name = String::from_utf8(name).expect("utf8");
                        if name == "_NET_MOVERESIZE_WINDOW" {
                            self.place(m.window, data[1], data[2]);
                        }
                        return (name, m.window, data);
                    }
                    Event::ConfigureRequest(r) => {
                        let (x, y) = (i32::from(r.x), i32::from(r.y));
                        self.place(r.window, x, y);
                        return ("configure".into(), r.window, vec![x, y]);
                    }
                    _ => {}
                }
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("no request arrived");
    }

    fn place(&self, window: Window, x: i32, y: i32) {
        self.conn
            .configure_window(window, &ConfigureWindowAux::new().x(x).y(y))
            .expect("move");
        self.conn.sync().expect("sync");
    }
}

const ALL: &[&str] = &["_NET_CLIENT_LIST", "_NET_MOVERESIZE_WINDOW"];

#[test]
fn lists_moves_and_watches_windows() {
    let Some(server) = Server::start() else {
        eprintln!("skipped: Xvfb is not installed");
        return;
    };
    // Without a window manager there is nothing to work with.
    assert!(matches!(
        X11Desktop::connect_to(Some(&server.1)),
        Err(DesktopError::Unsupported { .. })
    ));

    let mut manager = Manager::new(&server.1, ALL);
    let desk = X11Desktop::connect_to(Some(&server.1)).expect("connect");
    assert_eq!(desk.backend(), BackendKind::X11);
    assert!(desk.get_visible_windows().expect("empty").is_empty());

    let lower = manager.open("Größe – notes", 10, ScreenRect::new(100, 120, 400, 300));
    let upper = manager.open("Browser", 11, ScreenRect::new(300, 200, 500, 400));
    let overlay = manager.open("Stage", 99, ScreenRect::new(0, 0, 1280, 800));
    desk.exclude_process(99);

    let windows = desk.get_visible_windows().expect("list");
    let titles: Vec<&str> = windows.iter().map(|w| w.title.as_str()).collect();
    assert_eq!(
        titles,
        ["Browser", "Größe – notes"],
        "topmost first, without the overlay"
    );
    assert_eq!(windows[1].rect, ScreenRect::new(100, 120, 400, 300));
    assert_eq!(windows[1].app_id, "Editor");
    assert_eq!(windows[1].process_id, 10);

    // A picture of the window itself, not of the overlay above it.
    let picture = desk.capture_window(windows[1].id).expect("picture");
    assert_eq!((picture.width, picture.height), (400, 300));
    assert_eq!(picture.rgb.len(), 400 * 300 * 3);

    // A frame belongs to the window, a shadow does not.
    manager.set(
        lower,
        "_NET_FRAME_EXTENTS",
        &[2, 2, 30, 2],
        AtomEnum::CARDINAL,
    );
    manager.set(
        upper,
        "_GTK_FRAME_EXTENTS",
        &[20, 20, 15, 25],
        AtomEnum::CARDINAL,
    );
    let rect = |w: Window| desk.window_info(WindowId(u64::from(w))).expect("info").rect;
    assert_eq!(rect(lower), ScreenRect::new(98, 90, 404, 332));
    assert_eq!(rect(upper), ScreenRect::new(320, 215, 460, 360));

    // Moving a window with a shadow puts the visible corner where it belongs,
    // also to negative coordinates.
    for target in [ScreenPoint::new(500, 250), ScreenPoint::new(-60, 40)] {
        desk.set_window_position(WindowId(u64::from(upper)), target)
            .expect("move");
        assert_eq!(manager.serve().0, "_NET_MOVERESIZE_WINDOW");
        assert_eq!(rect(upper).origin(), target);
    }

    // States.
    manager.activate(upper);
    assert!(
        desk.window_info(WindowId(u64::from(upper)))
            .expect("info")
            .is_foreground
    );
    assert!(!desk.is_fullscreen_active().expect("fullscreen"));
    manager.state(upper, &["_NET_WM_STATE_FULLSCREEN"]);
    assert!(desk.is_fullscreen_active().expect("fullscreen"));
    manager.activate(lower);
    assert_eq!(
        desk.fullscreen_windows().expect("fullscreen"),
        [rect(upper)],
        "without the keyboard too"
    );
    manager.activate(upper);
    assert!(matches!(
        desk.set_window_position(WindowId(u64::from(upper)), ScreenPoint::new(0, 0)),
        Err(DesktopError::WindowStateRefused { .. })
    ));
    manager.state(overlay, &["_NET_WM_STATE_FULLSCREEN"]);
    manager.activate(overlay);
    assert!(!desk.is_fullscreen_active().expect("overlay does not count"));
    manager.state(upper, &["_NET_WM_STATE_HIDDEN"]);
    manager.set(lower, "_NET_WM_DESKTOP", &[1], AtomEnum::CARDINAL);
    assert!(
        desk.get_visible_windows().expect("list").is_empty(),
        "minimized, other desktop"
    );

    // Panels, unknown and closed windows are out of reach.
    for id in [
        WindowId(u64::from(manager.root)),
        WindowId(1),
        WindowId(u64::MAX),
    ] {
        assert!(matches!(
            desk.window_info(id),
            Err(DesktopError::WindowNotFound(_))
        ));
    }
    manager.conn.destroy_window(upper).expect("destroy");
    manager.conn.sync().expect("sync");
    assert!(
        desk.get_visible_windows().is_ok(),
        "a window may vanish at any time"
    );

    desk.hide_overlay_from_taskbar(99).expect("hide");
    let (name, window, data) = manager.serve();
    assert_eq!((name.as_str(), window), ("_NET_WM_STATE", overlay));
    assert_eq!(data[0], 1);

    manager
        .conn
        .warp_pointer(x11rb::NONE, manager.root, 0, 0, 0, 0, 321, 123)
        .expect("warp");
    manager.conn.sync().expect("sync");
    assert_eq!(
        desk.get_cursor_position().expect("cursor"),
        ScreenPoint::new(321, 123)
    );
    assert!(desk.idle_time().is_ok());
}

#[test]
fn moves_without_the_newer_message() {
    let Some(server) = Server::start() else {
        eprintln!("skipped: Xvfb is not installed");
        return;
    };
    let mut manager = Manager::new(&server.1, &["_NET_CLIENT_LIST"]);
    let desk = X11Desktop::connect_to(Some(&server.1)).expect("connect");
    let window = manager.open("Old", 10, ScreenRect::new(100, 120, 400, 300));
    let id = WindowId(u64::from(window));
    desk.set_window_position(id, ScreenPoint::new(40, 60))
        .expect("move");
    assert_eq!(manager.serve().0, "configure");
    assert_eq!(
        desk.window_info(id).expect("info").rect.origin(),
        ScreenPoint::new(40, 60)
    );
}
