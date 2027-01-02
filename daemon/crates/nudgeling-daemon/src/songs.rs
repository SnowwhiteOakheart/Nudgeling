//! Which song is playing, also in a browser on a page like YouTube that shows
//! everything else as well. The system knows what the media keys act on
//! ([`DesktopAdapter::now_playing`]); here it is told apart whether that is a
//! song. Names are never logged, and stored only if the user agreed: then it knows
//! which songs come often and talks about them.

use std::sync::Arc;
use std::time::Duration;

use nudgeling_brain::memory::{SongHeard, SongRemark};
use nudgeling_desktop::{DesktopAdapter, DesktopError, Playing};

use crate::senses::{one_line, title_to_keep};

/// It does not wait longer for a player that hangs.
const PATIENCE: Duration = Duration::from_secs(1);
/// Longest name of a song.
const NAME_CHARS: usize = 80;

/// A song counts once it played for so long; who skips it does not want it.
const COUNTS_AFTER_MS: i64 = 45_000;
/// After a shorter break it is still the same time.
const SAME_WITHIN_MS: i64 = 10 * 60_000;
/// Between two looks there is no more than this.
const LOOKS_WITHIN_MS: i64 = 30_000;
/// So often in a day is often.
const OFTEN: u32 = 3;
/// Then it does not say so again for this many days.
const OFTEN_REST_DAYS: i64 = 7;
/// A favourite was played so often, on so many days.
const FAVOURITE: (u32, u32) = (6, 3);

/// Counts how often a song is played.
#[derive(Debug, Default)]
pub struct Plays {
    /// What plays, for how long already, and when it was heard last (ms).
    heard: Option<(String, i64, i64)>,
    /// The last one that counted, and when it was heard last (ms).
    counted: Option<(String, i64)>,
}

impl Plays {
    /// That song plays now. `true` once for every time it is played.
    pub fn hears(&mut self, now_ms: i64, name: Option<&str>) -> bool {
        let Some(name) = name else {
            return false;
        };
        let ms = match &self.heard {
            Some((same, ms, last)) if same == name && now_ms - last < SAME_WITHIN_MS => {
                ms + (now_ms - last).clamp(0, LOOKS_WITHIN_MS)
            }
            _ => 0,
        };
        self.heard = Some((name.to_owned(), ms, now_ms));
        if let Some((counted, last)) = &mut self.counted
            && counted == name
            && now_ms - *last < SAME_WITHIN_MS
        {
            *last = now_ms;
            return false;
        }
        if ms < COUNTS_AFTER_MS {
            return false;
        }
        self.counted = Some((name.to_owned(), now_ms));
        true
    }
}

/// What there is to say about a song that was just played on `day`.
#[must_use]
pub fn remark(heard: &SongHeard, day: i64) -> Option<SongRemark> {
    if heard.plays >= FAVOURITE.0 && heard.days >= FAVOURITE.1 && heard.asked.is_none() {
        return Some(SongRemark::Favourite);
    }
    let rests = heard.remarked.is_some_and(|at| day - at < OFTEN_REST_DAYS);
    let asked_today = heard.asked == Some(day);
    (heard.today >= OFTEN && !rests && !asked_today).then_some(SongRemark::Often)
}

/// These play nothing but music, parts of their names.
#[rustfmt::skip]
const PLAYERS: &[&str] = &[
    "spotify", "deezer", "tidal", "applemusic", "itunes", "foobar2000", "winamp", "musicbee", "aimp",
    "rhythmbox", "strawberry", "clementine", "elisa", "lollypop", "amberol", "youtubemusic",
    "youtube_music", "zunemusic",
];
/// Words of titles that are no songs, even if there is music in them.
#[rustfmt::skip]
const NO_SONG: &[&str] = &[
    "trailer", "teaser", "tutorial", "gameplay", "walkthrough", "podcast", "episode", "folge", "let s play",
    "lets play", "review", "vlog", "reaction", "reacts", "reagiert", "interview", "doku", "documentary",
    "news", "nachrichten", "how to", "explained", "erklärt", "unboxing", "asmr", "hörbuch", "audiobook",
];
/// Words that only songs have in their titles. In brackets they are not part
/// of the name.
#[rustfmt::skip]
const SONG: &[&str] = &[
    "official video", "official music video", "music video", "official audio", "official hd video",
    "official 4k video", "official lyric video", "official visualizer", "official visualiser", "visualizer",
    "offizielles video", "offizielles musikvideo", "musikvideo", "lyric video", "lyrics", "lyric",
    "songtext", "official mv", "mv", "m v", "clip officiel", "video oficial", "videoclip", "video ufficiale",
    "karaoke", "full album", "remix", "feat", "ft",
];
/// Say nothing about the song either if they stand in brackets.
const DECORATION: &[&str] = &["hd", "hq", "4k", "audio", "video", "official", "remastered"];

