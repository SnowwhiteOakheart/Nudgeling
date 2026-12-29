//! What it knows about the user: a name, a birthday and a few favourites, told
//! in passing or as the answer to its own question. Only on this computer,
//! shown in the menu and gone on request.

use std::collections::BTreeMap;

use nudgeling_protocol::{Language, UiLanguage};
use serde::{Deserialize, Serialize};

use super::lines::Topic;

/// Longest answer that is kept.
const MOST_CHARS: usize = 40;
const MOST_WORDS: usize = 6;
/// Without an answer it lets the matter rest.
const ASKS_AT_MOST: u8 = 2;

/// Something about the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum About {
    /// What to call them.
    Name,
    /// Day and month. The year is nobody's business.
    Birthday,
    /// Favourite food.
    Food,
    /// Favourite color.
    Color,
    /// Favourite music.
    Music,
    /// Favourite animal.
    Animal,
    /// What they like to do.
    Hobby,
}

impl About {
    /// In the order it asks.
    pub const ALL: [Self; 7] = [
        Self::Name,
        Self::Food,
        Self::Music,
        Self::Birthday,
        Self::Animal,
        Self::Hobby,
        Self::Color,
    ];

    /// How it asks.
    #[must_use]
    pub const fn question(self) -> Topic {
        match self {
            Self::Name => Topic::AskName,
            Self::Birthday => Topic::AskBirthday,
            Self::Food => Topic::AskFood,
            Self::Color => Topic::AskColor,
            Self::Music => Topic::AskMusic,
            Self::Animal => Topic::AskAnimal,
            Self::Hobby => Topic::AskHobby,
        }
    }

    /// How it comes back to it later.
    #[must_use]
    pub const fn recall(self) -> Option<Topic> {
        match self {
            Self::Name | Self::Birthday => None,
            Self::Food => Some(Topic::RecallFood),
            Self::Color => Some(Topic::RecallColor),
            Self::Music => Some(Topic::RecallMusic),
            Self::Animal => Some(Topic::RecallAnimal),
            Self::Hobby => Some(Topic::RecallHobby),
        }
    }

    /// For the menu and the language model.
    #[must_use]
    pub const fn name(self, language: UiLanguage) -> &'static str {
        match self {
            Self::Name => language.pick("Dein Name", "Your name", "你的名字"),
            Self::Birthday => language.pick("Dein Geburtstag", "Your birthday", "你的生日"),
            Self::Food => language.pick("Lieblingsessen", "Favourite food", "最喜欢的食物"),
            Self::Color => language.pick("Lieblingsfarbe", "Favourite colour", "最喜欢的颜色"),
            Self::Music => language.pick("Lieblingsmusik", "Favourite music", "最喜欢的音乐"),
            Self::Animal => language.pick("Lieblingstier", "Favourite animal", "最喜欢的动物"),
            Self::Hobby => language.pick("Hobby", "Hobby", "爱好"),
        }
    }
}

/// All it knows about the user.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    /// In the user's own words.
    known: BTreeMap<About, String>,
    /// Month and day.
    birthday: Option<(u32, u32)>,
    /// It does not ask again.
    declined: Vec<About>,
    /// How often it asked without an answer.
    asked: BTreeMap<About, u8>,
}

/// What it heard about the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Heard {
    /// The user told it.
    Learned(About, String),
    /// The user does not want to say.
    Declined(About),
}

impl Profile {
    /// What to call the user.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        self.get(About::Name)
    }

    /// The user's words about it.
    #[must_use]
    pub fn get(&self, about: About) -> Option<&str> {
        self.known.get(&about).map(String::as_str)
    }

    /// Month and day.
    #[must_use]
    pub const fn birthday(&self) -> Option<(u32, u32)> {
        self.birthday
    }

    /// Everything it knows.
    pub fn iter(&self) -> impl Iterator<Item = (About, &str)> {
        self.known
            .iter()
            .map(|(about, text)| (*about, text.as_str()))
    }

    /// Something it could ask.
    #[must_use]
    pub fn unknown(&self) -> Option<About> {
        About::ALL.into_iter().find(|a| {
            let asked = self.asked.get(a).copied().unwrap_or(0);
            !self.known.contains_key(a) && !self.declined.contains(a) && asked < ASKS_AT_MOST
        })
    }

    /// It asks this now, if there is anything left.
    pub(super) fn ask(&mut self) -> Option<About> {
        let about = self.unknown()?;
        *self.asked.entry(about).or_default() += 1;
        Some(about)
    }

    pub(super) fn hear(&mut self, heard: &Heard) {
        match heard {
            Heard::Learned(about, text) => {
                if *about == About::Birthday {
                    self.birthday = day_and_month(&text.to_lowercase());
                }
                self.known.insert(*about, text.clone());
            }
            Heard::Declined(about) => self.declined.push(*about),
        }
    }

    /// Forgets it and does not ask for it again.
    pub(super) fn forget(&mut self, about: About) -> bool {
        if about == About::Birthday {
            self.birthday = None;
        }
        let known = self.known.remove(&about).is_some();
        if known && !self.declined.contains(&about) {
            self.declined.push(about);
        }
        known
    }
}

