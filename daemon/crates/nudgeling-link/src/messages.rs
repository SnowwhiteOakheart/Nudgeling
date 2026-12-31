//! What the computer and a device tell each other.

use nudgeling_protocol::{DaemonToStage, UiLanguage};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// What a device can do. Decides what it gets, not what kind of device it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ability {
    /// It has a room for the figure.
    ShowsFigure,
    /// It plays sound and tells when a clip begins.
    PlaysSound,
    /// It has a microphone.
    Hears,
    /// It can send the user's words.
    Writes,
    /// Something of a newer version.
    #[serde(other)]
    Unknown,
}

/// Where the figure is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    /// On the computer.
    #[default]
    Home,
    /// On the device that is told so.
    Here,
    /// On another device.
    Elsewhere,
}

/// The file of a figure.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Figure {
    /// Name of the file, without folders.
    pub file: String,
    /// What it is called.
    pub name: String,
    /// Checksum in hex digits, by which a device knows whether it has the file.
    pub sha256: String,
    /// Bytes.
    pub size: u64,
}

/// A device introduces itself.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hello {
    /// See [`LINK_VERSION`](crate::LINK_VERSION).
    pub version: u32,
    /// What the user calls the device.
    pub name: String,
    /// What it can do.
    pub abilities: Vec<Ability>,
    /// The figure is there.
    pub has_figure: bool,
    /// When it came or left last (ms since the epoch, 0 = never).
    pub moved_ms: i64,
    /// Points of the bond when both sides were last the same. Only counts if the
    /// computer does not know it any more.
    pub base: u32,
    /// Bond, needs and character, as it was left there.
    pub life: Value,
}

/// The computer answers a [`Hello`]: from now on both have the same.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Welcome {
    /// See [`LINK_VERSION`](crate::LINK_VERSION).
    pub version: u32,
    /// Name of the computer.
    pub name: String,
    /// Where the figure is.
    pub place: Place,
    /// Since when (ms since the epoch).
    pub moved_ms: i64,
    /// Bond, needs and character of both sides together.
    pub life: Value,
    /// The figure that lives on the computer.
    pub figure: Option<Figure>,
    /// Language it speaks.
    pub language: UiLanguage,
}

/// How far a clip of the voice is on the device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Played {
    /// Its first sample can be heard.
    Started,
    /// It is over, or was dropped.
    Finished,
}

/// A part of what the figure says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "part", rename_all = "snake_case")]
pub enum Clip {
    /// The beginning.
    Begin {
        /// Samples per second.
        rate: u32,
    },
    /// More of it.
    More,
    /// It is complete.
    End,
}

/// Who said something.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Speaker {
    /// The user.
    User,
    /// The figure.
    Figure,
}

/// From a device to the computer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ToHome {
    /// Comes first.
    Hello(Box<Hello>),
    /// Still there.
    Ping,
    /// The figure shall come to this device.
    Come,
    /// The figure went back through its door.
    Goes {
        /// As in [`Hello::life`].
        life: Value,
    },
    /// How it is, while it is there.
    Life {
        /// As in [`Hello::life`].
        life: Value,
    },
    /// The user writes.
    Say {
        /// Their words.
        text: String,
    },
    /// Send the file of the figure, from this byte on.
    WantsFigure {
        /// See [`Figure::sha256`].
        sha256: String,
        /// Bytes that are there already.
        from: u64,
    },
    /// A clip began or ended.
    Played {
        /// Its number.
        id: u64,
        /// How far it is.
        state: Played,
    },
    /// The user wants it to be quiet.
    Hush,
    /// The microphone is open or not any more.
    Microphone {
        /// Open.
        is_open: bool,
        /// It does not hear what the device plays, so the user can talk over
        /// the figure.
        #[serde(default)]
        cancels_echo: bool,
    },
    /// What the microphone hears; 16 bits a sample, 16000 a second, hang on it.
    Sound,
    /// The user separates the two.
    Unpair,
    /// Something of a newer version.
    #[serde(other)]
    Unknown,
}

