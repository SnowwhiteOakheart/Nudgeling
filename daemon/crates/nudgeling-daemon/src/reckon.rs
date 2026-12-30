//! Works out sums, converts units and counts days without a language model, in
//! German and English. Exact where a model would guess.
//!
//! It only answers if it understands the whole question; anything else is left
//! to the others.

use jiff::civil::{Date, Weekday};
use nudgeling_brain::dates;
use nudgeling_protocol::{PromptLanguage, UiLanguage};

use crate::datebook;
use crate::guessing::number_word;

/// Longer questions are about something else.
const MOST_CHARS: usize = 120;
/// Brackets in brackets; deeper ones are no sum of a person.
const DEEPEST: usize = 20;
/// From here on a number is no longer exact.
const LARGEST: f64 = 1e15;

/// The answer to `text`, if it is a sum, a conversion or a count of days.
pub(crate) fn answer(text: &str, language: PromptLanguage, today: Date) -> Option<String> {
    if text.chars().count() > MOST_CHARS {
        return None;
    }
    let lower = text.to_lowercase();
    let lower = lower.trim().trim_end_matches(['?', '!', '.', '=', ' ']);
    sum(lower, language)
        .or_else(|| conversion(lower, language))
        .or_else(|| days_until(lower, language, today))
        .or_else(|| day_of_week(lower, language, today))
}

// --- numbers ---

fn of<T>(language: PromptLanguage, german: T, english: T) -> T {
    match language {
        PromptLanguage::De => german,
        PromptLanguage::En => english,
    }
}

/// "1.234,5" in German, "1,234.5" in English.
fn number(word: &str, language: PromptLanguage) -> Option<f64> {
    if !word.starts_with(|c: char| c.is_ascii_digit()) {
        return number_word(word).map(f64::from);
    }
    let (group, point) = of(language, ('.', ','), (',', '.'));
    let (whole, part) = match word.split_once(point) {
        Some((whole, part)) => (whole, Some(part)),
        None => (word, None),
    };
    let mut groups = whole.split(group);
    let first = groups.next()?;
    let rest: Vec<&str> = groups.collect();
    let is_digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
    let is_grouped = rest.iter().all(|g| g.len() == 3 && is_digits(g));
    let digits = if is_grouped && is_digits(first) && (rest.is_empty() || first.len() <= 3) {
        let part = part.unwrap_or("0");
        is_digits(part).then(|| format!("{first}{}.{part}", rest.concat()))?
    } else if part.is_none() && rest.len() == 1 && is_digits(first) && is_digits(rest[0]) {
        // "3.5" from somebody who writes the other way round.
        format!("{first}.{}", rest[0])
    } else {
        return None;
    };
    digits.parse().ok()
}

/// As people write it, with whether it had to be rounded.
#[allow(clippy::cast_possible_truncation, clippy::float_cmp)]
fn written(value: f64, language: PromptLanguage) -> Option<(String, bool)> {
    if !value.is_finite() || value.abs() >= LARGEST {
        return None;
    }
    // Small numbers keep more places: 0.00062 miles.
    let places: usize = match value.abs() {
        v if v >= 100.0 || v == 0.0 => 2,
        v if v >= 0.1 => 4,
        _ => 8,
    };
    let mut text = format!("{value:.places$}");
    if text.contains('.') {
        text.truncate(text.trim_end_matches('0').trim_end_matches('.').len());
    }
    if text == "-0" || text.is_empty() {
        text = "0".into();
    }
    let shown: f64 = text.parse().ok()?;
    // What a computer cannot write exactly either does not count as rounded.
    let is_rounded = (shown - value).abs() > value.abs().max(1.0) * 1e-12;
    let (group, point) = of(language, ('.', ','), (',', '.'));
    let (whole, part) = text.split_once('.').unwrap_or((&text, ""));
    let (sign, whole) = whole.strip_prefix('-').map_or(("", whole), |w| ("-", w));
    let mut grouped = String::new();
    for (i, digit) in whole.chars().enumerate() {
        if i > 0 && whole.len() > 4 && (whole.len() - i).is_multiple_of(3) {
            grouped.push(group);
        }
        grouped.push(digit);
    }
    let tail = if part.is_empty() {
        String::new()
    } else {
        format!("{point}{part}")
    };
    Some((format!("{sign}{grouped}{tail}"), is_rounded))
}

