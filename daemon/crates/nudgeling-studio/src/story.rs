//! The story: a TOML file that says what is seen and said. `film/README.md`
//! explains how to write one.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, ensure};
use serde::Deserialize;
use serde_json::Value;

/// `[time, "what", arguments…]`.
pub type Action = Vec<Value>;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Story {
    /// Who plays; the first one is at home, the second one a visitor.
    pub cast: Vec<Role>,
    /// The files that are made: name and what is in them.
    pub film: BTreeMap<String, Film>,
    pub part: Vec<Part>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Role {
    pub name: String,
    /// File name in `avatars/`.
    pub figure: String,
    /// A speaker of the speech model.
    pub voice: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    /// 1920x1080, for YouTube and the website.
    Wide,
    /// 1080x1920 with large words, for TikTok, Shorts and Reels.
    Tall,
}

impl Shape {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Wide => "wide",
            Self::Tall => "tall",
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Film {
    pub shape: Shape,
    /// Names of parts in their order; empty = all that are not `extra`.
    #[serde(default)]
    pub parts: Vec<String>,
}

/// One picture and what is said to it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    pub name: String,
    /// The line at the top.
    #[serde(default)]
    pub title: String,
    /// A new chapter begins here.
    #[serde(default)]
    pub chapter: Option<String>,
    /// Only in films that name it.
    #[serde(default)]
    pub extra: bool,
    /// The visitor plays too.
    #[serde(default)]
    pub guest: bool,
    /// `[what, x, y, width, height]`: windows from back to front, numbered from 1.
    #[serde(default)]
    pub windows: Vec<(String, f32, f32, f32, f32)>,
    /// Where the first one stands.
    #[serde(default = "middle")]
    pub stand: f32,
    /// `[x, y]`: the pointer is seen, and there.
    #[serde(default)]
    pub mouse: Option<[f32; 2]>,
    /// `[x, y, zoom]`: the middle of the picture.
    #[serde(default = "whole")]
    pub camera: [f32; 3],
    /// The same for tall films; without it the camera goes along with the figure.
    #[serde(default)]
    pub tall: Option<[f32; 3]>,
    /// Added to the usual settings.
    #[serde(default)]
    pub settings: BTreeMap<String, Value>,
    /// With wings, if the figure has some.
    #[serde(default)]
    pub wings: bool,
    /// What happens before the picture begins, and how long that takes.
    #[serde(default)]
    pub before: Vec<Action>,
    #[serde(default = "one")]
    pub settle: f32,
    /// What happens, counted from the beginning of the picture.
    #[serde(default, rename = "do")]
    pub acts: Vec<Action>,
    #[serde(default)]
    pub line: Vec<Line>,
    /// So long it goes on after the last word.
    #[serde(default = "after")]
    pub after: f32,
    /// At least so long.
    #[serde(default)]
    pub seconds: f32,
}

/// What one of them says.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Line {
    /// The first one of the cast without it.
    #[serde(default)]
    pub who: Option<String>,
    /// In the pieces of the subtitles.
    pub en: Vec<String>,
    pub de: Vec<String>,
    /// How it sounds.
    #[serde(default = "friendly")]
    pub how: String,
    /// The pause before it.
    #[serde(default = "pause")]
    pub wait: f32,
    /// What happens meanwhile, counted from its first word.
    #[serde(default, rename = "do")]
    pub acts: Vec<Action>,
}

const fn middle() -> f32 {
    960.0
}
const fn whole() -> [f32; 3] {
    [960.0, 540.0, 1.0]
}
const fn one() -> f32 {
    1.0
}
const fn after() -> f32 {
    0.6
}
const fn pause() -> f32 {
    0.3
}
fn friendly() -> String {
    "cheerful, friendly".to_owned()
}

/// When a line is said, in seconds of its part.
#[derive(Debug)]
pub struct Spoken<'a> {
    pub line: &'a Line,
    pub sound: PathBuf,
    pub at: f32,
    pub seconds: f32,
}

impl Story {
    pub fn read(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).with_context(|| path.display().to_string())?;
        let story: Self = toml::from_str(&text)?;
        ensure!(!story.cast.is_empty(), "nobody plays");
        for part in &story.part {
            for line in &part.line {
                ensure!(
                    line.en.len() == line.de.len(),
                    "{}: the subtitles need the same pieces in both languages",
                    part.name
                );
                story.role(line)?;
            }
        }
        for name in story.film.keys() {
            story.parts(name)?;
        }
        Ok(story)
    }

    pub fn part(&self, name: &str) -> Result<&Part> {
        let mut parts = self.part.iter();
        parts
            .find(|p| p.name == name)
            .with_context(|| format!("no part called {name}"))
    }

    /// The parts of a film.
    pub fn parts(&self, film: &str) -> Result<Vec<&Part>> {
        let film = self.film.get(film).context("no film of this name")?;
        if film.parts.is_empty() {
            return Ok(self.part.iter().filter(|p| !p.extra).collect());
        }
        film.parts.iter().map(|name| self.part(name)).collect()
    }

    /// Whose line it is, as a place in the cast.
    pub fn role(&self, line: &Line) -> Result<usize> {
        let Some(who) = &line.who else { return Ok(0) };
        let mut cast = self.cast.iter();
        cast.position(|role| role.name == *who)
            .with_context(|| format!("{who} is not in the cast"))
    }
}

impl Part {
    /// Its lines with their sounds in `work`, and how long the part is. A sound
    /// that is not there yet is guessed from the text.
    pub fn timing(&self, work: &Path) -> Result<(Vec<Spoken<'_>>, f32)> {
        let mut now = 0.2;
        let mut lines = Vec::new();
        for (i, line) in self.line.iter().enumerate() {
            let sound = work
                .join("voice")
                .join(format!("{}_{}.wav", self.name, i + 1));
            let seconds = if sound.exists() {
                nudgeling_voice::wav::decode(&std::fs::read(&sound)?)?.duration_secs()
            } else {
                line.en
                    .iter()
                    .map(|t| t.chars().count() as f32)
                    .sum::<f32>()
                    / 14.0
            };
            now += line.wait;
            lines.push(Spoken {
                line,
                sound,
                at: now,
                seconds,
            });
            now += seconds;
        }
        Ok((lines, (now + self.after).max(self.seconds)))
    }
}
