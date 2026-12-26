//! The weather at the place the user typed in the menu, or wherever the system
//! says the computer is, from Open-Meteo (no account, no key). Without either
//! nothing is asked of anybody. The typed name goes out once to find the place,
//! apart from that only rounded coordinates do. Neither is logged, and where
//! the computer is is not stored. Ported from OtakuSoul (`pet_weather.rs`).

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use chrono::{Local, NaiveDate};
use nudgeling_brain::companion::lines::Topic;
use nudgeling_brain::memory::{MemoryError, MemoryStore};
use nudgeling_desktop::{Location, LocationError, Locator, SystemLocator};
use nudgeling_protocol::{DaemonToStage, Expression, Gesture, UiLanguage, WeatherProblem};
use serde::{Deserialize, Serialize};
use tokio::time::Instant;

use crate::senses::one_line;
use crate::web::{WebError, ask};

/// Finds places by their name.
const PLACES: &str = "https://geocoding-api.open-meteo.com/v1/search";
/// Tells the weather at coordinates.
const FORECAST: &str = "https://api.open-meteo.com/v1/forecast";
/// The place in the memory's fact table; empty: none.
const PLACE_KEY: &str = "weather_place";
/// The day it last thought about the weather unasked.
const DAY_KEY: &str = "weather_day";
/// So long the weather stays as it is.
const FRESH: Duration = Duration::from_secs(30 * 60);
/// Unasked it tries again after this if the service did not answer.
const RETRY: Duration = Duration::from_secs(30 * 60);
/// The user waits for the answer.
const PATIENCE: Duration = Duration::from_secs(8);
/// The system may ask the user whether it may tell, when they switch it on.
const TIME_TO_AGREE: Duration = Duration::from_secs(90);
const PLACE_CHARS: usize = 60;
/// Colder or hotter it is nowhere, °C.
const TEMPERATURES: std::ops::RangeInclusive<f64> = -100.0..=70.0;

/// What the sky does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sky {
    /// Sun or stars.
    Clear,
    /// Clouds.
    Cloudy,
    /// Fog.
    Fog,
    /// Rain, freezing or not.
    Rain,
    /// Snow.
    Snow,
    /// Thunderstorm.
    Storm,
}

impl Sky {
    /// From a WMO weather code, see Open-Meteo's documentation.
    #[must_use]
    pub const fn of(code: u32) -> Self {
        match code {
            0..=2 => Self::Clear,
            45 | 48 => Self::Fog,
            51..=67 | 80..=82 => Self::Rain,
            71..=77 | 85 | 86 => Self::Snow,
            95..=99 => Self::Storm,
            _ => Self::Cloudy,
        }
    }

    /// For the language model.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Clear => "clear sky",
            Self::Cloudy => "clouds",
            Self::Fog => "fog",
            Self::Rain => "rain",
            Self::Snow => "snow",
            Self::Storm => "thunderstorm",
        }
    }
}

/// The weather of a day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Day {
    /// The most remarkable thing the sky does.
    pub sky: Sky,
    /// °C.
    pub low: i32,
    /// °C.
    pub high: i32,
}

/// The weather at the user's place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// Name of the place; `None` for wherever the computer is.
    pub place: Option<String>,
    /// Right now.
    pub sky: Sky,
    /// °C, right now.
    pub temperature: i32,
    /// The whole day.
    pub today: Day,
    /// The next one.
    pub tomorrow: Day,
}

/// How the figure takes the weather of a day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stir {
    /// What it says about it.
    pub topic: Topic,
    /// The face it makes.
    pub face: Expression,
    /// What it does.
    pub gesture: Gesture,
}

impl Day {
    /// `None` if there is nothing special about it.
    #[must_use]
    pub const fn stirs(self) -> Option<Stir> {
        use Expression::{Happy, Relaxed, Strain, Surprised};
        let (topic, face, gesture) = match self.sky {
            Sky::Storm => (Topic::WeatherStorm, Surprised, Gesture::Flinch),
            Sky::Snow => (Topic::WeatherSnow, Happy, Gesture::Cheer),
            Sky::Rain => (Topic::WeatherRain, Surprised, Gesture::Shelter),
            _ if self.high >= 30 => (Topic::WeatherHot, Relaxed, Gesture::Fan),
            _ if self.high <= 0 => (Topic::WeatherFrost, Strain, Gesture::Shiver),
            _ => return None,
        };
        Some(Stir {
            topic,
            face,
            gesture,
        })
    }
}