// --- sums ---

#[derive(Debug, Clone, Copy, PartialEq)]
enum Sign {
    Number(f64),
    Plus,
    Minus,
    Times,
    Over,
    Power,
    Percent,
    Of,
    Root,
    Open,
    Close,
}

/// What stands before a sum.
#[rustfmt::skip]
const ASKS: &[&str] = &[
    "wie viel ist", "wieviel ist", "wie viel sind", "wieviel sind", "wie viel macht", "wieviel macht",
    "was ist", "was sind", "was macht", "was ergibt", "rechne mal", "rechne", "berechne", "was gibt",
    "how much is", "how much are", "what is", "what's", "what are", "whats", "calculate", "compute",
    "work out",
];

/// `text` without the first of `starts` that fits.
fn without_start<'a>(text: &'a str, starts: &[&str]) -> &'a str {
    let rest = starts.iter().find_map(|start| {
        let rest = text.strip_prefix(start)?;
        (rest.is_empty() || rest.starts_with([' ', ':'])).then_some(rest)
    });
    rest.unwrap_or(text).trim_start_matches([' ', ':'])
}

fn signs(text: &str, language: PromptLanguage) -> Option<Vec<Sign>> {
    let mut spaced = String::new();
    let mut before = ' ';
    let mut letters = text.chars().peekable();
    while let Some(c) = letters.next() {
        let next = letters.peek().copied().unwrap_or(' ');
        // "3x4"
        let is_times = c == 'x'
            && (before.is_ascii_digit() || before == ' ')
            && (next.is_ascii_digit() || next == ' ');
        if is_times || "+*/^%()×÷−–·√-".contains(c) {
            spaced.extend([' ', if is_times { '*' } else { c }, ' ']);
        } else {
            spaced.push(c);
        }
        before = c;
    }
    let mut signs = Vec::new();
    let mut words = spaced.split_whitespace().peekable();
    while let Some(word) = words.next() {
        let sign = match word {
            "+" | "plus" | "und" | "and" => Sign::Plus,
            "-" | "−" | "–" | "minus" | "weniger" => Sign::Minus,
            "*" | "×" | "·" | "mal" | "times" => Sign::Times,
            "/" | "÷" | ":" | "durch" => Sign::Over,
            "geteilt" => {
                words.next_if_eq(&"durch")?;
                Sign::Over
            }
            "divided" => {
                words.next_if_eq(&"by")?;
                Sign::Over
            }
            "multiplied" => {
                words.next_if_eq(&"by")?;
                Sign::Times
            }
            "^" | "hoch" => Sign::Power,
            "%" | "prozent" | "percent" => Sign::Percent,
            "von" | "of" => Sign::Of,
            "√" => Sign::Root,
            "quadratwurzel" | "wurzel" => {
                words.next_if(|w| matches!(*w, "aus" | "von"))?;
                Sign::Root
            }
            "square" => {
                words.next_if_eq(&"root")?;
                words.next_if_eq(&"of")?;
                Sign::Root
            }
            "die" | "the"
                if matches!(words.peek(), Some(&("wurzel" | "quadratwurzel" | "square"))) =>
            {
                continue;
            }
            "(" => Sign::Open,
            ")" => Sign::Close,
            word => Sign::Number(number(word, language)?),
        };
        signs.push(sign);
    }
    Some(signs)
}

#[derive(Debug, Clone, Copy)]
struct Value {
    is: f64,
    is_percent: bool,
}

impl Value {
    const fn plain(is: f64) -> Self {
        Self {
            is,
            is_percent: false,
        }
    }

    fn share(self) -> f64 {
        if self.is_percent {
            self.is / 100.0
        } else {
            self.is
        }
    }
}

/// Reads a sum from left to right, times before plus.
struct Reader<'a> {
    signs: &'a [Sign],
    at: usize,
    depth: usize,
}

