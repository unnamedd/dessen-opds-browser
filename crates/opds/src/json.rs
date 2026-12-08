//! A JSON pull parser: the caller asks for the value it expects next and
//! skips the ones it does not want. Strings are decoded only into the buffer
//! the caller gives, cut at a cap; numbers are read as integers or as their
//! text; nothing recurses, however deep the document.
//!
//! The bytes come from a [`Source`] through a window the caller owns, so the
//! same code reads a slice in memory or a file of any size a window at a
//! time. Broken input never panics: it sets [`Reader::failed`], and every
//! later call answers "nothing more". [`Reader::error`] tells a document
//! that broke the grammar from one the card could not read.

use alloc::string::String;

use crate::Error;

/// Where a document's bytes come from: the bytes at `offset` copied into
/// `out`, how many there were (0 at the end), or None when they could not be
/// read (a card error).
pub trait Source {
    fn read_at(&mut self, offset: u32, out: &mut [u8]) -> Option<usize>;
}

impl Source for &[u8] {
    fn read_at(&mut self, offset: u32, out: &mut [u8]) -> Option<usize> {
        let rest = usize::try_from(offset)
            .ok()
            .and_then(|start| self.get(start..))
            .unwrap_or(&[]);
        let count = rest.len().min(out.len());
        out[..count].copy_from_slice(&rest[..count]);
        Some(count)
    }
}

/// What the next value is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Object,
    Array,
    String,
    Number,
    /// `true`, `false` or `null`.
    Literal,
    /// The end of the input, a byte no value starts with, or a failed reader.
    Invalid,
}

/// A short string in a fixed buffer, for keys, relations and media types:
/// one longer than `N` bytes matches nothing, though its first `N` bytes are
/// kept ([`Short::head`]).
pub struct Short<const N: usize> {
    bytes: [u8; N],
    length: usize,
    overflow: bool,
}

impl<const N: usize> Short<N> {
    #[inline(never)]
    pub const fn new() -> Self {
        Short {
            bytes: [0; N],
            length: 0,
            overflow: false,
        }
    }

    /// Whether it is exactly `name`.
    pub fn is(&self, name: &str) -> bool {
        !self.overflow && &self.bytes[..self.length] == name.as_bytes()
    }

    /// Which of `names` it is.
    #[inline(never)]
    pub fn find(&self, names: &[&str]) -> Option<usize> {
        names.iter().position(|name| self.is(name))
    }

    /// The bytes, or none when it was too long for the buffer.
    pub fn bytes(&self) -> &[u8] {
        if self.overflow {
            &[]
        } else {
            &self.bytes[..self.length]
        }
    }

    /// The first `N` bytes, even of a string that was longer: enough to
    /// classify a long media type by its start.
    pub fn head(&self) -> &[u8] {
        &self.bytes[..self.length]
    }

    /// Whether `needle` is in its first `N` bytes (a media type's `json`,
    /// `xml`).
    pub fn has(&self, needle: &str) -> bool {
        self.head()
            .windows(needle.len())
            .any(|window| window == needle.as_bytes())
    }

    /// The text as a `String`, ASCII only (media types, relations): any
    /// other character is left out; of a long one, the first `N` bytes.
    pub fn to_ascii_string(&self) -> String {
        self.head()
            .iter()
            .filter(|byte| byte.is_ascii())
            .map(|&byte| char::from(byte))
            .collect()
    }

    pub fn clear(&mut self) {
        self.length = 0;
        self.overflow = false;
    }

    fn push(&mut self, character: char) {
        let mut utf8 = [0; 4];
        for &byte in character.encode_utf8(&mut utf8).as_bytes() {
            if self.length < N {
                self.bytes[self.length] = byte;
                self.length += 1;
            } else {
                self.overflow = true;
            }
        }
    }
}

impl<const N: usize> Default for Short<N> {
    fn default() -> Self {
        Self::new()
    }
}

/// A key: the longest the walkers compare is `indirectAcquisition` (19).
pub type Key = Short<48>;

/// Reads one document from `source` through `window`.
pub struct Reader<'window, S> {
    source: S,
    window: &'window mut [u8],
    /// The document offset of `window[0]`.
    start: u32,
    position: usize,
    length: usize,
    failed: bool,
    /// The source could not be read (rather than the grammar broken).
    unreadable: bool,
}

