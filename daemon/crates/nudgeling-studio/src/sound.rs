//! The sound of a part: voices, the sounds that the figure makes, and the
//! music of a whole film. All of it is made here, so nobody else has rights to it.

use std::f32::consts::TAU;
use std::path::Path;

use anyhow::Result;
use nudgeling_protocol::FoleySound;
use nudgeling_voice::foley::{RATE, make};
use nudgeling_voice::wav::{Pcm, encode_pcm16, resample};

/// The voices are the loudest.
const EFFECTS: f32 = 1.6;

#[derive(Debug, Default)]
pub struct Track {
    samples: Vec<f32>,
    effects: u64,
}

impl Track {
    fn add(&mut self, sound: &[f32], at: f32, gain: f32) {
        let from = (at.max(0.0) * RATE as f32) as usize;
        if self.samples.len() < from + sound.len() {
            self.samples.resize(from + sound.len(), 0.0);
        }
        for (sum, sample) in self.samples[from..].iter_mut().zip(sound) {
            *sum += sample * gain;
        }
    }

    pub fn voice(&mut self, pcm: &Pcm, at: f32) {
        self.add(&resample(&pcm.samples, pcm.sample_rate, RATE), at, 1.0);
    }

    pub fn effect(&mut self, sound: FoleySound, at: f32) {
        self.effects += 1;
        let pcm = make(sound, self.effects);
        self.add(&pcm.samples, at, EFFECTS);
    }

    pub fn save(mut self, file: &Path, seconds: f32) -> Result<()> {
        self.samples.resize((seconds * RATE as f32) as usize, 0.0);
        for sample in &mut self.samples {
            *sample = sample.clamp(-0.98, 0.98);
        }
        std::fs::write(file, encode_pcm16(&self.samples, RATE))?;
        Ok(())
    }
}

/// A calm music box over soft chords, `seconds` long.
pub fn music(file: &Path, seconds: f32) -> Result<()> {
    /// Steps above the low A of each chord: A major, F sharp minor, D, E.
    const CHORDS: [[f32; 4]; 4] = [
        [0.0, 4.0, 7.0, 11.0],
        [-3.0, 0.0, 4.0, 7.0],
        [-7.0, -3.0, 0.0, 4.0],
        [-5.0, -1.0, 2.0, 7.0],
    ];
    const BEAT: f32 = 60.0 / 92.0;
    /// Which notes of the chord the music box plays; 9 = none.
    const TUNES: [[usize; 8]; 4] = [
        [0, 2, 3, 9, 1, 3, 2, 9],
        [3, 9, 2, 1, 9, 2, 3, 9],
        [0, 1, 2, 3, 9, 2, 9, 1],
        [2, 9, 3, 9, 1, 2, 0, 9],
    ];
    let hz = |step: f32, octave: f32| 220.0 * 2.0f32.powf(octave + step / 12.0);
    let rate = RATE as f32;
    let mut track = Track::default();
    let bar = BEAT * 4.0;
    let bars = (seconds / bar).ceil() as usize;
    for i in 0..bars {
        let begin = i as f32 * bar;
        let chord = CHORDS[i % 4];
        let pad: Vec<f32> = (0..(bar * 1.25 * rate) as usize)
            .map(|n| {
                let t = n as f32 / rate;
                let swell = (t / 0.7).min(1.0) * ((bar * 1.25 - t) / (bar * 0.4)).clamp(0.0, 1.0);
                let tones = chord.iter().map(|step| {
                    let f = hz(*step, -1.0);
                    (TAU * f * t).sin() + 0.35 * (TAU * f * 2.003 * t).sin()
                });
                tones.sum::<f32>() * swell * 0.022
            })
            .collect();
        track.add(&pad, begin, 1.0);
        for (j, note) in TUNES[(i / 4 + i) % 4].into_iter().enumerate() {
            // The first two bars are only chords.
            if i < 2 || note > 3 {
                continue;
            }
            let f = hz(chord[note], 1.0);
            let pluck: Vec<f32> = (0..(1.4 * rate) as usize)
                .map(|n| {
                    let t = n as f32 / rate;
                    let begins = (t / 0.004).min(1.0);
                    let tone = (TAU * f * t).sin() * (-t * 3.6).exp();
                    let bell = 0.3 * (TAU * f * 3.0 * t).sin() * (-t * 9.0).exp();
                    begins * (tone + bell) * 0.07
                })
                .collect();
            // Every second one is a little late.
            let late = if j % 2 == 1 { BEAT * 0.07 } else { 0.0 };
            track.add(&pluck, (j as f32).mul_add(BEAT / 2.0, begin) + late, 1.0);
        }
    }
    let length = (seconds * rate) as usize;
    track.samples.resize(length, 0.0);
    let fade = (2.5 * rate) as usize;
    for (i, sample) in track.samples.iter_mut().rev().take(fade).enumerate() {
        *sample *= i as f32 / fade as f32;
    }
    track.save(file, seconds)
}
