//! Text and bytes without core's UTF-8 machinery (validation, `char`
//! patterns, `char` iteration): each costs hundreds of bytes on the device.

use alloc::string::String;

/// Appends `bytes` as text: UTF-8 assembled, anything invalid as U+FFFD,
/// as a JSON string's raw bytes are read. Smaller than core's validation
/// (`str::from_utf8`, about 700 bytes), and never fails. A character cut
/// short by the end of `bytes` is left out: returns where it starts (else
/// `bytes.len()`), for text read in pieces to carry it to the next.
pub fn push(out: &mut String, bytes: &[u8]) -> usize {
    let mut at = 0;
    while let Some(&lead) = bytes.get(at) {
        let begun = at;
        at += 1;
        let (mut code, following) = match lead {
            0..=0x7F => (u32::from(lead), 0),
            0xC2..=0xDF => (u32::from(lead & 0x1F), 1),
            0xE0..=0xEF => (u32::from(lead & 0x0F), 2),
            0xF0..=0xF4 => (u32::from(lead & 0x07), 3),
            _ => (0xFFFD, 0),
        };
        for _ in 0..following {
            match bytes.get(at) {
                Some(&byte @ 0x80..=0xBF) => {
                    code = (code << 6) | u32::from(byte & 0x3F);
                    at += 1;
                }
                None => return begun,
                Some(_) => {
                    code = 0xFFFD;
                    break;
                }
            }
        }
        out.push(char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER));
    }
    bytes.len()
}

/// The parts of `text` between `separator`s, as `str::split` gives them.
/// The separator is an ASCII byte, so every part is cut at a character
/// boundary: no `char` pattern (core's searcher, about 500 bytes) and no
/// `char` iteration (`CharIndices`).
pub fn split(text: &str, separator: u8) -> impl Iterator<Item = &str> {
    let mut rest = Some(text);
    core::iter::from_fn(move || {
        let text = rest?;
        let (part, after) = match text.bytes().position(|byte| byte == separator) {
            Some(at) => (text.get(..at), text.get(at + 1..)),
            None => (Some(text), None),
        };
        rest = after;
        part
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;

    #[test]
    fn bytes_become_text() {
        let mut text = String::from("> ");
        push(&mut text, "Myst\u{e8}re \u{1F600} \u{4e2d}".as_bytes());
        assert_eq!(text, "> Myst\u{e8}re \u{1F600} \u{4e2d}");
        text.clear();
        let used = push(&mut text, b"a\xff\xc3b\xed\xa0\x80c\xe2\x82");
        assert_eq!(
            text, "a\u{FFFD}\u{FFFD}b\u{FFFD}c",
            "a stray byte, a cut sequence, a surrogate; the cut end left out"
        );
        assert_eq!(used, 8, "the cut end starts at its lead byte");
        assert_eq!(push(&mut text, b"\x82!"), 2, "a stray continuation");
    }

    #[test]
    fn parts_between_separators() {
        let parts: Vec<&str> = split("en,fr-CA,,\u{e9}", b',').collect();
        assert_eq!(parts, ["en", "fr-CA", "", "\u{e9}"]);
        assert_eq!(split("", b',').collect::<Vec<_>>(), [""]);
        assert_eq!(split("a,", b',').collect::<Vec<_>>(), ["a", ""]);
    }
}