impl Report {
    /// What a greeting at `hour` says about right now, if anything.
    #[must_use]
    pub const fn greets(&self, hour: u32) -> Option<Topic> {
        Some(match self.sky {
            Sky::Storm => Topic::GreetStorm,
            Sky::Snow => Topic::GreetSnow,
            Sky::Rain => Topic::GreetRain,
            Sky::Fog => Topic::GreetFog,
            _ if self.temperature >= 28 => Topic::GreetHeat,
            _ if self.temperature <= 0 => Topic::GreetFrost,
            Sky::Cloudy => Topic::GreetClouds,
            // At night there is no sun.
            Sky::Clear if 8 <= hour && hour < 17 => Topic::GreetSun,
            Sky::Clear => return None,
        })
    }
}

/// Why there is no weather.
#[derive(Debug, thiserror::Error)]
pub enum WeatherError {
    /// The user did not name one.
    #[error("no place is set")]
    NoPlace,
    /// Nothing has that name.
    #[error("there is no such place")]
    NotFound,
    /// Server or connection. Without the address, which has the place in it.
    #[error("the weather service does not answer: {0}")]
    Download(reqwest::Error),
    /// Not what was asked for.
    #[error("the weather service sent something else")]
    Unexpected,
    /// The system does not tell where it is.
    #[error(transparent)]
    Location(#[from] LocationError),
    /// The user wants another place meanwhile.
    #[error("the user changed their mind")]
    Outdated,
    /// The place cannot be kept.
    #[error("cannot store the place: {0}")]
    Memory(#[from] MemoryError),
}

impl From<WebError> for WeatherError {
    fn from(err: WebError) -> Self {
        match err {
            WebError::Download(err) => Self::Download(err),
            WebError::Unexpected => Self::Unexpected,
        }
    }
}

impl WeatherError {
    /// For the menu.
    #[must_use]
    pub const fn problem(&self) -> WeatherProblem {
        match self {
            Self::NoPlace | Self::NotFound => WeatherProblem::NotFound,
            Self::Location(_) => WeatherProblem::NotLocated,
            _ => WeatherProblem::Unreachable,
        }
    }
}

/// About a kilometre: enough for the weather.
fn rounded(at: Location) -> Option<Location> {
    let round = |x: f64| (x * 100.0).round() / 100.0;
    let is_on_earth = at.latitude.abs() <= 90.0 && at.longitude.abs() <= 180.0;
    is_on_earth.then(|| Location {
        latitude: round(at.latitude),
        longitude: round(at.longitude),
    })
}

/// Where the user wants to know the weather.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Spot {
    /// Wherever the computer is.
    Here,
    Town(Place),
}

/// A town.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Place {
    name: String,
    /// Tells it apart from others of that name.
    region: String,
    latitude: f64,
    longitude: f64,
}

#[derive(Deserialize)]
struct Found {
    /// Missing if there is nothing.
    #[serde(default)]
    results: Vec<FoundPlace>,
}

#[derive(Deserialize)]
struct FoundPlace {
    name: String,
    latitude: f64,
    longitude: f64,
    #[serde(default)]
    admin1: String,
    #[serde(default)]
    country: String,
}

impl FoundPlace {
    fn checked(self) -> Option<Place> {
        let name = one_line(&self.name, PLACE_CHARS)?;
        // "Berlin, Land Berlin" says nothing new.
        let region: Vec<String> = [self.admin1, self.country]
            .iter()
            .filter(|part| !part.contains(&name))
            .filter_map(|part| one_line(part, PLACE_CHARS))
            .collect();
        let at = rounded(Location {
            latitude: self.latitude,
            longitude: self.longitude,
        })?;
        Some(Place {
            name,
            region: region.join(", "),
            latitude: at.latitude,
            longitude: at.longitude,
        })
    }
}

#[derive(Deserialize)]
struct Forecast {
    current: Current,
    daily: Daily,
}

#[derive(Deserialize)]
struct Current {
    temperature_2m: f64,
    weather_code: u32,
}

