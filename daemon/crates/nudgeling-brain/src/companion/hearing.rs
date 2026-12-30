//! Understands sentences without a language model by comparing them with
//! examples (`hearing/*.txt`, one line per meaning: `key|example|example`).
//!
//! A sentence and an example are alike if they share words and parts of words;
//! rare ones count more. So "ich bräuchte mal eine kurze Pause" is found
//! although only "ich brauche mal eine Pause" is listed.

use std::collections::HashMap;
use std::sync::LazyLock;

use nudgeling_protocol::Language;

/// From here on a sentence means the same as an example.
const ALIKE: f32 = 0.58;
/// ... and it has to be this much closer than to any other meaning.
const MARGIN: f32 = 0.04;
/// From here on it is worth asking back.
const NEAR: f32 = 0.42;
/// ... about whatever is not further behind the best than this.
const NEXT_TO: f32 = 0.08;
/// Longer sentences are about something else.
const MOST_CHARS: usize = 90;
/// A whole word counts as much as so many of its parts.
const WORD_WEIGHT: f32 = 1.6;

/// In the order of [`Language::ALL`].
const FILES: [&str; Language::ALL.len()] = [
    include_str!("hearing/de.txt"),
    include_str!("hearing/en.txt"),
    include_str!("hearing/fr.txt"),
    include_str!("hearing/es.txt"),
    include_str!("hearing/it.txt"),
    include_str!("hearing/pt.txt"),
    include_str!("hearing/ru.txt"),
    include_str!("hearing/zh.txt"),
    include_str!("hearing/ja.txt"),
    include_str!("hearing/ko.txt"),
];

/// Turn the meaning around if the example does not have them.
#[rustfmt::skip]
const NEGATIONS: &[&str] = &[
    "nicht", "nie", "kein", "keine", "keinen", "not", "never", "don't", "dont", "isn't", "can't",
    "pas", "jamais", "nunca", "jamás", "non", "mai", "não", "не", "никогда",
];

/// Say nothing about what is meant.
#[rustfmt::skip]
const FILLERS: &[&str] = &[
    "mal", "bitte", "eigentlich", "doch", "gerade", "so", "heute", "bisschen", "echt", "total",
    "wirklich", "einfach", "kurz", "halt", "denn", "jetzt", "ganz", "sehr", "boah", "ach", "hey",
    "please", "just", "really", "today", "now", "very", "quite", "little", "bit", "actually",
    "vraiment", "très", "aujourd'hui", "muy", "hoy", "por", "favor", "molto", "oggi", "davvero",
    "muito", "hoje", "очень", "сегодня", "пожалуйста",
];

/// The same where words are not set apart.
const DENSE_FILLERS: &[&str] = &[
    "今天",
    "真的",
    "请",
    "一下",
    "ちょっと",
    "今日は",
    "とても",
    "すごく",
];

/// Shares of the parts of a sentence; the squares add up to 1.
type Parts = HashMap<String, f32>;

struct Known {
    /// How much a part tells, by how few examples have it.
    worth: HashMap<String, f32>,
    /// Of parts no example has.
    most_worth: f32,
    examples: Vec<(&'static str, &'static str, Parts)>,
}

/// All examples of `language` with what they mean.
fn examples(language: Language) -> impl Iterator<Item = (&'static str, &'static str)> {
    FILES[language as usize].lines().flat_map(|line| {
        let mut fields = line.trim().split('|');
        let meaning = fields.next().unwrap_or_default();
        fields.map(move |example| (meaning, example))
    })
}

fn has_no_spaces(c: char) -> bool {
    // Kana and Chinese characters.
    matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}')
}

fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .replace('’', "'")
        .split(|c: char| !(c.is_alphanumeric() || c == '\''))
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Words and parts of words with how often they occur, weighted.
fn parts(text: &str) -> Parts {
    let mut parts = Parts::new();
    let mut add = |part: String, weight: f32| *parts.entry(part).or_default() += weight;
    let mut words = words(text);
    if words.iter().any(|w| !FILLERS.contains(&w.as_str())) {
        words.retain(|w| !FILLERS.contains(&w.as_str()));
    }
    for word in words {
        let dense = word.chars().any(has_no_spaces);
        let mut bare = word.clone();
        for filler in DENSE_FILLERS.iter().filter(|_| dense) {
            bare = bare.replace(filler, "");
        }
        let word = if bare.is_empty() { word } else { bare };
        let size = if dense { 2 } else { 3 };
        let framed: Vec<char> = format!("^{word}$").chars().collect();
        for part in framed.windows(size.min(framed.len())) {
            add(part.iter().collect(), 1.0);
        }
        if !dense {
            add(format!("={word}"), WORD_WEIGHT);
        }
    }
    parts
}

