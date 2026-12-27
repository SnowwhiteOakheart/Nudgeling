//! Films the figure on a virtual screen that exists only in memory: nothing
//! appears on the desktop, and nobody has to keep their hands off the mouse.
//! `film/studio.ps1` calls it; `film/README.md` tells how a story is written.
//!
//! ```text
//! nudgeling-studio props <story> <work>
//! nudgeling-studio lines <story> <work> [film]
//! nudgeling-studio names <story> <work> <film>
//! nudgeling-studio shoot <story> <work> <wide|tall> <part> [second]
//! nudgeling-studio words <story> <work> <film>
//! ```
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]

mod actor;
mod picture;
mod props;
mod shoot;
mod sound;
mod story;
mod words;

use std::path::Path;

use anyhow::{Context as _, Result, bail};

use story::{Shape, Story};

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let [what, path, work, rest @ ..] = args.as_slice() else {
        bail!("what, which story and which folder?");
    };
    let story = Story::read(Path::new(path))?;
    // Edge and ffmpeg run elsewhere.
    let work = &std::path::absolute(work)?;
    // <root>/film/stories/<story>.toml
    let film = Path::new(path)
        .ancestors()
        .nth(2)
        .context("the story lies in film/stories")?;
    match (*what, rest) {
        ("props", []) => props::draw(&story, film, work),
        ("lines", film) => {
            println!("{}", words::lines(&story, film.first().copied())?);
            Ok(())
        }
        ("names", [film]) => {
            println!(
                "{}",
                story
                    .film
                    .get(*film)
                    .context("no film of this name")?
                    .shape
                    .name()
            );
            for part in story.parts(film)? {
                println!("{}", part.name);
            }
            Ok(())
        }
        ("shoot", [shape, part, at @ ..]) => {
            let shape = if *shape == "tall" {
                Shape::Tall
            } else {
                Shape::Wide
            };
            let at = at.first().map(|at| at.parse()).transpose()?;
            let avatars = film.join("../avatars");
            shoot::shoot(&story, part, shape, (&avatars, work), at)
        }
        ("words", [film]) => words::write(&story, film, work),
        _ => bail!("props, lines, names, shoot or words"),
    }
}
