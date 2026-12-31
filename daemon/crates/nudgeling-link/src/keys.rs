//! The key of each side: whoever has it is that device.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::LinkError;
use crate::secure::PATTERN_KNOWN;

/// Bytes of a key.
pub const KEY: usize = 32;

/// Tells who somebody is. Not secret.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct PublicKey(pub(crate) [u8; KEY]);

/// The key pair of one side.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Keys {
    #[serde(with = "hex")]
    pub(crate) private: [u8; KEY],
    pub(crate) public: PublicKey,
}

impl Keys {
    /// New ones.
    ///
    /// # Errors
    /// The system has no randomness to give.
    pub fn generate() -> Result<Self, LinkError> {
        let pair = snow::Builder::new(PATTERN_KNOWN.parse()?).generate_keypair()?;
        let whole = |key: Vec<u8>| <[u8; KEY]>::try_from(key).map_err(|_| LinkError::Foreign);
        Ok(Self {
            private: whole(pair.private)?,
            public: PublicKey(whole(pair.public)?),
        })
    }

    /// The part others may know.
    #[must_use]
    pub const fn public(&self) -> PublicKey {
        self.public
    }
}

/// Never prints the secret.
impl fmt::Debug for Keys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Keys({:?})", self.public)
    }
}

impl PublicKey {
    /// The first letters, enough to tell the devices of a user apart.
    #[must_use]
    pub fn short(&self) -> String {
        self.0[..4].iter().map(|b| format!("{b:02x}")).collect()
    }
}

impl fmt::Debug for PublicKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.short())
    }
}

impl Serialize for PublicKey {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        hex::serialize(&self.0, serializer)
    }
}

impl<'de> Deserialize<'de> for PublicKey {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        hex::deserialize(deserializer).map(Self)
    }
}

mod hex {
    use super::{Deserialize, Deserializer, KEY, Serializer};
    use serde::de::Error as _;

    pub fn serialize<S: Serializer>(key: &[u8; KEY], serializer: S) -> Result<S::Ok, S::Error> {
        let text: String = key.iter().map(|b| format!("{b:02x}")).collect();
        serializer.serialize_str(&text)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<[u8; KEY], D::Error> {
        let text = String::deserialize(deserializer)?;
        let mut key = [0; KEY];
        if text.len() != KEY * 2 || !text.is_ascii() {
            return Err(D::Error::custom("a key has 64 hex digits"));
        }
        for (i, byte) in key.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).map_err(D::Error::custom)?;
        }
        Ok(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_survive_a_file_and_are_not_printed() {
        let keys = Keys::generate().expect("keys");
        let json = serde_json::to_string(&keys).expect("json");
        assert_eq!(serde_json::from_str::<Keys>(&json).expect("keys"), keys);
        assert_ne!(Keys::generate().expect("keys"), keys);
        let secret: String = keys.private.iter().map(|b| format!("{b:02x}")).collect();
        assert!(!format!("{keys:?}").contains(&secret[..8]));
        assert!(serde_json::from_str::<PublicKey>("\"abc\"").is_err());
        assert!(serde_json::from_str::<PublicKey>(&format!("\"{}\"", "ä".repeat(32))).is_err());
    }
}
