//! A saved password, hidden with the reader's own key: obfuscation, not
//! encryption, as CrossPoint keeps its own OPDS passwords (`password_obf`,
//! XOR with a device key). It keeps a password from being read off the card
//! at a glance, or used on another reader; it does not stand up to someone
//! who has this app and this reader.
//!
//! The key is `dsn_device_id`: 32 bytes the firmware derives from the
//! reader's secret and the app's name, so it differs on every reader and for
//! every app. The file keeps, in hex, `CHECK ^ key[..4]` and then the
//! password's bytes, each one XOR the key's last 28 in turn; the four
//! check bytes tell this reader's key from another's, so a card moved to
//! another reader reads as no password, not as a wrong one.

use alloc::string::String;
use alloc::vec::Vec;

use crate::utf8;

/// The bytes of a key.
pub const KEY_LEN: usize = 32;
/// What the first bytes hide, to tell the right key from another.
const CHECK: &[u8; 4] = b"OPDS";
const DIGITS: &[u8; 16] = b"0123456789abcdef";

/// The reader's key for this app.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DeviceKey([u8; KEY_LEN]);

impl DeviceKey {
    /// The key from `dsn_device_id`'s 64 hex digits; None for anything else.
    pub fn from_hex(digits: &[u8]) -> Option<DeviceKey> {
        if digits.len() != 2 * KEY_LEN {
            return None;
        }
        let mut key = [0; KEY_LEN];
        for (byte, pair) in key.iter_mut().zip(digits.chunks(2)) {
            *byte = from_digits(pair)?;
        }
        Some(DeviceKey(key))
    }

    /// The key byte for byte `at` of the check and password.
    fn at(&self, at: usize) -> u8 {
        let stream = KEY_LEN - CHECK.len();
        self.0[if at < CHECK.len() {
            at
        } else {
            CHECK.len() + (at - CHECK.len()) % stream
        }]
    }
}

/// The byte two hex digits spell; None for anything else.
fn from_digits(pair: &[u8]) -> Option<u8> {
    let mut byte = 0;
    for &digit in pair {
        let value = match digit {
            b'0'..=b'9' => digit - b'0',
            b'a'..=b'f' => digit - b'a' + 10,
            b'A'..=b'F' => digit - b'A' + 10,
            _ => return None,
        };
        byte = byte << 4 | value;
    }
    Some(byte)
}

/// `password` as the file keeps it.
pub fn hide(password: &str, key: &DeviceKey) -> String {
    let mut out = String::with_capacity(2 * (CHECK.len() + password.len()));
    for (at, &byte) in CHECK.iter().chain(password.as_bytes()).enumerate() {
        let hidden = byte ^ key.at(at);
        out.push(char::from(DIGITS[usize::from(hidden >> 4)]));
        out.push(char::from(DIGITS[usize::from(hidden & 15)]));
    }
    out
}

/// The password `hidden` keeps, at most `most` bytes; None when it is not
/// hex, was hidden with another key, or is longer.
pub fn reveal(hidden: &str, key: &DeviceKey, most: usize) -> Option<String> {
    let digits = hidden.as_bytes();
    let length = digits.len() / 2;
    if !digits.len().is_multiple_of(2) || length < CHECK.len() || length - CHECK.len() > most {
        return None;
    }
    let mut password = Vec::with_capacity(length - CHECK.len());
    for (at, pair) in digits.chunks(2).enumerate() {
        let byte = from_digits(pair)? ^ key.at(at);
        match CHECK.get(at) {
            None => password.push(byte),
            Some(&check) if check != byte => return None,
            Some(_) => {}
        }
    }
    // A byte that is not UTF-8 (the file was changed by hand) reads as
    // U+FFFD, as in a feed: core's validation costs about 700 bytes.
    let mut out = String::with_capacity(password.len());
    utf8::push(&mut out, &password);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(fill: u8) -> DeviceKey {
        DeviceKey([fill; KEY_LEN])
    }

    #[test]
    fn device_ids_make_keys() {
        let digits = b"00112233445566778899aabbccddeeff00112233445566778899AABBCCDDEEFF";
        let made = DeviceKey::from_hex(digits).unwrap();
        assert_eq!(made.0[..4], [0x00, 0x11, 0x22, 0x33]);
        assert_eq!(made.0[31], 0xFF);
        assert_eq!(DeviceKey::from_hex(&digits[..62]), None);
        assert_eq!(DeviceKey::from_hex(&[b'g'; 64]), None);
    }

    #[test]
    fn passwords_round_trip_and_never_show() {
        for password in ["", "secret", "p\"w \u{e9}", &"long".repeat(16)] {
            let hidden = hide(password, &key(0x5A));
            assert_eq!(hidden.len(), 2 * (4 + password.len()));
            assert!(password.is_empty() || !hidden.contains(password));
            assert_eq!(reveal(&hidden, &key(0x5A), 64).as_deref(), Some(password));
        }
        let hidden = hide("secret", &key(1));
        assert_eq!(reveal(&hidden, &key(1), 5), None, "too long");
    }

    #[test]
    fn another_key_or_damage_reveals_nothing() {
        let hidden = hide("secret", &key(0x5A));
        assert_eq!(reveal(&hidden, &key(0x5B), 64), None);
        let cut = &hidden[..hidden.len() - 1];
        for damaged in ["", "4f5044", cut, "zz5044534", "not hex!"] {
            assert_eq!(reveal(damaged, &key(0x5A), 64), None, "{damaged}");
        }
        // The right check, then a byte that is not UTF-8.
        let mut broken = hide("", &key(0));
        broken.push_str("ff");
        assert_eq!(reveal(&broken, &key(0), 64).as_deref(), Some("\u{fffd}"));
    }
}