#[derive(Deserialize)]
struct Daily {
    weather_code: Vec<u32>,
    temperature_2m_min: Vec<f64>,
    temperature_2m_max: Vec<f64>,
}

/// Whole degrees, if it can be true.
#[allow(clippy::cast_possible_truncation)]
fn degrees(value: f64) -> Option<i32> {
    TEMPERATURES.contains(&value).then(|| value.round() as i32)
}

impl Forecast {
    fn report(&self, place: Option<String>) -> Option<Report> {
        let day = |n: usize| {
            Some(Day {
                sky: Sky::of(*self.daily.weather_code.get(n)?),
                low: degrees(*self.daily.temperature_2m_min.get(n)?)?,
                high: degrees(*self.daily.temperature_2m_max.get(n)?)?,
            })
        };
        Some(Report {
            place,
            sky: Sky::of(self.current.weather_code),
            temperature: degrees(self.current.temperature_2m)?,
            today: day(0)?,
            tomorrow: day(1)?,
        })
    }
}

/// The last answer.
#[derive(Debug, Clone)]
struct Known {
    at: Instant,
    /// "Tomorrow" is another day after midnight.
    day: NaiveDate,
    spot: Spot,
    report: Report,
}

#[derive(Debug, Default)]
struct State {
    spot: Option<Spot>,
    /// Counts what the user wanted, so that a late answer changes nothing.
    wishes: u64,
    known: Option<Known>,
    /// The day it last thought about the weather unasked.
    thought_on: Option<NaiveDate>,
    /// Unasked not again before this.
    next_try: Option<Instant>,
}

/// The weather at the user's place. Cheap to clone.
#[derive(Debug, Clone)]
pub struct Weather {
    memory: Option<Arc<dyn MemoryStore>>,
    places: Arc<str>,
    forecast: Arc<str>,
    locator: Arc<dyn Locator>,
    state: Arc<Mutex<State>>,
}

impl Default for Weather {
    fn default() -> Self {
        Self::new(None)
    }
}

impl Weather {
    /// Reads the place from `memory` (blocking).
    #[must_use]
    pub fn new(memory: Option<Arc<dyn MemoryStore>>) -> Self {
        Self::from_services(memory, PLACES, FORECAST)
    }

    /// Like [`Self::new`] with other addresses for `places` and `forecast`.
    #[must_use]
    pub fn from_services(
        memory: Option<Arc<dyn MemoryStore>>,
        places: &str,
        forecast: &str,
    ) -> Self {
        let read = |key| {
            let memory = memory.as_ref()?;
            memory.get_fact(key).ok().flatten()
        };
        let state = State {
            spot: read(PLACE_KEY).and_then(|json| serde_json::from_str(&json).ok()),
            thought_on: read(DAY_KEY).and_then(|day| day.parse().ok()),
            ..State::default()
        };
        Self {
            memory,
            places: places.into(),
            forecast: forecast.into(),
            locator: Arc::new(SystemLocator),
            state: Arc::new(Mutex::new(state)),
        }
    }

