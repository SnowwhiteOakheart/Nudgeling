//! Looks around inside the package of the Microsoft Store edition, for
//! `test-msix.ps1`. It opens no window.
//!
//! * `store_probe <report> look` writes what the program sees there, and
//!   switches the start with the session on and off again.
//! * `store_probe <report> run <home> <program> [arguments]` starts a program
//!   as one of the package, with `home` as the folder of the user, and writes
//!   its process id.
//! * `store_probe <report> libraries <folder>` puts the runtime of Visual C++
//!   there, as the assistant does beside a program it loaded.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use nudgeling_desktop::{Autostart, platform_adapter, store_package};

fn main() -> std::io::Result<()> {
    let mut arguments = std::env::args_os().skip(1);
    let (Some(report), Some(task)) = (arguments.next().map(PathBuf::from), arguments.next()) else {
        return Err(std::io::Error::other("needs a file and a task"));
    };
    let lines = if task == "run" {
        run(arguments)?
    } else if task == "libraries" {
        let folder = arguments.next().unwrap_or_default();
        nudgeling_desktop::bring_cpp_runtime(folder.as_ref())?;
        vec!["libraries=ok".into()]
    } else {
        look()
    };
    // Renamed, so that nobody reads half of it.
    let unfinished = report.with_extension("part");
    std::fs::write(&unfinished, lines.join("\n"))?;
    std::fs::rename(unfinished, report)
}

fn look() -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(package) = store_package() {
        lines.push(format!("data={}", package.data_dir.display()));
        lines.push(format!("kept={}", package.kept_dir.display()));
    }
    let entry = Autostart::of_package("NudgelingStartup");
    let is_on = || entry.program().is_some();
    lines.push(format!("starts={}", is_on()));
    let this = std::env::current_exe().unwrap_or_default();
    match entry.set(Some(&this)) {
        Ok(()) => lines.push(format!("switched_on={}", is_on())),
        Err(err) => lines.push(format!("switched_on={err}")),
    }
    match entry.set(None) {
        Ok(()) => lines.push(format!("switched_off={}", !is_on())),
        Err(err) => lines.push(format!("switched_off={err}")),
    }
    // Not what plays: that is nobody's business.
    match platform_adapter().now_playing() {
        Ok(_) => lines.push("media=ok".into()),
        Err(err) => lines.push(format!("media={err}")),
    }
    lines
}

fn run(mut arguments: impl Iterator<Item = OsString>) -> std::io::Result<Vec<String>> {
    let (Some(home), Some(program)) = (arguments.next(), arguments.next()) else {
        return Err(std::io::Error::other("needs a folder and a program"));
    };
    let mut command = Command::new(program);
    command
        .args(arguments)
        .env("USERPROFILE", home)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    Ok(vec![format!("pid={}", command.spawn()?.id())])
}