impl<'window, S: Source> Reader<'window, S> {
    /// A reader at the start of the document.
    pub fn new(source: S, window: &'window mut [u8]) -> Self {
        Self::at(source, window, 0)
    }

    /// A reader at `offset`, where a value starts (a publication's object,
    /// as the feed index recorded it).
    pub fn at(source: S, window: &'window mut [u8], offset: u32) -> Self {
        Reader {
            source,
            window,
            start: offset,
            position: 0,
            length: 0,
            failed: false,
            unreadable: false,
        }
    }

    /// Whether the document broke the grammar somewhere, ended early, or
    /// could not be read.
    pub fn failed(&self) -> bool {
        self.failed
    }

    /// What went wrong: [`Error::Storage`] when the source could not be
    /// read, [`Error::Malformed`] when the document is broken; None when
    /// nothing did.
    pub fn error(&self) -> Option<Error> {
        if self.unreadable {
            Some(Error::Storage)
        } else {
            self.failed.then_some(Error::Malformed)
        }
    }

    /// Whether nothing but white space is left (an empty document, or a
    /// file that is not there).
    pub fn at_end(&mut self) -> bool {
        self.significant().is_none()
    }

    /// The document offset of the next value (after white space).
    pub fn offset(&mut self) -> u32 {
        self.significant();
        self.start
            .saturating_add(u32::try_from(self.position).unwrap_or(u32::MAX))
    }

    fn peek(&mut self) -> Option<u8> {
        if self.position == self.length {
            self.start = self
                .start
                .saturating_add(u32::try_from(self.length).unwrap_or(u32::MAX));
            self.position = 0;
            let read = self.source.read_at(self.start, self.window);
            self.unreadable |= read.is_none();
            self.length = read.unwrap_or(0).min(self.window.len());
        }
        self.window[..self.length].get(self.position).copied()
    }

    fn bump(&mut self) {
        self.position += 1;
    }

    fn fail(&mut self) -> bool {
        self.failed = true;
        false
    }

    /// The next byte that is not white space, not taken.
    fn significant(&mut self) -> Option<u8> {
        while let Some(byte) = self.peek() {
            if !matches!(byte, b' ' | b'\n' | b'\r' | b'\t') {
                return Some(byte);
            }
            self.bump();
        }
        None
    }

    pub fn kind(&mut self) -> Kind {
        if self.failed {
            return Kind::Invalid;
        }
        match self.significant() {
            Some(b'{') => Kind::Object,
            Some(b'[') => Kind::Array,
            Some(b'"') => Kind::String,
            Some(b'-' | b'0'..=b'9') => Kind::Number,
            Some(b't' | b'f' | b'n') => Kind::Literal,
            _ => Kind::Invalid,
        }
    }

    fn expect(&mut self, byte: u8) -> bool {
        if !self.failed && self.significant() == Some(byte) {
            self.bump();
            true
        } else {
            self.fail()
        }
    }

    /// Steps into an object, if the next value is one (else skips it and
    /// says false); then [`Reader::next_key`] until it says false.
    pub fn object(&mut self) -> bool {
        if self.kind() == Kind::Object {
            self.expect(b'{')
        } else {
            self.skip();
            false
        }
    }

    /// Steps into an array, if the next value is one (else skips it and says
    /// false); then [`Reader::next_item`] until it says false.
    pub fn array(&mut self) -> bool {
        if self.kind() == Kind::Array {
            self.expect(b'[')
        } else {
            self.skip();
            false
        }
    }

    /// Past a comma, if there is one: whether a value follows (false at
    /// `close`, which is taken, at the end, or after a failure).
    fn more(&mut self, close: u8) -> bool {
        if self.failed {
            return false;
        }
        let mut next = self.significant();
        if next == Some(b',') {
            self.bump();
            next = self.significant();
        }
        match next {
            Some(byte) if byte == close => {
                self.bump();
                false
            }
            Some(_) => true,
            None => self.fail(),
        }
    }

    /// Reads the next member's key into `key`; false at the end of the
    /// object. The caller then reads or skips the value.
    pub fn next_key<const N: usize>(&mut self, key: &mut Short<N>) -> bool {
        if !self.more(b'}') {
            return false;
        }
        key.clear();
        self.characters(&mut |character| key.push(character)) && self.expect(b':')
    }

