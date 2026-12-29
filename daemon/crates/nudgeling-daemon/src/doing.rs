//! What the figure is doing right now, told to the model with every message:
//! asked which film it watches it must not say that it watches none.

use std::time::Duration;

use nudgeling_protocol::{Activity, Film, PromptLanguage};

use crate::body::{Ability, Move};

/// It still knows what it did last.
const REMEMBERS: Duration = Duration::from_secs(30 * 60);
/// Something it was asked for is taken to go on for so long.
const GOES_ON: Duration = Duration::from_secs(120);

/// Something that takes minutes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Occupation {
    pub(crate) activity: Activity,
    pub(crate) film: Option<Film>,
    /// It is not only on its way there.
    pub(crate) has_begun: bool,
}

/// What it does and did, as far as the daemon knows.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Doing<'a> {
    pub(crate) now: Option<Occupation>,
    /// What is at its hook.
    pub(crate) catch: Option<&'a str>,
    /// What it did before, and how long ago that ended.
    pub(crate) before: Option<(Occupation, Duration)>,
    /// What it was asked to do last, and how long ago.
    pub(crate) asked: Option<(&'static Ability, Duration)>,
    /// How it sits, lies or leans.
    pub(crate) posture: Option<&'static str>,
}

impl Doing<'_> {
    pub(crate) fn note(self, prompts: PromptLanguage) -> Option<String> {
        let mut parts = Vec::new();
        match self.now {
            // The game has a note of its own.
            Some(now) if now.activity == Activity::Cards => return None,
            Some(now) if now.has_begun => {
                let what = during(now, prompts);
                parts.push(match prompts {
                    PromptLanguage::De => format!("Das tust du gerade wirklich: Du {what}."),
                    PromptLanguage::En => format!("This is what you are really doing: you {what}."),
                });
                if let Some(catch) = self.catch {
                    parts.push(match prompts {
                        PromptLanguage::De => format!("An deiner Angel hängt gerade: {catch}."),
                        PromptLanguage::En => format!("On your hook right now: {catch}."),
                    });
                }
            }
            Some(now) => {
                let what = during(now, prompts);
                parts.push(match prompts {
                    PromptLanguage::De => {
                        format!("Du bist auf dem Weg zu deinem Platz. Dort: Du {what}.")
                    }
                    PromptLanguage::En => {
                        format!("You are on the way to your place. There you {what}.")
                    }
                });
            }
            None => {
                if let Some(posture) = self.posture {
                    parts.push(posture.to_owned());
                }
                let asked = self.asked.filter(|(ability, ago)| {
                    *ago < GOES_ON
                        && !matches!(
                            ability.what,
                            // Told elsewhere, over at once or a secret.
                            Move::Pastime(_)
                                | Move::Sit
                                | Move::Lounge(_)
                                | Move::GetDown
                                | Move::Walk(_)
                                | Move::Game(_)
                                | Move::Pose(_)
                        )
                });
                if let Some((ability, _)) = asked {
                    let what = ability.told(prompts);
                    parts.push(match prompts {
                        PromptLanguage::De => {
                            format!("Das hast du eben getan oder tust es noch: du {what}.")
                        }
                        PromptLanguage::En => {
                            format!("You did this just now or are still at it: you {what}.")
                        }
                    });
                }
            }
        }
        let before = self.before.filter(|(what, ago)| {
            *ago < REMEMBERS && what.activity != Activity::Cards && Some(*what) != self.now
        });
        if let Some((what, ago)) = before {
            let what = during(what, prompts);
            let minutes = ago.as_secs() / 60;
            parts.push(match (prompts, minutes) {
                (PromptLanguage::De, 0) => {
                    format!("Bis eben war es so, jetzt nicht mehr: Du {what}.")
                }
                (PromptLanguage::En, 0) => format!("Until just now, but no longer: you {what}."),
                (PromptLanguage::De, m) => {
                    format!("Bis vor {m} min war es so, jetzt nicht mehr: Du {what}.")
                }
                (PromptLanguage::En, m) => {
                    format!("Until {m} min ago, but no longer: you {what}.")
                }
            });
        }
        (!parts.is_empty()).then(|| parts.join(" "))
    }
}

/// "Du …", "you …".
fn during(what: Occupation, prompts: PromptLanguage) -> String {
    match what.activity {
        Activity::Read => prompts.pick(
            "sitzt da und liest in einem Buch",
            "sit there and read a book",
        ),
        Activity::Tea => prompts.pick(
            "sitzt am Tisch und trinkst eine Tasse Tee",
            "sit at your table and drink a cup of tea",
        ),
        Activity::Fish => prompts.pick(
            "sitzt auf einer Fensterkante und angelst",
            "sit on the edge of a window and fish",
        ),
        Activity::Sleep => prompts.pick("liegst in deinem Bett und schläfst", "lie in your bed and sleep"),
        Activity::Work => prompts.pick(
            "arbeitest an deinem kleinen Laptop mit dem Nutzer mit",
            "work along with the user on your small laptop",
        ),
        Activity::Watch => prompts.pick(
            "schaust dem Nutzer mit Popcorn beim Spielen zu",
            "watch the user play a game and have popcorn",
        ),
        Activity::Cards => prompts.pick("spielst Karten", "play cards"),
        Activity::Television => {
            let Some(film) = what.film else {
                return prompts
                    .pick(
                        "machst es dir auf dem Sofa bequem und schaust einen Film im Fernsehen",
                        "make yourself comfortable on the sofa and watch a film on television",
                    )
                    .to_owned();
            };
            let (kind, shown) = (kind(film, prompts), shown(film, prompts));
            return match prompts {
                PromptLanguage::De => format!(
                    "machst es dir auf dem Sofa bequem und schaust im Fernsehen {kind} mit {shown}"
                ),
                PromptLanguage::En => format!(
                    "make yourself comfortable on the sofa and watch {kind} on television, with {shown}"
                ),
            };
        }
    }
    .to_owned()
}