/// From the computer to a device.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)] // one at a time
pub enum ToDevice {
    /// The answer to [`ToHome::Hello`].
    Welcome(Box<Welcome>),
    /// Still there.
    Ping,
    /// The figure moved.
    Moved {
        /// Where it is now.
        place: Place,
        /// Since when (ms since the epoch).
        moved_ms: i64,
        /// How it is, if it comes to the device.
        life: Option<Value>,
    },
    /// How it is, while it is on the computer.
    Life {
        /// As in [`Hello::life`].
        life: Value,
    },
    /// Another figure lives on the computer now.
    Figure {
        /// That one.
        figure: Figure,
    },
    /// A piece of the file hangs on it.
    FigurePart {
        /// Which file.
        sha256: String,
        /// Where the piece belongs.
        from: u64,
    },
    /// What the body does. Only some of these messages go to devices.
    Stage {
        /// As for the stage.
        message: DaemonToStage,
    },
    /// A line of the conversation.
    Said {
        /// Who.
        who: Speaker,
        /// What.
        text: String,
    },
    /// It thinks about an answer.
    Thinks {
        /// Or not any more.
        on: bool,
    },
    /// The voice; 16 bits a sample hang on it.
    Clip {
        /// Its number.
        id: u64,
        /// What of it.
        clip: Clip,
    },
    /// The voice is soft now, because the user talks, or as usual again.
    Soft {
        /// Soft.
        on: bool,
    },
    /// Nothing of the voice is wanted any more.
    Silence,
    /// Whether the computer understands what the microphone hears.
    Listens {
        /// It does.
        can: bool,
    },
    /// The user separated the two on the computer.
    Unpaired,
    /// Something of a newer version.
    #[serde(other)]
    Unknown,
}

/// Sound as it hangs on a message.
#[must_use]
pub fn samples_to_bytes(samples: &[f32]) -> Vec<u8> {
    let sample = |s: &f32| {
        #[allow(clippy::cast_possible_truncation)] // rounded and in range
        let whole = (s.clamp(-1.0, 1.0) * 32_767.0).round() as i16;
        whole.to_le_bytes()
    };
    samples.iter().flat_map(sample).collect()
}

/// The other way round; half a sample at the end is left out.
#[must_use]
pub fn bytes_to_samples(bytes: &[u8]) -> Vec<f32> {
    let sample = |b: &[u8; 2]| f32::from(i16::from_le_bytes(*b)) / 32_768.0;
    bytes.as_chunks::<2>().0.iter().map(sample).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_like_this_on_the_wire() {
        let json = |m: &ToHome| serde_json::to_string(m).expect("json");
        assert_eq!(json(&ToHome::Come), r#"{"type":"come"}"#);
        let say = ToHome::Say { text: "Hi".into() };
        assert_eq!(json(&say), r#"{"type":"say","text":"Hi"}"#);
        let clip = ToDevice::Clip {
            id: 3,
            clip: Clip::Begin { rate: 24_000 },
        };
        let text = serde_json::to_string(&clip).expect("json");
        assert_eq!(
            text,
            r#"{"type":"clip","id":3,"clip":{"part":"begin","rate":24000}}"#
        );
        assert_eq!(serde_json::from_str::<ToDevice>(&text).expect("back"), clip);
        let stage = ToDevice::Stage {
            message: DaemonToStage::StopSpeaking { utterance_id: 8 },
        };
        let text = serde_json::to_string(&stage).expect("json");
        assert_eq!(
            serde_json::from_str::<ToDevice>(&text).expect("back"),
            stage
        );
    }

    #[test]
    fn passes_over_what_is_newer() {
        let new = r#"{"type":"flies_to_the_moon","fuel":3}"#;
        assert_eq!(
            serde_json::from_str::<ToHome>(new).expect("a"),
            ToHome::Unknown
        );
        assert_eq!(
            serde_json::from_str::<ToDevice>(new).expect("b"),
            ToDevice::Unknown
        );
        let abilities: Vec<Ability> = serde_json::from_str(r#"["hears","smells"]"#).expect("c");
        assert_eq!(abilities, [Ability::Hears, Ability::Unknown]);
    }

    #[test]
    fn sound_survives() {
        let samples = [0.0, 0.5, -0.5, 1.0, -1.0, 3.0];
        let back = bytes_to_samples(&samples_to_bytes(&samples));
        for (a, b) in samples.iter().zip(&back) {
            assert!((a.clamp(-1.0, 1.0) - b).abs() < 0.001, "{a} {b}");
        }
        assert_eq!(bytes_to_samples(&[1, 2, 3]).len(), 1);
    }
}
