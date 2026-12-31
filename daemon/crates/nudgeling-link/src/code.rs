//! The code with which a new device is let in: the computer shows it, the user
//! types it in on the device.

use std::fmt;
use std::str::FromStr;

use sha2::{Digest, Sha256};

use crate::LinkError;

/// Without letters that look like others (I, L, O) and without U.
const LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const LENGTH: usize = 12;

/// Twelve letters and digits, 60 random bits: whoever listens cannot try them
/// all while the pairing is open, and afterwards it is worth nothing.
#[derive(Clone, PartialEq, Eq)]
pub struct PairingCode([u8; LENGTH]);

impl PairingCode {
    /// A new one.
    ///
    /// # Errors
    /// The system has no randomness to give.
    pub fn generate() -> Result<Self, LinkError> {
        let mut bytes = [0; LENGTH];
        getrandom::fill(&mut bytes).map_err(|err| std::io::Error::other(err.to_string()))?;
        Ok(Self(bytes.map(|b| LETTERS[usize::from(b % 32)])))
    }

    /// What both sides mix into the encryption.
    pub(crate) fn secret(&self) -> [u8; 32] {
        let mut hash = Sha256::new();
        hash.update(b"nudgeling pairing 1");
        hash.update(self.0);
        hash.finalize().into()
    }
}

/// In groups of four, as it is shown.
impl fmt::Display for PairingCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, letter) in self.0.iter().enumerate() {
            if i > 0 && i % 4 == 0 {
                f.write_str("-")?;
            }
            write!(f, "{}", char::from(*letter))?;
        }
        Ok(())
    }
}

impl fmt::Debug for PairingCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PairingCode(..)")
    }
}

/// As people type it: small letters, with or without lines and spaces, and with
/// an O for a zero.
impl FromStr for PairingCode {
    type Err = LinkError;

    fn from_str(text: &str) -> Result<Self, LinkError> {
        let mut letters = Vec::with_capacity(LENGTH);
        for letter in text.chars().filter(|c| !c.is_whitespace() && *c != '-') {
            let letter = match letter.to_ascii_uppercase() {
                'O' => '0',
                'I' | 'L' => '1',
                other => other,
            };
            let letter = u8::try_from(letter).map_err(|_| LinkError::WrongCode)?;
            if !LETTERS.contains(&letter) {
                return Err(LinkError::WrongCode);
            }
            letters.push(letter);
        }
        let letters = letters.try_into().map_err(|_| LinkError::WrongCode)?;
        Ok(Self(letters))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_read_as_people_type_it() {
        let code = PairingCode(*b"01AB2CDEFGH1");
        assert_eq!(code.to_string(), "01AB-2CDE-FGH1");
        for typed in ["01AB-2CDE-FGH1", " oiab 2cde fghl ", "01ab2cdefgh1"] {
            assert_eq!(typed.parse::<PairingCode>().expect(typed), code);
        }
        for typed in [
            "",
            "01AB-2CDE-FGH",
            "01AB-2CDE-FGH11",
            "01AB-2CDE-FGHÜ",
            "01AB-2CDE-FGHU",
        ] {
            assert!(typed.parse::<PairingCode>().is_err(), "{typed}");
        }
        assert_ne!(
            PairingCode::generate().expect("a"),
            PairingCode::generate().expect("b")
        );
        assert_eq!(format!("{code:?}"), "PairingCode(..)");
    }
}
