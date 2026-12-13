//! What feeds and publications share: link objects and their relations,
//! language maps, and names given as a string, an object or an array.

use alloc::string::String;

use crate::json::{Key, Kind, Reader, Short, Source};

mod names;

pub use names::names;

/// Relations, as bits: a link can have several (`rel` may be an array).
pub mod relation {
    pub const SELF: u16 = 1;
    pub const NEXT: u16 = 1 << 1;
    pub const PREVIOUS: u16 = 1 << 2;
    pub const OPEN_ACCESS: u16 = 1 << 3;
    pub const ACQUISITION: u16 = 1 << 4;
    pub const BORROW: u16 = 1 << 5;
    pub const SUBSCRIBE: u16 = 1 << 6;
    pub const BUY: u16 = 1 << 7;
    pub const SAMPLE: u16 = 1 << 8;
    /// Every relation that acquires the publication (a sample does not).
    pub const ACQUIRING: u16 = OPEN_ACCESS | ACQUISITION | BORROW | SUBSCRIBE | BUY;

    /// Relation names and their bits: OPDS 2.0's, then the short names
    /// and OPDS 1 aliases the firmware's `opdsAcquisitionRank` reads.
    const NAMES: &[(&[u8], u16)] = &[
        (b"self", SELF),
        (b"next", NEXT),
        (b"previous", PREVIOUS),
        (b"prev", PREVIOUS),
        (b"open-access", OPEN_ACCESS),
        (b"download", OPEN_ACCESS),
        (b"acquisition", ACQUISITION),
        (b"borrow", BORROW),
        (b"subscribe", SUBSCRIBE),
        (b"buy", BUY),
        (b"sample", SAMPLE),
        (b"preview", SAMPLE),
    ];
    /// The acquisition relations OPDS writes as URIs.
    const URI: &[u8] = b"http://opds-spec.org/acquisition";

    /// The bit of one relation name; 0 for any other.
    pub fn of(name: &[u8]) -> u16 {
        let (short, acquiring) = match name.strip_prefix(URI) {
            Some(b"") => return ACQUISITION,
            Some(rest) => match rest.strip_prefix(b"/") {
                Some(rest) => (rest, true),
                None => return 0,
            },
            None => (name, false),
        };
        let bit = NAMES
            .iter()
            .find(|(known, _)| *known == short)
            .map_or(0, |&(_, bit)| bit);
        if acquiring {
            bit & (ACQUIRING | SAMPLE)
        } else {
            bit
        }
    }
}

/// What the reader can do with a publication's acquisition links, from
/// least to most (a publication offers the most of its links).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub enum Access {
    /// No acquisition link (or only a sample).
    #[default]
    None,
    /// Only what this app does not do: a free link to a protected (LCP)
    /// book or a format the reader cannot open.
    NotHere,
    /// Bought (`buy`): fetched as a download is, signed in, and kept only
    /// if a book comes back.
    Buy,
    /// Lent (`borrow`, `subscribe`): fetched as a download is, the same.
    Borrow,
    /// A free EPUB the reader can download here, or a publication document
    /// that leads to one.
    Download,
    /// A free EPUB on the card already, where a download put it: never read
    /// from a feed, only set on its row ([`Feed::mark_downloaded`]).
    ///
    /// [`Feed::mark_downloaded`]: crate::Feed::mark_downloaded
    Downloaded,
}

/// The longest href kept (a longer link is dropped). The firmware takes
/// URLs of up to 1024 bytes; 512 halves what a page can hold in links.
pub const HREF_MAX: usize = 512;
/// The longest media type compared (an LCP license's is 45 bytes).
pub type MediaType = Short<48>;

/// Whether `media_type` (parameters ignored) is an EPUB.
pub fn is_epub(media_type: &[u8]) -> bool {
    let name = media_type.split(|&byte| byte == b';').next().unwrap_or(&[]);
    name.trim_ascii()
        .eq_ignore_ascii_case(b"application/epub+zip")
}

/// One link object, as much of it as the caller asked for.
#[derive(Default)]
pub struct Link {
    pub relations: u16,
    pub media_type: MediaType,
    /// Empty when not asked for or longer than [`HREF_MAX`].
    pub href: String,
    /// Where the href's value is in the document, when it was read whole.
    pub at: u32,
    /// Only when asked for (a navigation link's label).
    pub title: String,
    /// `properties.indirectAcquisition`: the href is a document that leads
    /// to the publication, not the publication.
    pub indirect: bool,
    /// Where its `properties` object is in the document: 0 when it has
    /// none.
    pub properties: u32,
}

/// The media type of a publication document.
const PUBLICATION: &str = "opds-publication";