/// Listens for something about the user in `text`. `asked`: what it just asked
/// for.
#[must_use]
pub fn listen(text: &str, asked: Option<About>, language: Language) -> Option<Heard> {
    let text = text.trim().replace('’', "'");
    if text.contains(['?', '？']) {
        return None;
    }
    told(&text).or_else(|| answered(&text, asked?, language))
}

/// Told without being asked: "Ich heiße …", "My favourite food is …".
fn told(text: &str) -> Option<Heard> {
    #[rustfmt::skip]
    const TELLS: &[(About, &[&str])] = &[
        (About::Name, &[
            "ich heiße ", "ich heisse ", "mein name ist ", "nenn mich ", "nenne mich ",
            "my name is ", "call me ", "je m'appelle ", "mon nom est ", "appelle-moi ",
            "me llamo ", "mi nombre es ", "llámame ", "mi chiamo ", "il mio nome è ", "chiamami ",
            "meu nome é ", "eu me chamo ", "me chamo ", "me chama de ",
            "меня зовут ", "моё имя ", "зови меня ", "我叫", "我的名字是", "叫我", "私の名前は", "내 이름은 ",
        ]),
        (About::Food, &["mein lieblingsessen ist ", "my favourite food is ", "my favorite food is "]),
        (About::Color, &[
            "meine lieblingsfarbe ist ", "my favourite colour is ", "my favorite color is ",
            "my favourite color is ",
        ]),
        (About::Music, &["meine lieblingsmusik ist ", "my favourite music is ", "my favorite music is "]),
        (About::Animal, &["mein lieblingstier ist ", "my favourite animal is ", "my favorite animal is "]),
        (About::Hobby, &["mein hobby ist ", "my hobby is "]),
    ];
    #[rustfmt::skip]
    const BIRTHDAY: &[&str] = &[
        "ich habe am ", "ich hab am ", "mein geburtstag", "my birthday", "mon anniversaire",
        "mi cumpleaños", "il mio compleanno", "meu aniversário", "мой день рождения",
        "у меня день рождения", "我的生日", "私の誕生日", "내 생일",
    ];
    let lower = text.to_lowercase();
    if BIRTHDAY.iter().any(|b| lower.starts_with(b))
        && BIRTHDAY_WORDS.iter().any(|w| lower.contains(w))
        && let Some((month, day)) = day_and_month(&lower)
    {
        return Some(Heard::Learned(About::Birthday, written(month, day)));
    }
    let (about, rest) = TELLS.iter().find_map(|(about, starts)| {
        let start = starts.iter().find(|s| lower.starts_with(*s))?;
        // Lower case may have another length; count characters.
        let rest: String = text.chars().skip(start.chars().count()).collect();
        Some((*about, rest))
    })?;
    kept(about, &rest).map(|text| Heard::Learned(about, text))
}

const BIRTHDAY_WORDS: &[&str] = &[
    "geburtstag",
    "birthday",
    "anniversaire",
    "cumpleaños",
    "compleanno",
    "aniversário",
    "день рождения",
    "生日",
    "誕生日",
    "생일",
];

