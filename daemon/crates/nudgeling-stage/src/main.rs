//! The figure on the desktop. The daemon starts it; see `options.rs` for the
//! command line. Writes its log to the standard error output.
#![cfg_attr(windows, windows_subsystem = "windows")]

use nudgeling_stage::{Options, app, starter};
use tracing_subscriber::EnvFilter;

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| {
            // The libraries tell every little thing.
            EnvFilter::new("info,wgpu_core=warn,wgpu_hal=warn,naga=warn")
        }))
        .with_target(false)
        .with_ansi(false)
        .with_writer(std::io::stderr)
        .init();
    if cfg!(feature = "shipped") && !starter::is_nudgeling() {
        anyhow::bail!("this program belongs to Nudgeling, start that one instead");
    }
    let options = Options::parse(std::env::args().skip(1));
    if options.guest && options.start_model().is_none() {
        anyhow::bail!("there is no other figure that could visit");
    }
    if options.headless {
        app::headless::run(options)
    } else {
        app::window::run(options)
    }
}