/// `text` as words between single spaces, with one at each end.
fn words(text: &str) -> String {
    let plain: String = text
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    let words: Vec<&str> = plain.split_whitespace().collect();
    format!(" {} ", words.join(" "))
}

fn has_any(words: &str, signs: &[&str]) -> bool {
    signs
        .iter()
        .any(|sign| words.contains(&format!(" {sign} ")))
}

/// The channel "Ada - Topic" or "AdaVEVO" belongs to Ada.
fn channel_of_songs(artist: &str) -> Option<&str> {
    [" - Topic", "VEVO", "Vevo"]
        .iter()
        .find_map(|end| artist.strip_suffix(end))
        .map(str::trim_end)
}

/// Whether this is a song. `has_beat`: it hears a steady beat right now.
#[must_use]
pub fn is_song(playing: &Playing, has_beat: bool) -> bool {
    let app = playing.app_id.to_lowercase();
    let is_player = PLAYERS.iter().any(|p| app.contains(p));
    // Pages for music name the album, those for videos do not.
    if !playing.is_video && (is_player || !playing.album.is_empty()) {
        return true;
    }
    if channel_of_songs(&playing.artist).is_some() {
        return true;
    }
    let title = words(&playing.title);
    !has_any(&title, NO_SONG) && (has_beat || has_any(&title, SONG))
}

/// The title without "(Official Video)" and the like.
fn without_decoration(title: &str) -> String {
    let mut rest = title;
    let mut name = String::new();
    while let Some(start) = rest.find(['(', '[', '【']) {
        let (before, bracket) = rest.split_at(start);
        name.push_str(before);
        let Some((end, last)) = bracket
            .char_indices()
            .find(|(_, c)| [')', ']', '】'].contains(c))
        else {
            rest = bracket;
            break;
        };
        let (inside, after) = bracket.split_at(end + last.len_utf8());
        let said = words(inside);
        // "(feat. Bo)" and "(Bo Remix)" tell something.
        let tells = has_any(&said, &["feat", "ft", "remix"]);
        if tells || !(has_any(&said, SONG) || has_any(&said, DECORATION)) {
            name.push_str(inside);
        }
        rest = after;
    }
    name.push_str(rest);
    name
}

/// What it calls the song: "Ada – Regen". `None` if nothing is left of it.
#[must_use]
pub fn name(playing: &Playing) -> Option<String> {
    let title = one_line(&without_decoration(&playing.title), NAME_CHARS)
        .or_else(|| one_line(&playing.title, NAME_CHARS))?;
    let artist = channel_of_songs(&playing.artist).unwrap_or(&playing.artist);
    // Many titles name the artist already; then the channel may be anybody.
    let is_named = [" - ", " – ", " — "]
        .iter()
        .any(|dash| title.contains(dash))
        || words(&title).contains(&words(artist));
    match one_line(artist, NAME_CHARS / 2) {
        Some(artist) if !is_named => Some(format!("{artist} – {title}")),
        _ => Some(title),
    }
}

/// A private window shows it. Browsers should not tell the system about those
/// in the first place.
fn is_private(playing: &Playing, desktop: &dyn DesktopAdapter) -> bool {
    let windows = desktop.get_visible_windows().unwrap_or_default();
    windows
        .iter()
        .any(|w| w.title.contains(&playing.title) && title_to_keep(&w.title, &w.app_id).is_none())
}