impl Reader<'_> {
    fn take(&mut self, wanted: Sign) -> bool {
        let is_there = self.signs.get(self.at) == Some(&wanted);
        self.at += usize::from(is_there);
        is_there
    }

    fn sum(&mut self) -> Option<Value> {
        let mut left = self.product()?;
        loop {
            let sign = if self.take(Sign::Plus) {
                1.0
            } else if self.take(Sign::Minus) {
                -1.0
            } else {
                return Some(left);
            };
            let right = self.product()?;
            // "80 plus 15 %" is 15 % of the 80 more.
            let more = if right.is_percent && !left.is_percent {
                left.is * right.share()
            } else {
                right.is
            };
            left = Value {
                is: left.is + sign * more,
                is_percent: left.is_percent && right.is_percent,
            };
        }
    }

    fn product(&mut self) -> Option<Value> {
        let mut left = self.power()?;
        loop {
            if self.take(Sign::Times) || (left.is_percent && self.take(Sign::Of)) {
                left = Value::plain(left.share() * self.power()?.share());
            } else if self.take(Sign::Over) {
                left = Value::plain(left.share() / self.power()?.share());
            } else {
                return Some(left);
            }
        }
    }

    fn power(&mut self) -> Option<Value> {
        self.depth += 1;
        if self.depth > DEEPEST {
            return None;
        }
        let value = if self.take(Sign::Minus) {
            let value = self.power()?;
            Value {
                is: -value.is,
                ..value
            }
        } else {
            let base = self.single()?;
            if self.take(Sign::Power) {
                Value::plain(base.share().powf(self.power()?.share()))
            } else {
                base
            }
        };
        self.depth -= 1;
        Some(value)
    }

    fn single(&mut self) -> Option<Value> {
        let value = match self.signs.get(self.at)? {
            Sign::Number(number) => {
                self.at += 1;
                *number
            }
            Sign::Root => {
                self.at += 1;
                self.depth += 1;
                if self.depth > DEEPEST {
                    return None;
                }
                let root = self.single()?.share().sqrt();
                self.depth -= 1;
                root
            }
            Sign::Open => {
                self.at += 1;
                let inner = self.sum()?;
                if !self.take(Sign::Close) {
                    return None;
                }
                inner.share()
            }
            _ => return None,
        };
        Some(Value {
            is: value,
            is_percent: self.take(Sign::Percent),
        })
    }
}

fn sum(text: &str, language: PromptLanguage) -> Option<String> {
    let signs = signs(without_start(text, ASKS), language)?;
    let is_sum = signs.iter().any(|sign| {
        !matches!(
            sign,
            Sign::Number(_) | Sign::Percent | Sign::Open | Sign::Close
        )
    });
    if !is_sum {
        return None;
    }
    let mut reader = Reader {
        signs: &signs,
        at: 0,
        depth: 0,
    };
    let value = reader.sum()?;
    if reader.at < signs.len() {
        return None;
    }
    if !value.is.is_finite() {
        return Some(
            language
                .pick(
                    "Da kommt keine Zahl heraus. Durch null teilen geht zum Beispiel nicht.",
                    "There is no number for that. You cannot divide by zero, for example.",
                )
                .into(),
        );
    }
    let Some((shown, is_rounded)) = written(value.share(), language) else {
        return Some(
            language
                .pick(
                    "Puh, die Zahl ist mir zu groß.",
                    "Phew, that number is too big for me.",
                )
                .into(),
        );
    };
    Some(match (language, is_rounded) {
        (PromptLanguage::De, false) => format!("Das macht {shown}."),
        (PromptLanguage::De, true) => format!("Das macht ungefähr {shown}."),
        (PromptLanguage::En, false) => format!("That makes {shown}."),
        (PromptLanguage::En, true) => format!("That makes about {shown}."),
    })
}

// --- units ---

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Length,
    Weight,
    Volume,
    Time,
    Speed,
    Data,
    Warmth,
}

struct Unit {
    kind: Kind,
    /// In metres, grams, litres, seconds, metres a second or bytes.
    size: f64,
    german: &'static str,
    english: &'static str,
    names: &'static [&'static str],
}

