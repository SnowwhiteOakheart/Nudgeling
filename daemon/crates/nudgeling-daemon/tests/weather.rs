//! Asking for the weather, from a small server inside the test.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use nudgeling_brain::memory::{MemoryStore, SqliteMemoryStore};
use nudgeling_daemon::weather::{Day, Sky, Weather, WeatherError};
use nudgeling_desktop::{Location, LocationError, Locator};
use nudgeling_protocol::{DaemonToStage, UiLanguage, WeatherProblem};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const BERN: &str = r#"{"results": [{"id": 1, "name": "Bern\n[x]", "latitude": 46.94809,
    "longitude": 7.44744, "country": "Schweiz", "admin1": "Kanton Bern"}]}"#;
const FORECAST: &str = r#"{"current": {"temperature_2m": 5.7, "weather_code": 3},
    "daily": {"weather_code": [61, 73], "temperature_2m_min": [-0.6, -4.2],
    "temperature_2m_max": [8.2, 1.4]}}"#;

/// Answers every request with `body`; remembers what was asked.
async fn serve(status: &'static str, body: String) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let url = format!("http://{}/ask", listener.local_addr().expect("addr"));
    let asked = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&asked);
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut buffer = [0_u8; 4096];
            let read = socket.read(&mut buffer).await.unwrap_or(0);
            let text = String::from_utf8_lossy(&buffer[..read]).into_owned();
            let line = text.lines().next().unwrap_or_default().to_owned();
            log.lock().expect("log").push(line);
            let head = format!("HTTP/1.1 {status}\r\nconnection: close\r\n");
            let head = format!("{head}location: http://127.0.0.1:1/\r\n");
            let answer = format!("{head}content-length: {}\r\n\r\n{body}", body.len());
            let _ = socket.write_all(answer.as_bytes()).await;
        }
    });
    (url, asked)
}

/// Says that the computer is there, or that it must not tell.
#[derive(Debug)]
struct Played(Option<Location>);

impl Locator for Played {
    fn is_supported(&self) -> bool {
        true
    }

    fn locate(&self, _patience: Duration) -> Result<Location, LocationError> {
        self.0.ok_or(LocationError::NotAllowed)
    }
}

#[tokio::test]
async fn asks_the_system_where_it_is() {
    let memory = Arc::new(SqliteMemoryStore::open_in_memory().expect("memory"));
    let memory: Arc<dyn MemoryStore> = memory;
    let (forecast, asked) = serve("200 OK", FORECAST.into()).await;
    let start = |at| {
        Weather::from_services(Some(Arc::clone(&memory)), "http://127.0.0.1:1", &forecast)
            .with_locator(Arc::new(Played(at)))
    };
    let weather = start(None);
    let err = weather.stay_here().await.expect_err("not allowed");
    assert_eq!(err.problem(), WeatherProblem::NotLocated);
    assert!(!weather.has_place());

    let at = Location {
        latitude: 46.948_09,
        longitude: 7.447_44,
    };
    start(Some(at)).stay_here().await.expect("here");
    let weather = start(Some(at));
    assert!(matches!(
        weather.for_stage(None),
        DaemonToStage::WeatherPlace {
            name: None,
            is_located: true,
            can_locate: true,
            problem: None
        }
    ));
    let report = weather.report().await.expect("weather");
    assert_eq!((report.place, report.temperature), (None, 6));
    let question = asked.lock().expect("log")[0].clone();
    assert!(
        question.contains("latitude=46.95&longitude=7.45&"),
        "{question}"
    );
    // Where it is is nowhere written down.
    let stored = memory.get_fact("weather_place").expect("fact");
    assert_eq!(stored.as_deref(), Some("\"here\""));
}

fn shown(weather: &Weather) -> Option<String> {
    match weather.for_stage(None) {
        DaemonToStage::WeatherPlace { name, .. } => name,
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn finds_the_place_once_and_keeps_it() {
    let memory = Arc::new(SqliteMemoryStore::open_in_memory().expect("memory"));
    let memory: Arc<dyn MemoryStore> = memory;
    let (places, searched) = serve("200 OK", BERN.into()).await;
    let (forecast, asked) = serve("200 OK", FORECAST.into()).await;
    let start = || Weather::from_services(Some(Arc::clone(&memory)), &places, &forecast);

    let weather = start();
    assert!(matches!(weather.report().await, Err(WeatherError::NoPlace)));
    assert!(asked.lock().expect("log").is_empty(), "nobody is asked");
    let moved = weather.move_to(" Bern & Umgebung ", UiLanguage::De).await;
    moved.expect("found");
    let question = searched.lock().expect("log")[0].clone();
    assert!(question.contains("name=Bern+%26+Umgebung&"), "{question}");

    // After a start it is still there.
    let weather = start();
    assert_eq!(
        shown(&weather).as_deref(),
        Some("Bern x, Kanton Bern, Schweiz")
    );
    let report = weather.report().await.expect("weather");
    assert_eq!((report.sky, report.temperature), (Sky::Cloudy, 6));
    let day = |sky, low, high| Day { sky, low, high };
    assert_eq!(report.today, day(Sky::Rain, -1, 8));
    assert_eq!(report.tomorrow, day(Sky::Snow, -4, 1));
    weather.report().await.expect("the same");
    let questions = asked.lock().expect("log").clone();
    assert_eq!(questions.len(), 1, "not asked again so soon");
    assert!(
        questions[0].contains("latitude=46.95&longitude=7.45&") && !questions[0].contains("Bern"),
        "{questions:?}"
    );

    weather.forget_place().await.expect("forgotten");
    assert!(matches!(weather.report().await, Err(WeatherError::NoPlace)));
    assert_eq!(shown(&start()), None);
    assert_eq!(searched.lock().expect("log").len(), 1);
}

#[tokio::test]
async fn trouble_changes_nothing() {
    let (good, _) = serve("200 OK", BERN.into()).await;
    let (nothing, _) = serve("200 OK", r#"{"generationtime_ms": 0.05}"#.into()).await;
    let weather = Weather::from_services(None, &nothing, &nothing);
    let err = weather
        .move_to("Qqqx", UiLanguage::En)
        .await
        .expect_err("no");
    assert_eq!(err.problem(), WeatherProblem::NotFound);
    assert!(!weather.has_place());

    let endless = format!("[{}", " ".repeat(200_000));
    let (endless, _) = serve("200 OK", endless).await;
    let (moved, _) = serve("302 Found", FORECAST.into()).await;
    let (broken, _) = serve("500 Oops", FORECAST.into()).await;
    let gone = "http://127.0.0.1:1/ask".to_owned();
    for forecast in [endless, moved, broken, gone, nothing] {
        let weather = Weather::from_services(None, &good, &forecast);
        weather
            .move_to("Bern", UiLanguage::En)
            .await
            .expect("found");
        let err = weather.report().await.expect_err("no weather");
        assert_eq!(err.problem(), WeatherProblem::Unreachable);
        assert!(!err.to_string().contains("46.9"), "{err}");
        assert!(weather.has_place());
    }
}

/// `cargo test -p nudgeling-daemon --test weather -- --ignored` asks the real
/// service.
#[tokio::test]
#[ignore = "needs the internet"]
async fn the_real_service_answers() {
    let weather = Weather::default();
    let moved = weather.move_to("Bern", UiLanguage::De).await;
    moved.expect("found");
    let report = weather.report().await.expect("weather");
    assert_eq!(report.place.as_deref(), Some("Bern"));
    assert!(report.today.low <= report.today.high);
    println!("{:?} {report:?}", shown(&weather));
}