    /// Whether the array has another element; false at its end.
    #[inline(never)]
    pub fn next_item(&mut self) -> bool {
        self.more(b']')
    }

    /// Appends a string (decoded) or a number (as written) to `out`, at most
    /// `max` bytes of it, cut at a character boundary. Anything else is
    /// skipped and leaves `out` alone. True when something was read whole.
    pub fn text(&mut self, out: &mut String, max: usize) -> bool {
        let room = out.len() + max;
        match self.kind() {
            Kind::String => {
                let mut whole = true;
                let read = self.characters(&mut |character| {
                    if out.len() + character.len_utf8() <= room {
                        out.push(character);
                    } else {
                        whole = false;
                    }
                });
                read && whole
            }
            Kind::Number => {
                while let Some(byte) = self.peek() {
                    if !matches!(byte, b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9') {
                        break;
                    }
                    if out.len() < room {
                        out.push(char::from(byte));
                    }
                    self.bump();
                }
                true
            }
            _ => {
                self.skip();
                false
            }
        }
    }

    /// A string into a short buffer (a relation, a media type); anything
    /// else is skipped and leaves it empty.
    pub fn short<const N: usize>(&mut self, out: &mut Short<N>) -> bool {
        out.clear();
        if self.kind() != Kind::String {
            self.skip();
            return false;
        }
        self.characters(&mut |character| out.push(character))
    }

    /// A non-negative integer (a fraction is cut, an exponent ignored);
    /// anything else is skipped and is None.
    pub fn integer(&mut self) -> Option<u32> {
        if self.kind() != Kind::Number {
            self.skip();
            return None;
        }
        let mut value: u32 = 0;
        let mut digits = true;
        while let Some(byte) = self.peek() {
            match byte {
                b'0'..=b'9' if digits => {
                    value = value
                        .saturating_mul(10)
                        .saturating_add(u32::from(byte - b'0'));
                }
                b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-' => digits = false,
                _ => break,
            }
            self.bump();
        }
        Some(value)
    }

    /// `true` or `false`; anything else is skipped and is None.
    pub fn boolean(&mut self) -> Option<bool> {
        let value = match self.significant() {
            Some(b't') => Some(true),
            Some(b'f') => Some(false),
            _ => None,
        };
        self.skip();
        value
    }