const fn unit(
    kind: Kind,
    size: f64,
    german: &'static str,
    english: &'static str,
    names: &'static [&'static str],
) -> Unit {
    Unit {
        kind,
        size,
        german,
        english,
        names,
    }
}

#[rustfmt::skip]
const UNITS: &[Unit] = &[
    unit(Kind::Length, 0.001, "Millimeter", "millimetres", &["mm", "millimeter", "millimetern", "millimeters", "millimetre", "millimetres"]),
    unit(Kind::Length, 0.01, "Zentimeter", "centimetres", &["cm", "zentimeter", "zentimetern", "centimeter", "centimeters", "centimetre", "centimetres"]),
    unit(Kind::Length, 1.0, "Meter", "metres", &["m", "meter", "metern", "meters", "metre", "metres"]),
    unit(Kind::Length, 1000.0, "Kilometer", "kilometres", &["km", "kilometer", "kilometern", "kilometers", "kilometre", "kilometres"]),
    unit(Kind::Length, 0.0254, "Zoll", "inches", &["zoll", "inch", "inches"]),
    unit(Kind::Length, 0.3048, "Fuß", "feet", &["fuß", "fuss", "foot", "feet", "ft"]),
    unit(Kind::Length, 0.9144, "Yards", "yards", &["yard", "yards"]),
    unit(Kind::Length, 1609.344, "Meilen", "miles", &["meile", "meilen", "mile", "miles"]),
    unit(Kind::Weight, 1.0, "Gramm", "grams", &["g", "gramm", "gram", "grams"]),
    unit(Kind::Weight, 1000.0, "Kilogramm", "kilograms", &["kg", "kilo", "kilos", "kilogramm", "kilogram", "kilograms"]),
    unit(Kind::Weight, 1_000_000.0, "Tonnen", "tonnes", &["tonne", "tonnen", "tonnes"]),
    unit(Kind::Weight, 28.349_523_125, "Unzen", "ounces", &["unze", "unzen", "ounce", "ounces", "oz"]),
    unit(Kind::Weight, 453.592_37, "englische Pfund", "pounds", &["lb", "lbs", "pound", "pounds", "pfund"]),
    unit(Kind::Volume, 0.001, "Milliliter", "millilitres", &["ml", "milliliter", "millilitern", "milliliters", "millilitre", "millilitres"]),
    unit(Kind::Volume, 0.01, "Zentiliter", "centilitres", &["cl", "zentiliter", "centiliter", "centilitres"]),
    unit(Kind::Volume, 1.0, "Liter", "litres", &["l", "liter", "litern", "liters", "litre", "litres"]),
    unit(Kind::Volume, 3.785_411_784, "US-Gallonen", "US gallons", &["gallone", "gallonen", "gallon", "gallons"]),
    unit(Kind::Volume, 0.236_588_236_5, "US-Tassen", "US cups", &["cup", "cups"]),
    unit(Kind::Time, 1.0, "Sekunden", "seconds", &["sekunde", "sekunden", "second", "seconds"]),
    unit(Kind::Time, 60.0, "Minuten", "minutes", &["minute", "minuten", "minutes"]),
    unit(Kind::Time, 3600.0, "Stunden", "hours", &["stunde", "stunden", "hour", "hours"]),
    unit(Kind::Time, 86400.0, "Tage", "days", &["tag", "tage", "tagen", "day", "days"]),
    unit(Kind::Time, 604_800.0, "Wochen", "weeks", &["woche", "wochen", "week", "weeks"]),
    unit(Kind::Speed, 1.0 / 3.6, "Kilometer pro Stunde", "kilometres an hour", &["km/h", "kmh", "stundenkilometer", "kph"]),
    unit(Kind::Speed, 0.447_04, "Meilen pro Stunde", "miles an hour", &["mph"]),
    unit(Kind::Speed, 1.0, "Meter pro Sekunde", "metres a second", &["m/s"]),
    unit(Kind::Data, 1e3, "Kilobyte", "kilobytes", &["kb", "kilobyte", "kilobytes"]),
    unit(Kind::Data, 1e6, "Megabyte", "megabytes", &["mb", "megabyte", "megabytes"]),
    unit(Kind::Data, 1e9, "Gigabyte", "gigabytes", &["gb", "gigabyte", "gigabytes"]),
    unit(Kind::Data, 1e12, "Terabyte", "terabytes", &["tb", "terabyte", "terabytes"]),
    unit(Kind::Warmth, 0.0, "Grad Celsius", "degrees Celsius", &["c", "celsius"]),
    unit(Kind::Warmth, 1.0, "Grad Fahrenheit", "degrees Fahrenheit", &["f", "fahrenheit"]),
];

