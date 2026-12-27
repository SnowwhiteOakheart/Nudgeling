//! What is written: titles, the words in tall films, subtitles and chapters.

use std::fmt::Write as _;
use std::path::Path;

use anyhow::Result;
use serde_json::json;

use crate::shoot::format;
use crate::story::{Shape, Story};

fn stamp(seconds: f32) -> String {
    let ms = (seconds.max(0.0) * 1000.0).round() as u32;
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        ms / 3_600_000,
        ms / 60_000 % 60,
        ms / 1000 % 60,
        ms % 1000
    )
}

/// The same for ASS, which counts hundredths.
fn short_stamp(seconds: f32) -> String {
    let cs = (seconds.max(0.0) * 100.0).round() as u32;
    format!(
        "{}:{:02}:{:02}.{:02}",
        cs / 360_000,
        cs / 6000 % 60,
        cs / 100 % 60,
        cs % 100
    )
}

/// Pieces of at most this many letters, never within a word.
fn pieces(text: &str, most: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        let fits = out.last().is_some_and(|last| {
            last.chars().count() + word.chars().count() < most
                && !last.ends_with(['.', '!', '?', ','])
        });
        match out.last_mut() {
            Some(last) if fits => {
                last.push(' ');
                last.push_str(word);
            }
            _ => out.push(word.to_owned()),
        }
    }
    out
}

/// Writes the texts of `film` and the list of its parts for ffmpeg into
/// `work/film`, and the music.
pub fn write(story: &Story, film: &str, work: &Path) -> Result<()> {
    let shape = story.film[film].shape;
    let (width, height, ..) = format(shape);
    let folder = work.join("film");
    std::fs::create_dir_all(&folder)?;
    let (title, tall) = ("Segoe UI Semibold,46", "Segoe UI Black,74");
    let mut ass = format!(
        "[Script Info]\nScriptType: v4.00+\nPlayResX: {width}\nPlayResY: {height}\nWrapStyle: 0\nScaledBorderAndShadow: yes\n\n\
         [V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n\
         Style: Title,{title},&H00FFFFFF,&H00FFFFFF,&H3338161D,&H3338161D,0,0,0,0,100,100,0,0,3,16,0,7,46,46,46,1\n\
         Style: Head,Segoe UI Black,66,&H00FFFFFF,&H00FFFFFF,&H0038161D,&H80000000,0,0,0,0,100,100,0,0,1,5,2,5,60,60,0,1\n\
         Style: Words,{tall},&H00FFFFFF,&H00FFFFFF,&H0038161D,&H80000000,0,0,0,0,100,100,0,0,1,7,3,5,70,70,0,1\n\n\
         [Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n"
    );
    let (mut en, mut de) = ("WEBVTT\n\n".to_owned(), "WEBVTT\n\n".to_owned());
    let (mut list, mut chapters) = (String::new(), String::new());
    let mut from = 0.0;
    for part in story.parts(film)? {
        let (lines, seconds) = part.timing(work)?;
        // Whole pictures, as in the file.
        let seconds = (seconds * crate::shoot::FPS).round() / crate::shoot::FPS;
        writeln!(list, "{}", part.name)?;
        if let Some(chapter) = &part.chapter {
            let at = from as u32;
            writeln!(chapters, "{}:{:02} {chapter}", at / 60, at % 60)?;
        }
        if !part.title.is_empty() {
            let (style, effect) = match shape {
                Shape::Wide => ("Title", "{\\fad(250,200)}".to_owned()),
                Shape::Tall => ("Head", "{\\an5\\pos(540,150)\\fad(150,100)}".to_owned()),
            };
            writeln!(
                ass,
                "Dialogue: 0,{},{},{style},,0,0,0,,{effect}{}",
                short_stamp(from + 0.1),
                short_stamp(from + seconds - 0.05),
                part.title
            )?;
        }
        for spoken in &lines {
            let line = spoken.line;
            let letters: usize = line.en.iter().map(|t| t.chars().count()).sum();
            let each = spoken.seconds / letters.max(1) as f32;
            let mut at = from + spoken.at;
            for (said, german) in line.en.iter().zip(&line.de) {
                let end = (said.chars().count() as f32).mul_add(each, at);
                writeln!(en, "{} --> {}\n{said}\n", stamp(at), stamp(end))?;
                writeln!(de, "{} --> {}\n{german}\n", stamp(at), stamp(end))?;
                if shape == Shape::Tall {
                    let mut now = at;
                    // The visitor has a color of its own.
                    let color = if story.role(line)? == 0 {
                        ""
                    } else {
                        "\\c&HFFD9A0&"
                    };
                    let pieces = pieces(said, 20);
                    let count: usize = pieces.iter().map(|p| p.chars().count()).sum();
                    for piece in pieces {
                        let share = piece.chars().count() as f32 / count.max(1) as f32;
                        let next = (end - at).mul_add(share, now);
                        writeln!(
                            ass,
                            "Dialogue: 1,{},{},Words,,0,0,0,,{{\\an5\\pos(540,1590){color}\\fscx88\\fscy88\\t(0,90,\\fscx100\\fscy100)}}{piece}",
                            short_stamp(now),
                            short_stamp(next)
                        )?;
                        now = next;
                    }
                }
                at = end;
            }
        }
        from += seconds;
    }
    for (end, text) in [
        ("ass", &ass),
        ("en.vtt", &en),
        ("de.vtt", &de),
        ("parts.txt", &list),
        ("chapters.txt", &chapters),
    ] {
        std::fs::write(folder.join(format!("{film}.{end}")), text)?;
    }
    crate::sound::music(&folder.join(format!("{film}.music.wav")), from)?;
    println!("{film}: {from:.1} s");
    Ok(())
}

/// Every line with its voice, for `film/studio.ps1`, which lets them be spoken.
pub fn lines(story: &Story, film: Option<&str>) -> Result<String> {
    let parts = match film {
        Some(film) => story.parts(film)?,
        None => story.part.iter().collect(),
    };
    let mut all = Vec::new();
    for part in parts {
        for (i, line) in part.line.iter().enumerate() {
            all.push(
                json!({"file": format!("{}_{}.wav", part.name, i + 1), "text": line.en.join(" "),
                "voice": story.cast[story.role(line)?].voice, "how": line.how}),
            );
        }
    }
    Ok(serde_json::to_string(&all)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_come_in_short_pieces_and_stop_at_marks() {
        assert_eq!(
            pieces(
                "Hi there! I live on your desktop, on top of your windows.",
                20
            ),
            [
                "Hi there!",
                "I live on your",
                "desktop,",
                "on top of your",
                "windows."
            ]
        );
    }

    #[test]
    fn times_are_written_as_the_players_read_them() {
        assert_eq!(stamp(3725.5), "01:02:05.500");
        assert_eq!(short_stamp(65.25), "0:01:05.25");
    }
}
