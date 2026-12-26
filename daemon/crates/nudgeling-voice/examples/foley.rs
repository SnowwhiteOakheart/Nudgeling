//! Writes the small sounds of the figure as WAV files, to listen to them:
//! `cargo run -p nudgeling-voice --example foley -- <folder>`.

use std::path::PathBuf;

use nudgeling_protocol::FoleySound;
use nudgeling_voice::foley::{RATE, make};
use nudgeling_voice::wav::encode_pcm16;

/// Of each sound.
const VARIANTS: u64 = 5;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let folder = PathBuf::from(std::env::args().nth(1).ok_or("which folder?")?);
    std::fs::create_dir_all(&folder)?;
    for sound in FoleySound::ALL {
        // One after the other, with a pause.
        let mut all = Vec::new();
        for seed in 1..=VARIANTS {
            all.extend(make(sound, seed).samples);
            all.extend(std::iter::repeat_n(0.0, RATE as usize / 2));
        }
        let peak = all.iter().fold(0.0, |max: f32, s| max.max(s.abs()));
        let name = format!("{sound:?}.wav").to_lowercase();
        std::fs::write(folder.join(&name), encode_pcm16(&all, RATE))?;
        println!("{name}: {VARIANTS} times, peak {peak:.2}");
    }
    Ok(())
}