/// All else that may stand in such a question.
#[rustfmt::skip]
const AROUND: &[&str] = &[
    "wie", "viel", "viele", "wieviel", "wieviele", "sind", "ist", "was", "in", "rechne", "mal", "bitte",
    "um", "nach", "macht", "hat", "haben", "das", "entspricht", "entsprechen", "umgerechnet", "grad",
    "how", "much", "many", "are", "is", "what", "what's", "there", "to", "convert", "degrees", "degree",
    "does", "do", "have", "has", "make", "please",
];

fn unit_of(word: &str) -> Option<&'static Unit> {
    UNITS.iter().find(|unit| unit.names.contains(&word))
}

fn conversion(text: &str, language: PromptLanguage) -> Option<String> {
    let text = text.replace('°', " ").replace("minus ", "-");
    let mut amount: Option<f64> = None;
    // The unit right after the number, and the other one.
    let (mut from, mut to): (Option<&Unit>, Option<&Unit>) = (None, None);
    let mut follows_number = false;
    for word in text.split_whitespace() {
        let word = word.trim_matches([',', '?', ':']);
        let digits = word.trim_end_matches(|c: char| c.is_alphabetic() || c == '/');
        let has_digits = digits.ends_with(|c: char| c.is_ascii_digit());
        let (digits, rest) = if has_digits {
            word.split_at(digits.len())
        } else {
            ("", word)
        };
        // "Eine Meile": the article counts.
        let is_one = matches!(
            rest,
            "ein" | "eine" | "einem" | "einer" | "a" | "an" | "one"
        );
        let count = if has_digits {
            let (minus, digits) = digits
                .strip_prefix('-')
                .map_or((1.0, digits), |digits| (-1.0, digits));
            Some(minus * number(digits, language)?)
        } else if is_one {
            Some(1.0)
        } else {
            number(rest, language)
        };
        if let Some(count) = count {
            if amount.replace(count).is_some() {
                return None;
            }
            follows_number = true;
            if !has_digits || rest.is_empty() {
                continue;
            }
        }
        if let Some(unit) = unit_of(rest) {
            let place = if follows_number { &mut from } else { &mut to };
            if place.replace(unit).is_some() {
                return None;
            }
            follows_number = false;
        } else if !AROUND.contains(&rest) {
            return None;
        }
    }
    let (amount, from, to) = (amount?, from?, to?);
    if from.kind != to.kind {
        return None;
    }
    let is = if from.kind == Kind::Warmth {
        match (from.size > 0.0, to.size > 0.0) {
            (false, true) => amount * 1.8 + 32.0,
            (true, false) => (amount - 32.0) / 1.8,
            _ => amount,
        }
    } else {
        amount * from.size / to.size
    };
    let (amount, _) = written(amount, language)?;
    // Nobody wants to know a mile to the tenth of a millimetre.
    let (is, is_rounded) = written(is, language)?;
    let about = match (language, is_rounded) {
        (_, false) => "",
        (PromptLanguage::De, true) => "ungefähr ",
        (PromptLanguage::En, true) => "about ",
    };
    Some(match language {
        PromptLanguage::De => format!("{amount} {} sind {about}{is} {}.", from.german, to.german),
        PromptLanguage::En => format!("{amount} {} are {about}{is} {}.", from.english, to.english),
    })
}

// --- days ---