    /// Asks `locator` where the computer is.
    #[must_use]
    pub fn with_locator(mut self, locator: Arc<dyn Locator>) -> Self {
        self.locator = locator;
        self
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether the user named a place.
    #[must_use]
    pub fn has_place(&self) -> bool {
        self.lock().spot.is_some()
    }

    /// For the menu, with what went wrong with a new place.
    #[must_use]
    pub fn for_stage(&self, problem: Option<WeatherProblem>) -> DaemonToStage {
        let state = self.lock();
        let name = match &state.spot {
            Some(Spot::Town(place)) if place.region.is_empty() => Some(place.name.clone()),
            Some(Spot::Town(place)) => Some(format!("{}, {}", place.name, place.region)),
            Some(Spot::Here) | None => None,
        };
        DaemonToStage::WeatherPlace {
            name,
            is_located: state.spot == Some(Spot::Here),
            can_locate: self.locator.is_supported(),
            problem,
        }
    }

    /// Looks for the place the user typed and keeps it. The old one stays if
    /// there is none.
    ///
    /// # Errors
    /// [`WeatherError`].
    pub async fn move_to(&self, typed: &str, language: UiLanguage) -> Result<(), WeatherError> {
        let wish = self.wish();
        let name = one_line(typed, PLACE_CHARS).ok_or(WeatherError::NotFound)?;
        let found: Found = ask(
            &self.places,
            &[
                ("name", &name),
                ("count", "1"),
                ("format", "json"),
                ("language", language.pick("de", "en")),
            ],
        )
        .await?;
        let place = found.results.into_iter().next();
        let place = place
            .and_then(FoundPlace::checked)
            .ok_or(WeatherError::NotFound)?;
        self.settle(wish, Spot::Town(place)).await
    }

    /// From now on it is about wherever the computer is. The system may ask
    /// the user first.
    ///
    /// # Errors
    /// [`WeatherError`], if the system does not tell.
    pub async fn stay_here(&self) -> Result<(), WeatherError> {
        let wish = self.wish();
        self.locate(TIME_TO_AGREE).await?;
        self.settle(wish, Spot::Here).await
    }

    async fn locate(&self, patience: Duration) -> Result<Location, WeatherError> {
        let locator = Arc::clone(&self.locator);
        let found = tokio::task::spawn_blocking(move || locator.locate(patience))
            .await
            .map_err(|_| WeatherError::Unexpected)??;
        rounded(found).ok_or(WeatherError::Unexpected)
    }

    /// The user wants another place, or none.
    fn wish(&self) -> u64 {
        let mut state = self.lock();
        state.wishes += 1;
        state.wishes
    }

    /// Keeps `spot`, unless the user wants something else since `wish`.
    async fn settle(&self, wish: u64, spot: Spot) -> Result<(), WeatherError> {
        let json = serde_json::to_string(&spot).map_err(|_| WeatherError::Unexpected)?;
        {
            let mut state = self.lock();
            if state.wishes != wish {
                return Err(WeatherError::Outdated);
            }
            state.spot = Some(spot);
            state.next_try = None;
        }
        self.store(PLACE_KEY, json).await
    }

    /// Forgets the place; from now on nothing is asked.
    ///
    /// # Errors
    /// The memory cannot be written; then it is only forgotten until the next
    /// start.
    pub async fn forget_place(&self) -> Result<(), WeatherError> {
        {
            let mut state = self.lock();
            state.wishes += 1;
            state.spot = None;
            state.known = None;
        }
        self.store(PLACE_KEY, String::new()).await
    }

    async fn store(&self, key: &'static str, value: String) -> Result<(), WeatherError> {
        let Some(memory) = self.memory.clone() else {
            return Ok(());
        };
        tokio::task::spawn_blocking(move || memory.set_fact(key, &value))
            .await
            .map_err(|_| WeatherError::Unexpected)??;
        Ok(())
    }

    /// The weather, at most half an hour old.
    ///
    /// # Errors
    /// [`WeatherError`].
    pub async fn report(&self) -> Result<Report, WeatherError> {
        let spot = self.lock().spot.clone().ok_or(WeatherError::NoPlace)?;
        let today = Local::now().date_naive();
        if let Some(known) = &self.lock().known
            && known.spot == spot
            && known.day == today
            && known.at.elapsed() < FRESH
        {
            return Ok(known.report.clone());
        }
        let (at, name) = match &spot {
            Spot::Here => (self.locate(PATIENCE).await?, None),
            Spot::Town(place) => {
                let (latitude, longitude) = (place.latitude, place.longitude);
                let at = Location {
                    latitude,
                    longitude,
                };
                (at, Some(place.name.clone()))
            }
        };
        let forecast: Forecast = ask(
            &self.forecast,
            &[
                ("latitude", &at.latitude.to_string()),
                ("longitude", &at.longitude.to_string()),
                ("current", "temperature_2m,weather_code"),
                (
                    "daily",
                    "weather_code,temperature_2m_min,temperature_2m_max",
                ),
                ("timezone", "auto"),
                ("forecast_days", "2"),
            ],
        )
        .await?;
        let report = forecast.report(name).ok_or(WeatherError::Unexpected)?;
        let mut state = self.lock();
        // The user may have deleted the place meanwhile.
        if state.spot.as_ref() == Some(&spot) {
            state.known = Some(Known {
                at: Instant::now(),
                day: today,
                spot,
                report: report.clone(),
            });
        }
        drop(state);
        Ok(report)
    }

    /// How it takes the weather of `day`, as far as it knows it already.
    #[must_use]
    pub fn feels(&self, day: NaiveDate) -> Option<Stir> {
        let state = self.lock();
        let known = state.known.as_ref()?;
        let is_now = known.day == day && Some(&known.spot) == state.spot.as_ref();
        is_now.then(|| known.report.today.stirs()).flatten()
    }

    /// Knows `today` without asking anybody.
    #[cfg(test)]
    pub(crate) fn knowing(today: Day) -> Self {
        let weather = Self::default();
        {
            let mut state = weather.lock();
            state.spot = Some(Spot::Here);
            state.known = Some(Known {
                at: Instant::now(),
                day: Local::now().date_naive(),
                spot: Spot::Here,
                report: Report {
                    place: None,
                    sky: today.sky,
                    temperature: today.high,
                    today,
                    tomorrow: today,
                },
            });
        }
        weather
    }

    /// Whether it may think about the weather of `day` by itself: once a day,
    /// and after a failure not right again. `true` counts as a try.
    #[must_use]
    pub fn is_curious(&self, day: NaiveDate) -> bool {
        let mut state = self.lock();
        let may = state.spot.is_some()
            && state.thought_on != Some(day)
            && state.next_try.is_none_or(|next| Instant::now() >= next);
        if may {
            state.next_try = Some(Instant::now() + RETRY);
        }
        may
    }

    /// It knows the weather of `day`, so that is enough for the day.
    pub async fn thought_about(&self, day: NaiveDate) {
        self.lock().thought_on = Some(day);
        if let Err(err) = self.store(DAY_KEY, day.to_string()).await {
            tracing::warn!("the day is not stored: {err}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_become_skies() {
        for (code, sky) in [
            (0, Sky::Clear),
            (3, Sky::Cloudy),
            (45, Sky::Fog),
            (61, Sky::Rain),
            (81, Sky::Rain),
            (73, Sky::Snow),
            (95, Sky::Storm),
            (1234, Sky::Cloudy),
        ] {
            assert_eq!(Sky::of(code), sky, "{code}");
        }
    }

    #[test]
    fn a_greeting_knows_the_sky_of_right_now() {
        let day = Day {
            sky: Sky::Clear,
            low: 0,
            high: 9,
        };
        let says = |sky, temperature, hour| {
            Report {
                place: None,
                sky,
                temperature,
                today: day,
                tomorrow: day,
            }
            .greets(hour)
        };
        assert_eq!(says(Sky::Clear, 15, 12), Some(Topic::GreetSun));
        assert_eq!(says(Sky::Clear, 15, 21), None, "no sun at night");
        assert_eq!(says(Sky::Clear, 30, 21), Some(Topic::GreetHeat));
        assert_eq!(says(Sky::Cloudy, -4, 9), Some(Topic::GreetFrost));
        assert_eq!(says(Sky::Snow, -4, 9), Some(Topic::GreetSnow));
        assert_eq!(says(Sky::Cloudy, 12, 23), Some(Topic::GreetClouds));
    }

    #[test]
    fn odd_numbers_are_no_weather() {
        assert_eq!(degrees(-0.4), Some(0));
        assert_eq!(degrees(-3.6), Some(-4));
        assert_eq!((degrees(999.0), degrees(f64::NAN)), (None, None));
        let nowhere = FoundPlace {
            name: "Mars".into(),
            latitude: 400.0,
            longitude: 0.0,
            admin1: String::new(),
            country: String::new(),
        };
        assert!(nowhere.checked().is_none());
    }

    #[test]
    fn it_thinks_of_it_once_a_day() {
        let weather = Weather::default();
        let day = NaiveDate::from_ymd_opt(2026, 12, 25).expect("a day");
        assert!(!weather.is_curious(day), "without a place never");
        weather.lock().spot = Some(Spot::Here);
        assert!(weather.is_curious(day));
        assert!(!weather.is_curious(day), "not right again");
        let mut state = weather.lock();
        state.next_try = None;
        state.thought_on = Some(day);
        drop(state);
        assert!(!weather.is_curious(day), "it knows already");
        assert!(weather.is_curious(day.succ_opt().expect("tomorrow")));
    }
}
