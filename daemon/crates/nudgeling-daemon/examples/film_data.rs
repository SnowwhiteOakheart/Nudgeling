//! Makes the data directory for the demo video (`film/`): a figure that
//! speaks English, stays on one monitor and knows nothing of the user.
//! `cargo run -p nudgeling-daemon --example film_data -- <folder> <x> <y> <width> <height>`

use std::path::Path;

use nudgeling_brain::companion::CompanionState;
use nudgeling_brain::memory::{MemoryStore, SqliteMemoryStore};

use nudgeling_daemon::settings::Settings;
use nudgeling_protocol::{Language, QuietHours, ScreenRect, UiLanguage};
use serde_json::json;

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [folder, place @ ..] = args.as_slice() else {
        anyhow::bail!("which folder?");
    };
    let place: Vec<i32> = place.iter().map(|n| n.parse()).collect::<Result<_, _>>()?;
    let [x, y, width, height] = place[..] else {
        anyhow::bail!("which monitor? <x> <y> <width> <height>");
    };
    let folder = Path::new(folder);
    std::fs::create_dir_all(folder)?;
    let memory = SqliteMemoryStore::open(folder.join("memory.sqlite3"))?;
    let settings = Settings {
        ui_language: UiLanguage::En,
        figure_language: Language::En,
        stays_on_monitor: true,
        home: Some(ScreenRect::new(x, y, width, height)),
        quiet_hours: QuietHours { from: 0, to: 0 },
        // Nothing of the user's gets into the picture or the model, and
        // nothing happens that the film did not ask for.
        reads_titles: false,
        notices_typing: false,
        notices_computer: false,
        notices_flashing: false,
        microphone: false,
        dances_along: false,
        watches_games: false,
        remembers_talks: false,
        looks_up: false,
        looks_for_updates: false,
        blossom: true,
        ..Settings::default()
    };
    memory.set_fact("settings", &serde_json::to_string(&settings)?)?;
    memory.set_fact("avatar", "snowwhite_oakheart.vrm")?;
    // Good friends for a while: things to wear, and handstands that last.
    let today = jiff::ZonedDateTime::now().date();
    let state: CompanionState = serde_json::from_value(json!({
        "bond": {"points": 900, "best": 900, "days": 42, "last_day": today,
            "told_of_blossom": true, "told_of_colors": true},
        "skills": {"acrobatics": 400, "dancing": 200, "fishing": 60, "climbing": 60, "games": 60},
        "asked_on": today,
    }))?;
    memory.set_fact("companion_state", &serde_json::to_string(&state)?)?;
    Ok(())
}