/// Easter Sunday, after Gauss, Meeus and others.
fn easter(year: i16) -> Option<Date> {
    let y = i32::from(year);
    let a = y % 19;
    let (b, c) = (y / 100, y % 100);
    let g = (8 * b + 13) / 25;
    let h = (19 * a + b - b / 4 - g + 15) % 30;
    let l = (32 + 2 * (b % 4) + 2 * (c / 4) - h - c % 4) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let n = h + l - 7 * m + 114;
    dates::date(
        y,
        u32::try_from(n / 31).ok()?,
        u32::try_from(n % 31 + 1).ok()?,
    )
}

/// The day that is called so, today or the next time.
fn feast(name: &str, language: PromptLanguage, today: Date) -> Option<Date> {
    let next = |of: &dyn Fn(i16) -> Option<Date>| {
        let this = of(today.year())?;
        if this < today {
            of(today.year() + 1)
        } else {
            Some(this)
        }
    };
    let on = |month: u32, day: u32| next(&|year| dates::date(year.into(), month, day));
    match name {
        // In Germany the evening before is what everybody waits for.
        "weihnachten" | "heiligabend" | "heilig abend" => on(12, 24),
        "christmas" | "xmas" | "christmas day" => on(12, of(language, 24, 25)),
        "christmas eve" => on(12, 24),
        "silvester" | "new year's eve" | "new years eve" => on(12, 31),
        "neujahr" | "neues jahr" | "neuen jahr" | "new year" | "new year's" | "new year's day" => {
            on(1, 1)
        }
        "nikolaus" => on(12, 6),
        "halloween" => on(10, 31),
        "valentinstag" | "valentine's day" | "valentines day" => on(2, 14),
        "ostern" | "ostersonntag" | "easter" | "easter sunday" => next(&easter),
        "wochenende" | "weekend" => {
            let days = i64::from(Weekday::Saturday.since(today.weekday()));
            today.checked_add(jiff::Span::new().days(days)).ok()
        }
        _ => None,
    }
}

/// "zum 24.12.", "Freitag", "Weihnachten".
fn some_day(name: &str, language: PromptLanguage, today: Date) -> Option<Date> {
    #[rustfmt::skip]
    const LITTLE: &[&str] = &[
        "zum ", "zu ", "zur ", "nächsten ", "nächster ", "am ", "dem ", "der ", "den ", "the ", "on ", "next ",
    ];
    let mut name = name.trim();
    while let Some(rest) = LITTLE.iter().find_map(|little| name.strip_prefix(little)) {
        name = rest.trim_start();
    }
    if let Some(day) = feast(name, language, today) {
        return Some(day);
    }
    if let Ok(day) = name.parse::<Date>() {
        return Some(day);
    }
    // "1. Mai 2027": the calendar only takes the day and the month.
    if let Some((rest, year)) = name.rsplit_once(' ')
        && let Some(year) = year
            .parse::<i16>()
            .ok()
            .filter(|year| (1000..=9999).contains(year))
        && let Some(day) = some_day(rest, language, today)
    {
        return Date::new(year, day.month(), day.day()).ok();
    }
    let words = crate::reflexes::words(name);
    // "24.12." counts as a day of the year only after such a word.
    let led: Vec<&str> = std::iter::once("am").chain(words).collect();
    let (day, used) = datebook::day(&led, today)?;
    // Whatever else there is would be ignored.
    (used.end == led.len() && used.start <= 1).then_some(day)
}

fn shown(day: Date, language: PromptLanguage) -> String {
    let weekday = dates::weekday_name(day.weekday(), of(language, UiLanguage::De, UiLanguage::En));
    match language {
        PromptLanguage::De => format!(
            "{weekday}, der {}.{}.{}",
            day.day(),
            day.month(),
            day.year()
        ),
        PromptLanguage::En => format!("{weekday}, {}", day.strftime("%-d %B %Y")),
    }
}