impl Link {
    /// Where its href is in the document: 0 when it has none (no value
    /// starts at 0), or it is longer than [`HREF_MAX`].
    pub fn href_at(&self) -> u32 {
        if self.href.is_empty() { 0 } else { self.at }
    }

    /// What this link offers, if it acquires the publication: what its
    /// relation says, as OPDS names it; a free link only in an EPUB or a
    /// publication document.
    pub fn access(&self) -> Access {
        let bits = self.relations;
        if bits & relation::ACQUIRING == 0 {
            Access::None
        } else if bits & relation::BUY != 0 {
            Access::Buy
        } else if bits & (relation::BORROW | relation::SUBSCRIBE) != 0 {
            Access::Borrow
        } else if self.opens() || self.is_document() {
            Access::Download
        } else {
            Access::NotHere
        }
    }

    /// Whether it leads to an EPUB itself, which the reader opens.
    pub fn opens(&self) -> bool {
        is_epub(self.media_type.head()) && !self.indirect
    }

    /// Whether it leads to a publication document, read as one is.
    pub fn is_document(&self) -> bool {
        self.media_type.has(PUBLICATION)
    }
}

/// What to keep of a link besides its relations and type.
#[derive(Clone, Copy)]
pub struct Wanted {
    pub href: bool,
    pub title: usize,
}

/// Reads one link object into `link`, emptied first: one `Link` serves a
/// whole list, its strings allocated once.
pub fn read_link<S: Source>(reader: &mut Reader<S>, link: &mut Link, wanted: Wanted, locale: &str) {
    link.relations = 0;
    link.media_type.clear();
    link.href.clear();
    link.title.clear();
    link.indirect = false;
    link.properties = 0;
    if !reader.object() {
        return;
    }
    let mut key = Key::new();
    let mut name = MediaType::new();
    while reader.next_key(&mut key) {
        match key.find(&LINK) {
            Some(0) => {
                let array = reader.kind() == Kind::Array;
                if array {
                    reader.array();
                }
                while !array || reader.next_item() {
                    reader.short(&mut name);
                    link.relations |= relation::of(name.bytes());
                    if !array {
                        break;
                    }
                }
            }
            Some(1) => {
                reader.short(&mut link.media_type);
            }
            Some(2) if wanted.href => {
                link.at = reader.offset();
                if !reader.text(&mut link.href, HREF_MAX) {
                    link.href.clear();
                }
            }
            Some(3) if wanted.title > 0 => {
                localized(reader, &mut link.title, wanted.title, locale);
            }
            Some(4) => {
                link.properties = reader.offset();
                properties(reader, link);
            }
            _ => reader.skip(),
        }
    }
}

/// The link members read, by name (and those of its properties, and a
/// contributor's).
const LINK: [&str; 6] = [
    "rel",
    "type",
    "href",
    "title",
    "properties",
    "indirectAcquisition",
];
const HREF: usize = 2;
const INDIRECT: usize = 5;
fn properties<S: Source>(reader: &mut Reader<S>, link: &mut Link) {
    if !reader.object() {
        return;
    }
    let mut key = Key::new();
    while reader.next_key(&mut key) {
        if key.find(&LINK) == Some(INDIRECT) {
            link.indirect = reader.kind() == Kind::Array || reader.kind() == Kind::Object;
        }
        reader.skip();
    }
}

/// Appends a string, or the best translation of a language map
/// (`{"en": "...", "fr": "..."}`): the one for `locale` (`"en"` matches
/// `"en"` and `"en-GB"`, not `"eng"`), else the first. At most `max`
/// bytes; whether the text chosen was read whole (false when cut, or when
/// there was none).
pub fn localized<S: Source>(
    reader: &mut Reader<S>,
    out: &mut String,
    max: usize,
    locale: &str,
) -> bool {
    if reader.kind() != Kind::Object {
        return reader.text(out, max);
    }
    reader.object();
    let start = out.len();
    let mut found = false;
    let mut whole = false;
    let mut matched = false;
    let mut key = Key::new();
    while reader.next_key(&mut key) {
        let language = key.bytes();
        let wanted = !locale.is_empty()
            && language.len() >= locale.len()
            && language[..locale.len()].eq_ignore_ascii_case(locale.as_bytes())
            && matches!(language.get(locale.len()), None | Some(b'-' | b'_'));
        if !found || (wanted && !matched) {
            out.truncate(start);
            whole = reader.text(out, max);
            found = whole || out.len() > start;
            matched = wanted;
        } else {
            reader.skip();
        }
    }
    whole
}

#[cfg(test)]
mod tests;
