//! The command line of the stage (see `nudgeling-daemon/src/stage_process.rs`).

use std::path::PathBuf;

use nudgeling_protocol::{DEFAULT_IPC_PORT, ScreenRect};

use crate::figures::Figures;

#[derive(Debug, Clone)]
pub struct Options {
    /// Address of the daemon.
    pub url: String,
    /// `--model`: this file and no other, until the user chooses one.
    pub model: Option<PathBuf>,
    /// `--figure`: file name of a model of the menu to start as.
    pub figure: Option<String>,
    /// `--avatars`: where the user's own models are.
    pub figures: Figures,
    /// `--screen`: stays on this monitor.
    pub screen: Option<usize>,
    /// `--avoid`, several times: fullscreen windows it does not start in front of.
    pub avoid: Vec<ScreenRect>,
    /// `--ragdoll`: hangs and falls as a ragdoll before the daemon says so.
    pub ragdoll_falls: bool,
    /// The daemon asks for the leaner renderer.
    pub lean_graphics: bool,
    /// `--headless`: no window, for tests.
    pub headless: bool,
    /// The system lets the window choose its place. Not on Wayland: there it
    /// covers one monitor. Set by the app.
    pub moves_window: bool,
    /// `--guest`: a visitor. Not `figure` but another one; it comes in when the
    /// daemon says so and has no menu.
    pub guest: bool,
    /// `--at-door`: it was on another device and comes in through its door.
    pub at_door: bool,
    /// Pretends that this is the only monitor (tests put it out of sight).
    pub monitor: Option<ScreenRect>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            url: format!("ws://127.0.0.1:{DEFAULT_IPC_PORT}"),
            model: None,
            figure: None,
            figures: Figures::default(),
            screen: None,
            avoid: Vec::new(),
            ragdoll_falls: false,
            lean_graphics: false,
            headless: false,
            moves_window: true,
            guest: false,
            at_door: false,
            monitor: None,
        }
    }
}

impl Options {
    /// Reads the arguments without the program's name. What it does not know
    /// it leaves out.
    #[must_use]
    pub fn parse(args: impl IntoIterator<Item = String>) -> Self {
        let mut options = Self::default();
        for arg in args {
            let (key, value) = arg.split_once('=').unwrap_or((&arg, ""));
            match key {
                "--model" => options.model = Some(value.into()),
                "--figure" => options.figure = Some(value.to_owned()),
                "--avatars" => options.figures = Figures::new(value.into()),
                "--url" => options.url = value.to_owned(),
                "--port" => match value.parse::<u16>() {
                    Ok(port) => options.url = format!("ws://127.0.0.1:{port}"),
                    Err(err) => tracing::warn!(%err, value, "not a port"),
                },
                // -1 = all of them.
                "--screen" => options.screen = value.parse().ok(),
                "--avoid" => options.avoid.extend(rect(value)),
                "--monitor" => options.monitor = rect(value),
                "--ragdoll" => options.ragdoll_falls = true,
                "--lean" | "gl_compatibility" => options.lean_graphics = true,
                "--headless" => options.headless = true,
                "--guest" => options.guest = true,
                "--at-door" => options.at_door = true,
                _ => tracing::debug!(arg, "ignored"),
            }
        }
        options
    }

    /// The model to start as.
    #[must_use]
    pub fn start_model(&self) -> Option<PathBuf> {
        if self.guest {
            return self.visitor(std::process::id() as usize);
        }
        let chosen = || {
            self.figure
                .as_deref()
                .and_then(|file| self.figures.find(file))
        };
        self.model
            .clone()
            .or_else(chosen)
            .or_else(|| self.figures.first_bundled())
    }
}

impl Options {
    /// Any model but the one that lives here; `None` if there is no other.
    fn visitor(&self, roll: usize) -> Option<PathBuf> {
        let home = self
            .figure
            .clone()
            .filter(|file| self.figures.find(file).is_some())
            .or_else(|| {
                let first = self.figures.first_bundled()?;
                Some(first.file_name()?.to_str()?.to_owned())
            });
        let mut others = self.figures.available();
        others.retain(|f| Some(&f.file) != home.as_ref());
        let chosen = others.get(roll.checked_rem(others.len())?)?;
        self.figures.find(&chosen.file)
    }
}

/// `x,y,width,height`
fn rect(value: &str) -> Option<ScreenRect> {
    let numbers: Vec<i32> = value.split(',').map_while(|n| n.parse().ok()).collect();
    match numbers[..] {
        [x, y, width, height] => Some(ScreenRect::new(x, y, width, height)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Options {
        Options::parse(line.split(' ').map(str::to_owned))
    }

    #[test]
    fn reads_what_the_daemon_passes() {
        let o = parse(
            "--path stage --rendering-method gl_compatibility -- --port=4711 --real-pixels --avatars=own --figure=mira.vrm",
        );
        assert_eq!(o.url, "ws://127.0.0.1:4711");
        assert!(o.lean_graphics && !o.headless && o.screen.is_none() && o.model.is_none());
        assert_eq!(
            (o.figures.own_dir(), o.figure.as_deref()),
            ("own".as_ref(), Some("mira.vrm"))
        );
        let o = parse("--model=a=b.glb --screen=1 --port=x");
        assert_eq!(
            (o.start_model(), o.screen),
            (Some("a=b.glb".into()), Some(1))
        );
        assert_eq!(o.url, Options::default().url);
        assert_eq!(parse("--screen=-1").screen, None);
        let own = parse("--monitor=-20000,0,800,600").monitor;
        assert_eq!(own, Some(ScreenRect::new(-20000, 0, 800, 600)));
        let avoid = parse("--avoid=0,0,800,600 --avoid=x --avoid=-9,0,9,9").avoid;
        assert_eq!(
            avoid,
            [
                ScreenRect::new(0, 0, 800, 600),
                ScreenRect::new(-9, 0, 9, 9)
            ]
        );
    }
}