fn days_until(text: &str, language: PromptLanguage, today: Date) -> Option<String> {
    #[rustfmt::skip]
    const STARTS: &[&str] = &[
        "wie viele tage sind es noch bis", "wie viele tage sind es bis", "wie viele tage sind es noch",
        "wie viele tage noch bis", "wie viele tage bis", "wieviele tage sind es noch bis",
        "wieviele tage noch bis", "wieviele tage bis", "wie viel tage bis", "wie lange ist es noch bis",
        "wie lange ist es bis", "wie lange noch bis", "wie lange dauert es noch bis", "wie lange bis",
        "how many days are there until", "how many days is it until", "how many days until",
        "how many days till", "how many days are left until", "how many days to", "how long until",
        "how long is it until", "how long till",
    ];
    let start = STARTS.iter().find(|start| text.starts_with(**start))?;
    let rest = text[start.len()..].trim();
    let rest = rest.strip_prefix("bis ").unwrap_or(rest);
    let day = some_day(rest, language, today)?;
    let days = dates::days_since(day, today);
    let when = shown(day, language);
    Some(match (language, days) {
        (PromptLanguage::De, 0) => "Das ist heute!".into(),
        (PromptLanguage::En, 0) => "That is today!".into(),
        (PromptLanguage::De, 1) => "Nur noch einmal schlafen, das ist morgen!".into(),
        (PromptLanguage::En, 1) => "Just one more sleep, it is tomorrow!".into(),
        (PromptLanguage::De, 2..) => format!("Noch {days} Tage. Das ist {when}."),
        (PromptLanguage::En, 2..) => format!("{days} more days. It is {when}."),
        (PromptLanguage::De, _) => format!("Das ist schon vorbei, seit {} Tagen.", -days),
        (PromptLanguage::En, _) => format!("That is over already, for {} days.", -days),
    })
}