/// The answer to its question.
fn answered(text: &str, asked: About, language: Language) -> Option<Heard> {
    #[rustfmt::skip]
    const DECLINES: &[&str] = &[
        "sag ich nicht", "sag ich dir nicht", "will ich nicht", "geheim", "geheimnis", "egal",
        "keine ahnung", "weiß nicht", "weiß ich nicht", "nein", "nö", "nichts",
        "secret", "don't want to", "i don't know", "none of your business", "no", "nothing",
        "je ne sais pas", "non", "rien", "no sé", "no lo sé", "secreto", "nada",
        "non lo so", "segreto", "niente", "não sei", "não", "segredo",
        "не знаю", "не скажу", "секрет", "нет", "不知道", "不告诉你", "秘密", "不要",
        "わからない", "ひみつ", "いや", "몰라", "비밀", "아니", "싫어",
    ];
    // An order for somebody else is no answer.
    #[rustfmt::skip]
    const ORDERS: &[&str] = &[
        "öffne", "starte", "mach", "mache", "schließ", "schließe", "zeig", "zeige", "such", "suche",
        "spiel", "spiele", "sag", "kannst", "stell", "lies", "geh", "komm", "warte", "stopp", "ok", "okay",
        "ja", "open", "start", "close", "show", "search", "play", "tell", "can", "set", "go", "stop", "yes",
        "wait", "ouvre", "abre", "apri", "oui", "sí", "sì", "sim", "да", "открой",
    ];
    #[rustfmt::skip]
    const OPENINGS: &[&str] = &[
        "am liebsten ", "ich mag ", "ich liebe ", "ich esse gerne ", "ich esse gern ",
        "ich höre gerne ", "ich höre gern ", "ich bin der ", "ich bin die ", "ich bin ", "das ist ",
        "i like to ", "i like ", "i love ", "i'm ", "i am ", "it's ", "that's ", "mostly ",
        "j'aime bien ", "j'aime ", "j'adore ", "je suis ", "c'est ", "me gusta ", "me gustan ", "soy ", "es ",
        "mi piace ", "mi piacciono ", "sono ", "è ", "eu gosto de ", "gosto de ", "eu sou ", "sou ", "é ",
        "я люблю ", "люблю ", "я ", "это ", "我喜欢", "我是", "是",
    ];
    let lower = text.to_lowercase();
    let bare = lower.trim_matches(|c: char| !c.is_alphanumeric());
    if DECLINES.contains(&bare) {
        return Some(Heard::Declined(asked));
    }
    if ORDERS
        .iter()
        .any(|o| lower.split_whitespace().next() == Some(o))
    {
        return None;
    }
    if asked == About::Birthday {
        let (month, day) = day_and_month(&lower)?;
        return Some(Heard::Learned(asked, written(month, day)));
    }
    let start = OPENINGS
        .iter()
        .filter(|o| lower.starts_with(*o))
        .map(|o| o.chars().count())
        .max()
        .unwrap_or(0);
    let mut rest: String = text.chars().skip(start).collect();
    let endings: &[&str] = match language {
        Language::Ja => &[
            "が好きです",
            "が好きだよ",
            "が好き",
            "です",
            "だよ",
            "と呼んで",
        ],
        Language::Ko => &[
            "을 좋아해",
            "를 좋아해",
            "이 좋아",
            "가 좋아",
            "입니다",
            "이에요",
            "예요",
            "이야",
        ],
        _ => &[],
    };
    for ending in endings {
        if let Some(shorter) = rest
            .trim_end_matches(['。', '.', '!', '！'])
            .strip_suffix(ending)
        {
            rest = shorter.trim().to_owned();
            break;
        }
    }
    kept(asked, &rest).map(|text| Heard::Learned(asked, text))
}

/// The part of an answer worth keeping; `None` if it is something else.
fn kept(about: About, text: &str) -> Option<String> {
    const ASKS: &[&str] = &[
        "was", "wie", "what", "comment", "cómo", "come", "как", "什么", "何", "뭐",
    ];
    let first = text
        .split([',', ';', '.', '!', '\n', '，', '。', '！', '{', '}'])
        .map(str::trim)
        .find(|part| !part.is_empty())?;
    let mut words: Vec<&str> = first.split_whitespace().collect();
    if about == About::Name {
        // "Ich heiße Kim und bin müde"
        let end = words
            .iter()
            .position(|w| ["und", "and", "et", "y", "e", "и"].contains(&w.to_lowercase().as_str()));
        words.truncate(end.unwrap_or(words.len()));
        if words.len() > 3 {
            return None;
        }
    }
    let kept = words.join(" ");
    let asks = ASKS.iter().any(|a| {
        words.first().is_some_and(|w| w.to_lowercase() == **a)
            || !a.is_ascii() && a.chars().count() <= 2 && kept.contains(*a)
    });
    let fits = !words.is_empty() && words.len() <= MOST_WORDS && kept.chars().count() <= MOST_CHARS;
    if !fits || asks {
        return None;
    }
    if about != About::Name {
        return Some(kept);
    }
    let mut letters = kept.chars();
    let first = letters.next()?;
    Some(first.to_uppercase().chain(letters).collect())
}

fn written(month: u32, day: u32) -> String {
    format!("{day}.{month}.")
}

/// Names of the months in the languages with letters, by their beginnings.
#[rustfmt::skip]
const MONTHS: [&[&str]; 12] = [
    &["jan", "jän", "ene", "gen", "янв"], &["feb", "fév", "fev", "фев"],
    &["mär", "maerz", "mar", "мар"], &["apr", "avr", "abr", "апр"],
    &["mai", "may", "mag", "мая", "май"], &["jun", "juin", "giu", "июн"],
    &["jul", "juil", "lug", "июл"], &["aug", "aoû", "aou", "ago", "авг"],
    &["sep", "set", "сен"], &["okt", "oct", "ott", "out", "окт"],
    &["nov", "ноя"], &["dez", "dec", "déc", "dic", "дек"],
];