/// Asks what plays without holding up anything else. Nothing of private
/// windows.
///
/// # Errors
/// The system took too long.
pub async fn playing(
    desktop: &Arc<dyn DesktopAdapter>,
) -> Result<Option<Playing>, tokio::time::error::Elapsed> {
    let desktop = Arc::clone(desktop);
    let asked = tokio::task::spawn_blocking(move || {
        let playing = desktop.now_playing()?;
        Ok::<_, DesktopError>(playing.filter(|p| !is_private(p, desktop.as_ref())))
    });
    let found = tokio::time::timeout(PATIENCE, asked).await?;
    Ok(found.ok().and_then(Result::ok).flatten())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video(title: &str, artist: &str) -> Playing {
        Playing {
            title: title.into(),
            artist: artist.into(),
            app_id: "MSEdge".into(),
            ..Playing::default()
        }
    }

    #[test]
    fn tells_songs_from_videos() {
        for (title, artist, plain, with_beat) in [
            ("Ada - Regen (Official Video)", "Ada", true, true),
            ("Ada 'Regen' M/V", "Label", true, true),
            ("Regen [Lyrics]", "Lyrics Land", true, true),
            ("Regen", "Ada - Topic", true, true),
            ("Regen", "AdaVEVO", true, true),
            ("Ada - Regen", "Ada", false, true),
            ("Mein Garten im Mai", "Bo", false, true),
            ("Let's Play Inselwelt #12", "Bo", false, false),
            ("Inselwelt - Official Trailer", "Kino", false, false),
            ("Musikvideo Reaction", "Bo", false, false),
        ] {
            let playing = video(title, artist);
            assert_eq!(is_song(&playing, false), plain, "{title}");
            assert_eq!(is_song(&playing, true), with_beat, "{title}");
        }
        let mut playing = video("Regen", "Ada");
        playing.album = "Wetter".into();
        assert!(is_song(&playing, false), "it has an album");
        playing.is_video = true;
        assert!(!is_song(&playing, false));
        let mut playing = video("Regen", "Ada");
        playing.app_id = "Spotify.exe".into();
        assert!(is_song(&playing, false));
    }

    #[test]
    fn counts_every_time_a_song_is_played() {
        let mut plays = Plays::default();
        let mut now = 0;
        let mut plays_for = |name: Option<&str>, seconds: i64| {
            let mut counted = 0;
            for _ in 0..seconds / 10 {
                now += 10_000;
                counted += u32::from(plays.hears(now, name));
            }
            counted
        };
        assert_eq!(plays_for(Some("Regen"), 30), 0, "skipped");
        assert_eq!(plays_for(Some("Wind"), 200), 1);
        assert_eq!(plays_for(None, 120), 0);
        assert_eq!(plays_for(Some("Wind"), 200), 0, "paused");
        assert_eq!(plays_for(Some("Regen"), 200), 1);
        assert_eq!(plays_for(Some("Wind"), 200), 1, "once more");
        plays_for(None, 900);
        assert_eq!(plays_for(Some("Wind"), 30), 0);
        assert_eq!(plays_for(Some("Wind"), 60), 1, "later again");
    }

    #[test]
    fn says_seldom_that_a_song_comes_often() {
        let heard = |today, plays, days| SongHeard {
            name: "Regen".into(),
            today,
            plays,
            days,
            remarked: None,
            asked: None,
        };
        assert_eq!(remark(&heard(2, 2, 1), 40), None);
        let often = heard(3, 3, 1);
        assert_eq!(remark(&often, 40), Some(SongRemark::Often));
        let said = |day| SongHeard {
            remarked: Some(day),
            ..often.clone()
        };
        assert_eq!(remark(&said(34), 40), None);
        assert_eq!(remark(&said(33), 40), Some(SongRemark::Often));
        let much = heard(1, 6, 3);
        assert_eq!(remark(&much, 40), Some(SongRemark::Favourite));
        let asked = SongHeard {
            asked: Some(40),
            ..heard(4, 9, 4)
        };
        assert_eq!(remark(&asked, 40), None);
        assert_eq!(remark(&heard(1, 9, 2), 40), None, "a passing fancy");
    }

    #[test]
    fn names_songs() {
        for (title, artist, wanted) in [
            (
                "Ada - Regen (Official Video) [4K]",
                "AdaVEVO",
                "Ada - Regen",
            ),
            ("Ada - Regen (feat. Bo)", "Ada", "Ada - Regen (feat. Bo)"),
            ("Regen (im Mai)", "Ada - Topic", "Ada – Regen (im Mai)"),
            ("Regen von Ada", "Ada", "Regen von Ada"),
            ("【MV】Regen", "", "Regen"),
            ("Regen (offen", "", "Regen (offen"),
            ("[Lyrics]", "", "Lyrics"),
            ("Regen\n„Kontext“", "", "Regen Kontext"),
        ] {
            assert_eq!(name(&video(title, artist)).as_deref(), Some(wanted));
        }
        let long = name(&video(&"ä".repeat(500), "")).expect("a name");
        assert_eq!(long.chars().count(), NAME_CHARS);
        assert_eq!(name(&video("“”", "Ada")), None);
    }
}