    /// Takes a string from its opening quote, handing each character to
    /// `sink`: escapes decoded (`\u` with surrogate pairs), UTF-8 assembled,
    /// anything invalid as U+FFFD. Allocates nothing.
    /// One copy for every caller: a `dyn` sink, not a generic one.
    fn characters(&mut self, sink: &mut dyn FnMut(char)) -> bool {
        if !self.expect(b'"') {
            return false;
        }
        let mut high: u32 = 0;
        loop {
            let Some(byte) = self.peek() else {
                return self.fail();
            };
            self.bump();
            let code = match byte {
                b'"' => {
                    if high != 0 {
                        sink(char::REPLACEMENT_CHARACTER);
                    }
                    return true;
                }
                b'\\' => {
                    let Some(escape) = self.peek() else {
                        return self.fail();
                    };
                    self.bump();
                    match escape {
                        b'n' => 10,
                        b't' => 9,
                        b'r' => 13,
                        b'b' => 8,
                        b'f' => 12,
                        b'u' => {
                            let Some(unit) = self.hex4() else {
                                return self.fail();
                            };
                            match unit {
                                0xD800..=0xDBFF => {
                                    high = unit;
                                    continue;
                                }
                                0xDC00..=0xDFFF if high != 0 => {
                                    let pair = 0x10000 + ((high - 0xD800) << 10) + (unit - 0xDC00);
                                    high = 0;
                                    pair
                                }
                                // A lone low surrogate is not a character:
                                // U+FFFD, below.
                                _ => unit,
                            }
                        }
                        other => u32::from(other),
                    }
                }
                0..=0x7F => u32::from(byte),
                _ => self.utf8(byte),
            };
            if high != 0 {
                // A high surrogate without its low half.
                sink(char::REPLACEMENT_CHARACTER);
                high = 0;
            }
            sink(char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER));
        }
    }

    fn hex4(&mut self) -> Option<u32> {
        let mut unit = 0;
        for _ in 0..4 {
            let digit = char::from(self.peek()?).to_digit(16)?;
            self.bump();
            unit = unit * 16 + digit;
        }
        Some(unit)
    }

    /// The rest of a UTF-8 sequence that started with `lead`, as a code
    /// point; a broken sequence is U+FFFD (its bytes are not taken).
    fn utf8(&mut self, lead: u8) -> u32 {
        let (mut code, following) = match lead {
            0xC2..=0xDF => (u32::from(lead & 0x1F), 1),
            0xE0..=0xEF => (u32::from(lead & 0x0F), 2),
            0xF0..=0xF4 => (u32::from(lead & 0x07), 3),
            _ => return 0xFFFD,
        };
        for _ in 0..following {
            match self.peek() {
                Some(byte @ 0x80..=0xBF) => {
                    code = (code << 6) | u32::from(byte & 0x3F);
                    self.bump();
                }
                _ => return 0xFFFD,
            }
        }
        code
    }

    /// Skips a string from its opening quote without decoding it.
    fn skip_string(&mut self) -> bool {
        self.bump();
        loop {
            match self.peek() {
                None => return self.fail(),
                Some(b'"') => {
                    self.bump();
                    return true;
                }
                Some(b'\\') => {
                    self.bump();
                    if self.peek().is_none() {
                        return self.fail();
                    }
                    self.bump();
                }
                Some(_) => self.bump(),
            }
        }
    }

    /// Skips the next value, however deep, without recursion.
    pub fn skip(&mut self) {
        let mut depth: u32 = 0;
        loop {
            if self.failed {
                return;
            }
            let Some(byte) = self.significant() else {
                self.fail();
                return;
            };
            match byte {
                b'"' => {
                    if !self.skip_string() {
                        return;
                    }
                }
                b'{' | b'[' => {
                    self.bump();
                    depth += 1;
                    continue;
                }
                b'}' | b']' if depth > 0 => {
                    self.bump();
                    depth -= 1;
                }
                b',' | b':' if depth > 0 => {
                    self.bump();
                    continue;
                }
                b'-' | b'+' | b'.' | b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' => {
                    while let Some(byte) = self.peek() {
                        if !byte.is_ascii_alphanumeric() && !matches!(byte, b'-' | b'+' | b'.') {
                            break;
                        }
                        self.bump();
                    }
                }
                _ => {
                    self.fail();
                    return;
                }
            }
            if depth == 0 {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reader<'window>(
        json: &'window [u8],
        window: &'window mut [u8],
    ) -> Reader<'window, &'window [u8]> {
        Reader::new(json, window)
    }

    #[test]
    fn strings_escapes_and_caps() {
        let mut window = [0; 3];
        let json =
            br#"["A \"q\" \u00e9 \ud83d\ude00 \/", "\u00e9\u00e9\u00e9", "x\ud800y\udc00z\ud800"]"#;
        let mut reader = reader(json, &mut window);
        assert!(reader.array());
        let mut text = String::new();
        assert!(reader.next_item());
        assert!(reader.text(&mut text, 100));
        assert_eq!(text, "A \"q\" \u{e9} \u{1F600} /");
        text.clear();
        assert!(reader.next_item());
        assert!(!reader.text(&mut text, 5), "cut, so not whole");
        assert_eq!(text, "\u{e9}\u{e9}", "cut at a character boundary");
        text.clear();
        assert!(reader.next_item());
        assert!(reader.text(&mut text, 100));
        assert_eq!(
            text, "x\u{FFFD}y\u{FFFD}z\u{FFFD}",
            "lone surrogates, high, low and at the end, are U+FFFD"
        );
        assert!(!reader.next_item());
        assert!(!reader.failed());
    }

    #[test]
    fn raw_utf8_is_assembled() {
        let mut window = [0; 1];
        let json = "\"Myst\u{e8}re \u{1F600} \u{4e2d}\"".as_bytes();
        let mut text = String::new();
        assert!(reader(json, &mut window).text(&mut text, 100));
        assert_eq!(text, "Myst\u{e8}re \u{1F600} \u{4e2d}");
        let broken = b"\"a\xff\xc3b\"";
        text.clear();
        assert!(reader(broken, &mut window).text(&mut text, 100));
        assert_eq!(text, "a\u{FFFD}\u{FFFD}b");
    }

    #[test]
    fn numbers_and_literals() {
        let mut window = [0; 2];
        let json = b"[12, 0.25, -3, 1e3, true, false, null, 4.5]";
        let mut reader = reader(json, &mut window);
        assert!(reader.array());
        assert!(reader.next_item());
        assert_eq!(reader.integer(), Some(12));
        assert!(reader.next_item());
        let mut text = String::new();
        assert!(reader.text(&mut text, 8));
        assert_eq!(text, "0.25");
        assert!(reader.next_item());
        assert_eq!(reader.integer(), Some(0), "negative numbers are not counts");
        assert!(reader.next_item());
        assert_eq!(reader.integer(), Some(1));
        assert!(reader.next_item());
        assert_eq!(reader.boolean(), Some(true));
        assert!(reader.next_item());
        assert_eq!(reader.boolean(), Some(false));
        assert!(reader.next_item());
        assert_eq!(reader.boolean(), None);
        assert!(reader.next_item());
        assert_eq!(reader.boolean(), None);
        assert!(!reader.next_item());
        assert!(!reader.failed());
    }

    #[test]
    fn skips_deep_documents_without_recursion() {
        let mut json = alloc::vec::Vec::new();
        json.extend_from_slice(b"{\"deep\":");
        json.extend(core::iter::repeat_n(b'[', 100_000));
        json.extend(core::iter::repeat_n(b']', 100_000));
        json.extend_from_slice(b",\"after\":\"yes\"}");
        let mut window = [0; 64];
        let mut reader = Reader::new(json.as_slice(), &mut window);
        let mut key = Key::new();
        assert!(reader.object());
        assert!(reader.next_key(&mut key));
        assert!(key.is("deep"));
        reader.skip();
        assert!(reader.next_key(&mut key));
        assert!(key.is("after"));
        let mut text = String::new();
        reader.text(&mut text, 10);
        assert_eq!(text, "yes");
        assert!(!reader.next_key(&mut key));
        assert!(!reader.failed());
    }

    #[test]
    fn offsets_count_from_the_document_start() {
        let mut window = [0; 4];
        let json = b"  [ {\"a\":1},  {\"b\":2} ]";
        let mut reader = Reader::new(json.as_slice(), &mut window);
        assert_eq!(reader.offset(), 2);
        assert!(reader.array());
        assert!(reader.next_item());
        assert_eq!(reader.offset(), 4);
        reader.skip();
        assert!(reader.next_item());
        assert_eq!(reader.offset(), 14);
        let mut window = [0; 4];
        let mut again = Reader::at(json.as_slice(), &mut window, 14);
        let mut key = Key::new();
        assert!(again.object());
        assert!(again.next_key(&mut key));
        assert!(key.is("b"));
    }

    #[test]
    fn broken_input_fails_and_stops() {
        for json in [
            &b"{"[..],
            b"{\"a\"",
            b"{\"a\":",
            b"{\"a\":[1,",
            b"\"abc",
            b"\"\\u12",
            b"]",
            b"}",
            b"<html>",
            b"",
        ] {
            let mut window = [0; 8];
            let mut reader = Reader::new(json, &mut window);
            reader.skip();
            assert!(reader.failed(), "{json:?}");
            assert_eq!(reader.kind(), Kind::Invalid);
            assert!(!reader.next_item());
            assert!(!reader.next_key(&mut Key::new()));
        }
    }

    #[test]
    fn short_strings_overflow_to_nothing() {
        let mut window = [0; 16];
        let mut short = Short::<4>::new();
        assert!(Reader::new(&b"\"self\""[..], &mut window).short(&mut short));
        assert!(short.is("self"));
        assert!(Reader::new(&b"\"selfish\""[..], &mut window).short(&mut short));
        assert!(!short.is("self"));
        assert_eq!(short.bytes(), b"");
    }

    #[test]
    fn an_empty_window_reads_nothing() {
        let mut window = [0; 0];
        let mut reader = Reader::new(&b"[1]"[..], &mut window);
        assert_eq!(reader.kind(), Kind::Invalid);
        reader.skip();
        assert!(reader.failed());
    }
}