/// Month and day in `text` (lower case): "3. März", "March 3rd", "3.3.",
/// "3月3日", "3월 3일".
fn day_and_month(text: &str) -> Option<(u32, u32)> {
    let numbers: Vec<u32> = text
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|n| n.parse().ok())
        .collect();
    let named = text
        .split(|c: char| !c.is_alphabetic())
        .filter(|w| w.chars().count() >= 3)
        .find_map(|w| {
            MONTHS
                .iter()
                .position(|m| m.iter().any(|s| w.starts_with(s)))
        });
    let (month, day) = if text.contains(['月', '월']) {
        (*numbers.first()?, *numbers.get(1)?)
    } else if let Some(month) = named {
        (u32::try_from(month).ok()? + 1, *numbers.first()?)
    } else {
        // Day first, as everywhere but in the USA; "3/25" can only be March.
        match (*numbers.first()?, *numbers.get(1)?) {
            (month, day) if day > 12 => (month, day),
            (day, month) => (month, day),
        }
    };
    // A leap year, for the 29th of February.
    crate::dates::date(2024, month, day).map(|_| (month, day))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn learned(about: About, text: &str) -> Option<Heard> {
        Some(Heard::Learned(about, text.into()))
    }

    #[test]
    fn learns_what_the_user_tells() {
        let hear = |text| listen(text, None, Language::De);
        assert_eq!(hear("Ich heiße Kim."), learned(About::Name, "Kim"));
        assert_eq!(
            hear("Ich heiße kim und bin müde"),
            learned(About::Name, "Kim")
        );
        assert_eq!(
            hear("Mein Lieblingsessen ist Pizza"),
            learned(About::Food, "Pizza")
        );
        assert_eq!(hear("我叫小明"), learned(About::Name, "小明"));
        assert_eq!(hear("Меня зовут Саша"), learned(About::Name, "Саша"));
        for text in [
            "Mein Geburtstag ist am 3. März",
            "My birthday is on March 3rd",
            "我的生日是3月3日",
        ] {
            assert_eq!(hear(text), learned(About::Birthday, "3.3."), "{text}");
        }
        for text in [
            "Wie heiße ich?",
            "Pizza",
            "我叫什么名字",
            "Mein Bruder hat am 3. März Geburtstag",
            "Ich habe am 3. März einen Termin",
            "Ich heiße alle Gäste hier herzlich willkommen",
        ] {
            assert_eq!(hear(text), None, "{text}");
        }
    }

    #[test]
    fn takes_answers_to_its_questions() {
        let hear = |text, asked| listen(text, Some(asked), Language::De);
        assert_eq!(hear("Kim", About::Name), learned(About::Name, "Kim"));
        assert_eq!(
            hear("Ich bin Kim!", About::Name),
            learned(About::Name, "Kim")
        );
        assert_eq!(
            hear("ich mag Spaghetti", About::Food),
            learned(About::Food, "Spaghetti")
        );
        assert_eq!(
            hear("am 24.12.", About::Birthday),
            learned(About::Birthday, "24.12.")
        );
        assert_eq!(
            hear("Sag ich nicht.", About::Food),
            Some(Heard::Declined(About::Food))
        );
        assert_eq!(hear("Warum willst du das wissen?", About::Food), None);
        assert_eq!(
            hear(
                "Das ist eine sehr lange Geschichte und hat nichts damit zu tun",
                About::Food
            ),
            None
        );
        assert_eq!(hear("irgendwann", About::Birthday), None);
        assert_eq!(
            listen("猫が好き", Some(About::Animal), Language::Ja),
            learned(About::Animal, "猫")
        );
    }

    #[test]
    fn forgets_and_does_not_ask_again() {
        let mut profile = Profile::default();
        assert_eq!(profile.unknown(), Some(About::Name));
        profile.hear(&Heard::Learned(About::Name, "Kim".into()));
        profile.hear(&Heard::Learned(About::Birthday, "29.2.".into()));
        assert_eq!(
            (profile.name(), profile.birthday()),
            (Some("Kim"), Some((2, 29)))
        );
        assert_eq!(profile.unknown(), Some(About::Food));
        assert!(profile.forget(About::Name) && profile.forget(About::Birthday));
        assert_eq!((profile.name(), profile.birthday()), (None, None));
        assert_eq!(profile.unknown(), Some(About::Food));
    }

    #[test]
    fn reads_dates() {
        assert_eq!(day_and_month("25/12"), Some((12, 25)));
        assert_eq!(day_and_month("12/25"), Some((12, 25)));
        assert_eq!(day_and_month("le 14 juillet"), Some((7, 14)));
        assert_eq!(day_and_month("3월 9일"), Some((3, 9)));
        assert_eq!(day_and_month("31. februar"), None);
    }
}
