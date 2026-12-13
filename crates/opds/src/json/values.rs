//! A value's contents: strings decoded into the caller's buffer and cut at
//! a cap (escapes and raw UTF-8 assembled), short strings, integers, and
//! bytes or text taken as they are from a file that is not JSON.

use alloc::string::String;

use super::{Kind, Reader, Short, Source};

impl<S: Source> Reader<'_, S> {
    /// Takes the next `out.len()` bytes as they are (a file that is not
    /// JSON, read through the same window): false when it ends first or
    /// cannot be read.
    pub fn fill(&mut self, out: &mut [u8]) -> bool {
        let mut done = 0;
        while done < out.len() {
            // Refills the window when it is used up.
            if self.peek().is_none() {
                return false;
            }
            let count = (self.length - self.position).min(out.len() - done);
            out[done..done + count]
                .copy_from_slice(&self.window[self.position..self.position + count]);
            self.position += count;
            done += count;
        }
        true
    }

    /// Takes the next `length` bytes as text (a file that is not JSON):
    /// UTF-8 assembled into `out` as a string's characters are, anything
    /// invalid as U+FFFD. False when it ends first or cannot be read.
    pub fn raw_text(&mut self, out: &mut String, length: usize) -> bool {
        let end = self.here().saturating_add(length);
        while self.here() < end {
            let Some(byte) = self.peek() else {
                return false;
            };
            self.bump();
            out.push(self.character(byte));
        }
        true
    }

    /// The character a byte taken from a string starts (the rest of its
    /// UTF-8 sequence taken too); U+FFFD when it is broken.
    fn character(&mut self, byte: u8) -> char {
        let code = match byte {
            0..=0x7F => u32::from(byte),
            _ => self.utf8(byte),
        };
        char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER)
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

    /// Takes a string from its opening quote, handing each character to
    /// `sink`: escapes decoded (`\u` with surrogate pairs), UTF-8 assembled,
    /// anything invalid as U+FFFD. Allocates nothing.
    /// One copy for every caller: a `dyn` sink, not a generic one.
    pub(super) fn characters(&mut self, sink: &mut dyn FnMut(char)) -> bool {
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
    pub(super) fn skip_string(&mut self) -> bool {
        self.bump();
        loop {
            // Plain bytes, a window at a time.
            let rest = &self.window[self.position..self.length];
            let plain = rest
                .iter()
                .take_while(|&&byte| byte != b'"' && byte != b'\\')
                .count();
            self.position += plain;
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
}
