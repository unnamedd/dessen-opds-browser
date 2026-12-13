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

use crate::Error;

mod short;
mod values;

pub use short::{Key, Short};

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

    /// The document offset of the next byte, white space and all.
    fn here(&self) -> usize {
        usize::try_from(self.start).unwrap_or(usize::MAX) + self.position
    }

    // Small enough to inline, the refill out of line: a byte from the
    // window costs no call.
    #[inline]
    fn peek(&mut self) -> Option<u8> {
        if self.position < self.length {
            return Some(self.window[self.position]);
        }
        self.refill()
    }

    /// Reads the next window from the source (the window is used up): its
    /// first byte, or None at the end of the document or on a card error.
    #[inline(never)]
    fn refill(&mut self) -> Option<u8> {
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
        loop {
            // A window at a time, without a call per byte.
            let rest = &self.window[self.position..self.length];
            let blank = rest
                .iter()
                .take_while(|byte| matches!(byte, b' ' | b'\n' | b'\r' | b'\t'))
                .count();
            self.position += blank;
            if blank < rest.len() {
                return Some(self.window[self.position]);
            }
            self.refill()?;
        }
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
mod tests;