impl Known {
    fn new(language: Language) -> Self {
        let raw: Vec<_> = examples(language)
            .map(|(meaning, example)| (meaning, example, parts(example)))
            .collect();
        let mut found_in: HashMap<String, f32> = HashMap::new();
        for (_, _, parts) in &raw {
            for part in parts.keys() {
                *found_in.entry(part.clone()).or_default() += 1.0;
            }
        }
        #[allow(clippy::cast_precision_loss)]
        let all = raw.len() as f32;
        let mut known = Self {
            worth: found_in
                .into_iter()
                .map(|(part, count)| (part, (1.0 + all / count).ln()))
                .collect(),
            most_worth: (1.0 + all).ln(),
            examples: Vec::new(),
        };
        known.examples = raw
            .into_iter()
            .map(|(meaning, example, parts)| (meaning, example, known.weighed(parts)))
            .collect();
        known
    }

    fn weighed(&self, mut parts: Parts) -> Parts {
        for (part, share) in &mut parts {
            // Seen nowhere it says little about what is meant.
            *share *= self
                .worth
                .get(part)
                .copied()
                .unwrap_or(self.most_worth * 0.45);
        }
        let length = parts.values().map(|s| s * s).sum::<f32>().sqrt();
        if length > 0.0 {
            parts.values_mut().for_each(|share| *share /= length);
        }
        parts
    }

    fn scores(&self, text: &str) -> Vec<(&'static str, f32)> {
        let said = self.weighed(parts(text));
        let turned = |text: &str| words(text).iter().any(|w| NEGATIONS.contains(&w.as_str()));
        let is_turned = turned(text);
        let mut best: HashMap<&'static str, f32> = HashMap::new();
        for (meaning, example, parts) in &self.examples {
            let likeness: f32 = said
                .iter()
                .filter_map(|(part, share)| Some(share * parts.get(part)?))
                .sum();
            let score = best.entry(meaning).or_default();
            if likeness > *score && turned(example) == is_turned {
                *score = likeness;
            }
        }
        best.into_iter().collect()
    }

    fn meaning(&self, text: &str) -> Option<&'static str> {
        clear_winner(self.scores(text), ALIKE, MARGIN)
    }
}

/// The meaning with the best score, if it is at least `least` and `margin`
/// ahead of the next one.
fn clear_winner(
    mut scores: Vec<(&'static str, f32)>,
    least: f32,
    margin: f32,
) -> Option<&'static str> {
    scores.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(b.0)));
    let (meaning, score) = *scores.first()?;
    let next = scores.get(1).map_or(0.0, |(_, score)| *score);
    // Word for word the same is certain, however close the others are.
    (score >= least && (score - next >= margin || score > 0.98 && next < 0.98)).then_some(meaning)
}

/// Everything it understands, the keys in the example files.
pub fn meanings() -> impl Iterator<Item = &'static str> {
    FILES[0].lines().filter_map(|line| line.split('|').next())
}

/// The first example of `meaning`: how somebody would say it.
#[must_use]
pub fn example(meaning: &str, language: Language) -> Option<&'static str> {
    let mut all = examples(language);
    all.find(|(key, _)| *key == meaning)
        .map(|(_, example)| example)
}

/// All meanings with their examples.
pub fn all_examples(language: Language) -> impl Iterator<Item = (&'static str, &'static str)> {
    examples(language)
}

/// What `text` may mean though it is not certain, the likeliest first, each
/// with its first example.
#[must_use]
pub fn near(text: &str, language: Language) -> Vec<(&'static str, &'static str)> {
    if text.chars().count() > MOST_CHARS {
        return Vec::new();
    }
    let mut scores = known(language).scores(text);
    scores.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(b.0)));
    let best = scores.first().map_or(0.0, |(_, score)| *score);
    let least = NEAR.max(best - NEXT_TO);
    scores
        .into_iter()
        .take_while(|(_, score)| *score >= least)
        .filter_map(|(meaning, _)| Some((meaning, example(meaning, language)?)))
        .collect()
}

/// What `text` means, one of the keys in the example files.
#[must_use]
pub fn meaning(text: &str, language: Language) -> Option<&'static str> {
    if text.chars().count() > MOST_CHARS {
        return None;
    }
    known(language).meaning(text)
}