fn day_of_week(text: &str, language: PromptLanguage, today: Date) -> Option<String> {
    #[rustfmt::skip]
    const STARTS: &[&str] = &[
        "welcher wochentag ist", "welcher wochentag war", "was für ein wochentag ist",
        "was für ein wochentag war", "auf welchen wochentag fällt", "auf welchen tag fällt",
        "wann ist", "what day of the week is", "what day of the week was", "what weekday is",
        "what weekday was", "when is",
    ];
    let start = STARTS.iter().find(|start| text.starts_with(**start))?;
    let rest = text[start.len()..].trim();
    // "Wann ist das Spiel?" is no question about the calendar.
    let day = if start.starts_with("wann") || start.starts_with("when") {
        feast(rest, language, today)?
    } else {
        some_day(rest, language, today)?
    };
    let shown = shown(day, language);
    Some(match language {
        PromptLanguage::De => format!("Das ist {shown}."),
        PromptLanguage::En => format!("That is {shown}."),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const DE: PromptLanguage = PromptLanguage::De;
    const EN: PromptLanguage = PromptLanguage::En;
    const TODAY: Date = Date::constant(2026, 12, 30);

    fn says(text: &str, language: PromptLanguage) -> String {
        answer(text, language, TODAY).unwrap_or_else(|| panic!("{text}: no answer"))
    }

    #[test]
    fn works_out_sums() {
        for (text, language, wanted) in [
            ("Was ist 12 mal 7?", DE, "Das macht 84."),
            ("Wie viel ist 15 % von 80?", DE, "Das macht 12."),
            ("Wie viel sind 15 Prozent von 80", DE, "Das macht 12."),
            ("80 plus 15 %", DE, "Das macht 92."),
            ("Rechne 200 minus 10 Prozent", DE, "Das macht 180."),
            ("3,5 + 1,25", DE, "Das macht 4,75."),
            ("1.234,5 * 2", DE, "Das macht 2469."),
            ("Was ist 10 geteilt durch 4?", DE, "Das macht 2,5."),
            ("Was ist 10 durch 3", DE, "Das macht ungefähr 3,3333."),
            ("(2 + 3) * 4", DE, "Das macht 20."),
            ("2 + 3 * 4", DE, "Das macht 14."),
            ("2 hoch 10", DE, "Das macht 1024."),
            ("Was ist die Wurzel aus 144?", DE, "Das macht 12."),
            ("sieben mal acht", DE, "Das macht 56."),
            ("3x4", DE, "Das macht 12."),
            ("0,1 + 0,2", DE, "Das macht 0,3."),
            ("-5 + 3", DE, "Das macht -2."),
            ("5000 * 5000", DE, "Das macht 25.000.000."),
            ("What's 12 times 7?", EN, "That makes 84."),
            ("What is 20 percent of 50", EN, "That makes 10."),
            ("1,234.5 * 2", EN, "That makes 2469."),
            ("square root of 2", EN, "That makes about 1.4142."),
            ("100 divided by 8", EN, "That makes 12.5."),
        ] {
            assert_eq!(says(text, language), wanted, "{text}");
        }
        assert!(says("5 / 0", DE).contains("null"));
        assert!(says("99999999 * 99999999 * 9999", DE).contains("zu groß"));
    }

    #[test]
    fn converts_units() {
        for (text, language, wanted) in [
            (
                "Wie viel sind 10 km in Meilen?",
                DE,
                "10 Kilometer sind ungefähr 6,2137 Meilen.",
            ),
            ("5 kg in Gramm", DE, "5 Kilogramm sind 5000 Gramm."),
            (
                "Wie viele Minuten sind 3 Stunden?",
                DE,
                "3 Stunden sind 180 Minuten.",
            ),
            (
                "Was sind 20 Grad Celsius in Fahrenheit",
                DE,
                "20 Grad Celsius sind 68 Grad Fahrenheit.",
            ),
            (
                "-40 °F in °C",
                DE,
                "-40 Grad Fahrenheit sind -40 Grad Celsius.",
            ),
            (
                "Wie viele Zentimeter hat ein Zoll?",
                DE,
                "1 Zoll sind 2,54 Zentimeter.",
            ),
            (
                "100km/h in mph",
                DE,
                "100 Kilometer pro Stunde sind ungefähr 62,1371 Meilen pro Stunde.",
            ),
            (
                "How many feet are 3 metres?",
                EN,
                "3 metres are about 9.8425 feet.",
            ),
            (
                "convert 2 miles to km",
                EN,
                "2 miles are about 3.2187 kilometres.",
            ),
        ] {
            assert_eq!(says(text, language), wanted, "{text}");
        }
    }

    #[test]
    fn counts_days() {
        for (text, language, wanted) in [
            (
                "Wie viele Tage sind es noch bis Weihnachten?",
                DE,
                "Noch 359 Tage. Das ist Freitag, der 24.12.2027.",
            ),
            (
                "Wie viele Tage bis zum 3.1.?",
                DE,
                "Noch 4 Tage. Das ist Sonntag, der 3.1.2027.",
            ),
            (
                "Wie lange noch bis Silvester",
                DE,
                "Nur noch einmal schlafen, das ist morgen!",
            ),
            (
                "How many days until Easter?",
                EN,
                "88 more days. It is Sunday, 28 March 2027.",
            ),
            (
                "Welcher Wochentag ist der 1. Mai 2027?",
                DE,
                "Das ist Samstag, der 1.5.2027.",
            ),
            ("Wann ist Ostern?", DE, "Das ist Sonntag, der 28.3.2027."),
        ] {
            assert_eq!(says(text, language), wanted, "{text}");
        }
        assert_eq!(easter(2026), Some(Date::constant(2026, 4, 5)));
        assert_eq!(easter(2024), Some(Date::constant(2024, 3, 31)));
    }

    #[test]
    fn leaves_everything_else_alone() {
        for text in [
            "Was ist Liebe?",
            "Ich habe 3 Katzen und 2 Hunde",
            "Timer 10 Minuten",
            "Weck mich um 7:30",
            "drei",
            "10 %",
            "Wie viele Tage hat der Februar?",
            "Wann ist das Spiel?",
            "Wie viele Planeten gibt es?",
            "10 kg in Meter",
            "und",
            "",
            "((((((((((((((((((((((((((((1+1",
            "- - - - - - - - - - - - - - - - - - - - - - - - - - - 1",
        ] {
            for language in [DE, EN] {
                assert_eq!(answer(text, language, TODAY), None, "{text}");
            }
        }
    }
}
