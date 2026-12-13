//! A short string held inline, with no allocation: keys, relations and
//! media types, compared against the names a walker knows.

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

    pub fn clear(&mut self) {
        self.length = 0;
        self.overflow = false;
    }

    pub(super) fn push(&mut self, character: char) {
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