fn known(language: Language) -> &'static Known {
    static KNOWN: [LazyLock<Known>; Language::ALL.len()] = [
        LazyLock::new(|| Known::new(Language::De)),
        LazyLock::new(|| Known::new(Language::En)),
        LazyLock::new(|| Known::new(Language::Fr)),
        LazyLock::new(|| Known::new(Language::Es)),
        LazyLock::new(|| Known::new(Language::It)),
        LazyLock::new(|| Known::new(Language::Pt)),
        LazyLock::new(|| Known::new(Language::Ru)),
        LazyLock::new(|| Known::new(Language::Zh)),
        LazyLock::new(|| Known::new(Language::Ja)),
        LazyLock::new(|| Known::new(Language::Ko)),
    ];
    &KNOWN[language as usize]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn every_language_knows_every_meaning() {
        let keys = |l| examples(l).map(|(m, _)| m).collect::<BTreeSet<_>>();
        for language in Language::ALL {
            assert_eq!(keys(language), keys(Language::De), "{language:?}");
        }
    }

    #[test]
    fn finds_its_own_examples() {
        for language in Language::ALL {
            for (wanted, example) in examples(language) {
                let found = meaning(example, language);
                // The same words may stand for two things, but never for a third.
                assert!(
                    found == Some(wanted) || found.is_none(),
                    "{language:?} {example}: {found:?} instead of {wanted}"
                );
            }
            let missed: Vec<_> = examples(language)
                .filter(|(_, e)| meaning(e, language).is_none())
                .collect();
            assert!(missed.is_empty(), "{language:?} {missed:?}");
        }
    }

    #[test]
    fn understands_what_is_not_listed() {
        for (text, language, wanted) in [
            (
                "Ich bräuchte mal eine kurze Pause",
                Language::De,
                "user_tired",
            ),
            ("Boah, ich bin heute so müde", Language::De, "user_tired"),
            (
                "Mir ist gerade total langweilig!",
                Language::De,
                "user_bored",
            ),
            ("Kannst du mir einen Witz erzählen?", Language::De, "joke"),
            (
                "Erzählst du mir eine kleine Geschichte?",
                Language::De,
                "story",
            ),
            ("Kannst du bitte ein bisschen tanzen", Language::De, "dance"),
            ("Ich bin heute echt traurig", Language::De, "user_sad"),
            ("Setz dich doch mal hin", Language::De, "sit_down"),
            ("Could you tell me a good joke?", Language::En, "joke"),
            ("I'm so tired today", Language::En, "user_tired"),
            ("Je suis vraiment très fatigué", Language::Fr, "user_tired"),
            ("Oggi sono molto stanco", Language::It, "user_tired"),
            ("今天我真的好累", Language::Zh, "user_tired"),
            ("ちょっと疲れたよ", Language::Ja, "user_tired"),
            ("Bleib bitte auf diesem Monitor", Language::De, "stay_here"),
            (
                "Du sollst dich nur auf dem jetzigen Bildschirm bewegen",
                Language::De,
                "stay_here",
            ),
            (
                "Bleib auf dem jetzigen Bildschirm",
                Language::De,
                "stay_here",
            ),
            (
                "Geh nicht auf den anderen Bildschirm",
                Language::De,
                "stay_here",
            ),
            (
                "Du darfst dich wieder überall bewegen",
                Language::De,
                "stay_free",
            ),
            ("Das Meeting ist jetzt vorbei", Language::De, "meeting_over"),
            ("I'm sharing my screen now", Language::En, "stream_on"),
        ] {
            assert_eq!(meaning(text, language), Some(wanted), "{text}");
        }
    }

    #[test]
    fn stays_out_of_everything_else() {
        for text in [
            "Der Zug nach Bern fährt um acht ab",
            "Kannst du mir die Quantenphysik erklären?",
            "Ich bin nicht müde",
            "Du bist nicht blöd",
            "Ich mag den Film nicht",
            "Wie alt ist der Bundeskanzler?",
            "Ich habe heute ein Buch gekauft",
            "Wo ist mein Handy?",
            "Was kostet eigentlich ein neues Fahrrad?",
            "Der Monitor flackert",
            "Das Meeting beginnt um drei",
            "Welche Streams sind gerade beliebt?",
            "",
            "…",
        ] {
            assert_eq!(meaning(text, Language::De), None, "{text}");
        }
    }
}
