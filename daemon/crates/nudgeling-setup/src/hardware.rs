//! Which card there is and how the programs can use it.

use std::path::Path;
use std::process::{Command, Stdio};

use nudgeling_desktop::{GraphicsCard, graphics_cards};

use crate::catalog::Backend;

/// CUDA 13 needs at least this driver ...
const DRIVER: u32 = 580;
/// ... and a card of this generation (Turing), times ten.
const GENERATION: u32 = 75;

/// The card the models run on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hardware {
    /// `None` if the system does not tell.
    pub card: Option<GraphicsCard>,
    pub backend: Backend,
    /// An NVIDIA card whose driver is too old for the fast way.
    pub is_driver_old: bool,
}

impl Hardware {
    /// Asks system and driver; takes up to a second.
    #[must_use]
    pub fn look() -> Self {
        let card = graphics_cards().into_iter().next();
        let nvidia = card
            .as_ref()
            .filter(|card| card.is_nvidia)
            .and_then(|_| ask(Path::new("nvidia-smi"), &NVIDIA_SMI))
            .and_then(|answer| parse_nvidia(&answer));
        let backend = match nvidia {
            Some((driver, generation)) if driver >= DRIVER && generation >= GENERATION => {
                Backend::Cuda
            }
            _ => Backend::Vulkan,
        };
        Self {
            card,
            backend,
            is_driver_old: nvidia
                .is_some_and(|(driver, generation)| driver < DRIVER && generation >= GENERATION),
        }
    }

    /// Its memory in bytes, 0 if unknown.
    #[must_use]
    pub fn memory(&self) -> u64 {
        self.card.as_ref().map_or(0, |card| card.memory)
    }
}

const NVIDIA_SMI: [&str; 2] = [
    "--query-gpu=driver_version,compute_cap",
    "--format=csv,noheader",
];

/// Driver and generation times ten of the best card.
fn parse_nvidia(answer: &str) -> Option<(u32, u32)> {
    answer
        .lines()
        .filter_map(|line| {
            let (driver, generation) = line.split_once(',')?;
            let driver = driver.trim().split('.').next()?.parse().ok()?;
            let (major, minor) = generation.trim().split_once('.')?;
            let major: u32 = major.parse().ok()?;
            Some((driver, major * 10 + minor.parse::<u32>().ok()?))
        })
        .max_by_key(|(_, generation)| *generation)
}

/// Number of the card called `name` as the Vulkan programs count them. Asks
/// `program` (llama-server or crispasr) itself, since the order is its own.
#[must_use]
pub fn vulkan_card(program: &Path, name: &str) -> Option<u32> {
    let is_llama = program
        .file_stem()
        .is_some_and(|stem| stem == "llama-server");
    let question = if is_llama {
        "--list-devices"
    } else {
        "--diagnostics"
    };
    find_card(&ask(program, &[question])?, name)
}

/// `Vulkan1: <name> (…)` or `name=Vulkan1 desc=<name> mem=…`.
fn find_card(answer: &str, name: &str) -> Option<u32> {
    answer.lines().find_map(|line| {
        let (_, rest) = line.split_once("Vulkan")?;
        let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let (number, rest) = rest.split_at(digits);
        let rest = rest
            .strip_prefix(": ")
            .or_else(|| rest.strip_prefix(" desc="))?;
        rest.strip_prefix(name)
            .filter(|end| end.starts_with(" (") || end.starts_with(" mem="))?;
        number.parse().ok()
    })
}

/// What a program prints, without a window of its own.
fn ask(program: &Path, arguments: &[&str]) -> Option<String> {
    let mut command = Command::new(program);
    command.args(arguments).stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let output = command.output().ok()?;
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push('\n');
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_driver_says() {
        assert_eq!(parse_nvidia("621.40, 12.0\n"), Some((621, 120)));
        assert_eq!(
            parse_nvidia("560.1, 6.1\n560.1, 8.9\n\n"),
            Some((560, 89)),
            "the best of two"
        );
        assert_eq!(parse_nvidia("NVIDIA-SMI has failed"), None);
    }

    #[test]
    fn finds_the_card_in_both_lists() {
        let llama = "Available devices:\n  Vulkan0: Intel(R) Graphics (55705 MiB, 1 MiB free)\n  \
                     Vulkan1: NVIDIA GeForce RTX 5090 Laptop GPU (24137 MiB, 23369 MiB free)";
        let speech = "    [0] igpu   name=Vulkan0 desc=Intel(R) Graphics mem=55705/55705 MiB id=?\n    \
                      [1] gpu    name=Vulkan1 desc=NVIDIA GeForce RTX 5090 Laptop GPU mem=2/2 MiB";
        for list in [llama, speech] {
            assert_eq!(
                find_card(list, "NVIDIA GeForce RTX 5090 Laptop GPU"),
                Some(1)
            );
            assert_eq!(find_card(list, "Intel(R) Graphics"), Some(0));
            assert_eq!(find_card(list, "NVIDIA GeForce RTX 5090"), None);
        }
    }
}