const fn kind(film: Film, prompts: PromptLanguage) -> &'static str {
    match film {
        Film::Space => prompts.pick("einen Weltraumfilm", "a space film"),
        Film::Ocean => prompts.pick("einen Unterwasserfilm", "an underwater film"),
        Film::Western => prompts.pick("einen Western", "a western"),
        Film::Castle => prompts.pick("einen Fantasyfilm", "a fantasy film"),
        Film::Race => prompts.pick("einen Rennfilm", "a racing film"),
        Film::Mystery => prompts.pick("einen Krimi", "a detective film"),
        Film::Anime => prompts.pick("einen Anime", "an anime"),
        Film::Nature => prompts.pick("einen Naturfilm", "a nature film"),
        Film::Cartoon => prompts.pick("einen Zeichentrickfilm", "a cartoon"),
    }
}

/// What the stage shows in this film.
pub(crate) const fn shown(film: Film, prompts: PromptLanguage) -> &'static str {
    match film {
        Film::Space => prompts.pick(
            "einer kleinen Rakete, die an Sternen und einem Planeten mit Ringen vorbeifliegt",
            "a small rocket that flies past stars and a planet with rings",
        ),
        Film::Ocean => prompts.pick(
            "bunten Fischen, Luftblasen und einem großen Wal unter Wasser",
            "colorful fish, bubbles and a big whale under water",
        ),
        Film::Western => prompts.pick(
            "jemandem, der auf einem Pferd durch die Wüste in die Abendsonne galoppiert",
            "somebody who gallops on a horse through the desert into the evening sun",
        ),
        Film::Castle => prompts.pick(
            "einer Burg bei Nacht, über der ein grüner Drache kreist und Feuer speit",
            "a castle at night and a green dragon that circles above it and breathes fire",
        ),
        Film::Race => prompts.pick("einem spannenden Autorennen", "an exciting car race"),
        Film::Anime => prompts.pick(
            "einer Zugfahrt durch Kirschblüten",
            "a train ride through cherry blossoms",
        ),
        Film::Nature => prompts.pick(
            "Polarlichtern am Bergsee",
            "the northern lights above a mountain lake",
        ),
        Film::Cartoon => prompts.pick(
            "zwei Tieren auf der Jagd nach einem Ball",
            "two animals chasing a ball",
        ),
        Film::Mystery => prompts.pick(
            "jemandem mit Hut und Taschenlampe, der nachts in einer dunklen Straße Spuren sucht",
            "somebody with a hat and a torch who looks for clues in a dark street at night",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::ability;

    const FILM: Occupation = Occupation {
        activity: Activity::Television,
        film: Some(Film::Western),
        has_begun: true,
    };

    #[test]
    fn names_the_film_and_what_is_at_the_hook() {
        let doing = Doing {
            now: Some(FILM),
            ..Doing::default()
        };
        let note = doing.note(PromptLanguage::De).expect("a note");
        assert!(
            note.contains("Sofa") && note.contains("einen Western"),
            "{note}"
        );
        assert!(
            doing
                .note(PromptLanguage::En)
                .expect("a note")
                .contains("a western")
        );
        let fishes = Doing {
            now: Some(Occupation {
                activity: Activity::Fish,
                film: None,
                has_begun: true,
            }),
            catch: Some("ein alter Stiefel"),
            before: Some((FILM, Duration::from_secs(190))),
            ..Doing::default()
        };
        let note = fishes.note(PromptLanguage::De).expect("a note");
        assert!(
            note.contains("angelst") && note.contains("ein alter Stiefel"),
            "{note}"
        );
        assert!(
            note.contains("Bis vor 3 min") && note.contains("Western"),
            "{note}"
        );
    }

    #[test]
    fn says_nothing_it_does_not_know_and_forgets() {
        assert_eq!(Doing::default().note(PromptLanguage::De), None);
        let before = |s| Doing {
            before: Some((FILM, Duration::from_secs(s))),
            ..Doing::default()
        };
        assert!(before(20).note(PromptLanguage::En).is_some());
        assert_eq!(before(3600).note(PromptLanguage::En), None);
        let asked = |name, s| Doing {
            asked: ability(name).map(|a| (a, Duration::from_secs(s))),
            ..Doing::default()
        };
        let note = asked("chase_firefly", 5)
            .note(PromptLanguage::De)
            .expect("a note");
        assert!(note.contains("Glühwürmchen"), "{note}");
        assert_eq!(asked("chase_firefly", 500).note(PromptLanguage::De), None);
        assert_eq!(
            asked("play_charades", 5).note(PromptLanguage::De),
            None,
            "a secret"
        );
    }
}
