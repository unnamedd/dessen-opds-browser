//! One publication's details, read from the offset the feed index recorded
//! (or from the start of a publication document).
//!
//! Caps: a title or subtitle of [`TITLE_MAX`] bytes, [`NAMES_MAX`] authors
//! and [`NAMES_MAX`] subjects of [`NAME_MAX`] bytes each, a description of
//! [`DESCRIPTION_MAX`] bytes (as written, HTML and all: see
//! [`Publication::summary`]), [`ACQUISITIONS_MAX`] acquisition links (a
//! download replaces another kind when they are full) and [`IMAGES_MAX`]
//! images the firmware can decode, both with hrefs of up to [`HREF_MAX`]
//! bytes. What is past a cap is left out; a cut string ends at a character
//! boundary. The worst case is about 8 KB of heap live
//! (`tests/data/limits.rs`), 12 KB with the device heap's holes.

use alloc::string::String;
use alloc::vec::Vec;

use crate::json::{Key, Reader, Source};
use crate::metadata;
use crate::text;
use crate::url;
use crate::vocabulary::{Access, Link, Wanted, localized, names, read_link, relation};
use crate::{Error, json};

pub const TITLE_MAX: usize = 256;
pub const NAME_MAX: usize = 96;
pub const NAMES_MAX: usize = 6;
pub const DESCRIPTION_MAX: usize = 2048;
pub const ACQUISITIONS_MAX: usize = 3;
pub const IMAGES_MAX: usize = 2;
/// The longest acquisition or cover href kept: a longer one is left out.
pub const HREF_MAX: usize = 512;
/// The longest short field kept (language, publisher, date, identifier).
pub const FIELD_MAX: usize = 128;

/// The members read, by name; the index says which (the metadata's first,
/// in field order).
const METADATA: [&str; 17] = [
    "title",
    "subtitle",
    "description",
    "published",
    "identifier",
    "author",
    "subject",
    "language",
    "publisher",
    "numberOfPages",
    "belongsTo",
    "metadata",
    "links",
    "images",
    "series",
    "name",
    "position",
];
const BELONGS_TO: usize = 10;
const METADATA_KEY: usize = 11;
const LINKS: usize = 12;
const IMAGES: usize = 13;
const SERIES: usize = 14;
const NAME: usize = 15;
const POSITION: usize = 16;

/// How a link acquires the publication.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    OpenAccess,
    /// `acquisition`: OPDS's catch-all, fetched like open access.
    Acquisition,
    Borrow,
    Subscribe,
    Buy,
    /// A sample or preview: part of the book.
    Sample,
}

/// One acquisition link.
#[derive(Clone, Debug)]
pub struct Acquisition {
    pub kind: Kind,
    /// Absolute.
    pub href: String,
    pub media_type: String,
    /// The href leads to another document (a license, a publication), not
    /// the book.
    pub indirect: bool,
    /// The value as written, a space, the currency ("2.99 EUR"); or empty.
    pub price: String,
    /// What the link allows, by the one rule ([`Link::access`]).
    access: Access,
}

impl Acquisition {
    /// What the reader can do with this link here.
    pub fn access(&self) -> Access {
        self.access
    }
}

/// One image link (a cover), as the feed declares it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    /// Absolute.
    pub href: String,
    pub media_type: String,
    /// As declared; 0 when not given. Feeds get these wrong (the test
    /// catalog swaps width and height), so they only rank candidates.
    pub width: u32,
    pub height: u32,
}

/// Whether an image can be decoded (JPEG, PNG, GIF and BMP; not WebP,
/// AVIF or JPEG XL): by its media type, or by the href's extension when the
/// feed gives no type.
fn decodable(media_type: &[u8], href: &str) -> bool {
    const TYPES: [&[u8]; 4] = [b"image/jpeg", b"image/png", b"image/gif", b"image/bmp"];
    const EXTENSIONS: [&[u8]; 5] = [b"jpg", b"jpeg", b"png", b"gif", b"bmp"];
    if !media_type.is_empty() {
        return TYPES
            .iter()
            .any(|known| media_type.eq_ignore_ascii_case(known));
    }
    let path = href.as_bytes();
    let path = &path[..path
        .iter()
        .position(|&byte| byte == b'?' || byte == b'#')
        .unwrap_or(path.len())];
    let extension = &path[path
        .iter()
        .rposition(|&byte| byte == b'.' || byte == b'/')
        .map_or(path.len(), |dot| dot + 1)..];
    path.len() > extension.len()
        && path[path.len() - extension.len() - 1] == b'.'
        && EXTENSIONS
            .iter()
            .any(|known| extension.eq_ignore_ascii_case(known))
}

/// A publication's details.
#[derive(Default, Debug)]
pub struct Publication {
    pub title: String,
    pub subtitle: String,
    pub authors: Vec<String>,
    /// As written (it may be HTML): show it through [`Publication::summary`].
    pub description: String,
    /// The description was longer than [`DESCRIPTION_MAX`] and was cut.
    pub description_cut: bool,
    /// The language codes, joined with ", " ("fr, en").
    pub language: String,
    pub publisher: String,
    /// As written: a date ("1864-01-01") or a year.
    pub published: String,
    pub subjects: Vec<String>,
    /// The first series it belongs to, and its position as written ("0.2").
    pub series: String,
    pub series_position: String,
    pub pages: Option<u32>,
    /// A URI: `urn:isbn:...` for a book with an ISBN.
    pub identifier: String,
    /// The first [`IMAGES_MAX`] covers the firmware can decode, in document
    /// order: pick one with [`Publication::thumbnail`].
    pub images: Vec<Image>,
    pub acquisitions: Vec<Acquisition>,
}

impl Publication {
    /// Reads the publication object `reader` is at. `base` is the URL of the
    /// document, `locale` picks a language map's translation.
    pub fn read<S: Source>(
        reader: &mut Reader<S>,
        base: &str,
        locale: &str,
    ) -> Result<Publication, Error> {
        let mut publication = Publication {
            images: Vec::with_capacity(IMAGES_MAX),
            acquisitions: Vec::with_capacity(ACQUISITIONS_MAX),
            ..Publication::default()
        };
        if reader.kind() != json::Kind::Object {
            return Err(reader.error().unwrap_or(Error::Malformed));
        }
        reader.object();
        let mut key = Key::new();
        let wanted = Wanted {
            href: true,
            title: 0,
            details: true,
        };
        while reader.next_key(&mut key) {
            let found = key.find(&METADATA);
            if found == Some(METADATA_KEY) {
                publication.metadata(reader, locale);
            } else if found == Some(LINKS) && reader.kind() == json::Kind::Array && reader.array() {
                let mut link = Link::default();
                while reader.next_item() {
                    read_link(reader, &mut link, wanted, locale);
                    publication.offer_acquisition(&mut link, base);
                }
            } else if found == Some(IMAGES) && reader.kind() == json::Kind::Array && reader.array()
            {
                let mut link = Link::default();
                while reader.next_item() {
                    read_link(reader, &mut link, wanted, locale);
                    if !link.href.is_empty()
                        && link.href.len() <= HREF_MAX
                        && publication.images.len() < IMAGES_MAX
                        && decodable(link.media_type.head(), &link.href)
                    {
                        publication.images.push(Image {
                            href: url::resolve(base, &link.href),
                            media_type: link.media_type.to_ascii_string(),
                            width: link.width,
                            height: link.height,
                        });
                    }
                }
            } else {
                reader.skip();
            }
        }
        if let Some(error) = reader.error() {
            return Err(error);
        }
        Ok(publication)
    }

    /// The description as plain paragraphs of at most `max` bytes, ending
    /// with an ellipsis when it was cut (here or by [`DESCRIPTION_MAX`]).
    pub fn summary(&self, max: usize) -> String {
        text::plain(&self.description, max, self.description_cut)
    }

    /// The year it was published ("1864"), or "".
    pub fn year(&self) -> &str {
        text::year(&self.published)
    }

    /// The image to show as a cover `height` pixels tall: the smallest at
    /// least that tall (the least to fetch and scale down), else the
    /// tallest; one of unknown size only when no other is there. None
    /// without a decodable image.
    pub fn thumbnail(&self, height: u32) -> Option<&Image> {
        let rank = |image: &&Image| match image.height {
            0 => (2, 0),
            tall if tall >= height => (0, tall),
            short => (1, u32::MAX - short),
        };
        self.images.iter().min_by_key(rank)
    }

    /// The first author, or "".
    pub fn author(&self) -> &str {
        self.authors.first().map_or("", String::as_str)
    }

    /// The ISBN in the identifier, if it is a `urn:isbn:`.
    pub fn isbn(&self) -> Option<String> {
        metadata::isbn(&self.identifier)
    }

    /// The link to download: open access before the catch-all.
    pub fn download(&self) -> Option<&Acquisition> {
        let mut downloads = self
            .acquisitions
            .iter()
            .filter(|acquisition| acquisition.access() == Access::Download);
        let first = downloads.clone().next();
        downloads
            .find(|acquisition| acquisition.kind == Kind::OpenAccess)
            .or(first)
    }

    /// What the reader can do with it here: the most any link offers.
    pub fn access(&self) -> Access {
        self.acquisitions
            .iter()
            .map(Acquisition::access)
            .max()
            .unwrap_or(Access::None)
    }

    fn offer_acquisition(&mut self, link: &mut Link, base: &str) {
        let bits = link.relations;
        let kind = if bits & relation::OPEN_ACCESS != 0 {
            Kind::OpenAccess
        } else if bits & relation::ACQUISITION != 0 {
            Kind::Acquisition
        } else if bits & relation::BORROW != 0 {
            Kind::Borrow
        } else if bits & relation::SUBSCRIBE != 0 {
            Kind::Subscribe
        } else if bits & relation::BUY != 0 {
            Kind::Buy
        } else if bits & relation::SAMPLE != 0 {
            Kind::Sample
        } else {
            return;
        };
        if link.href.is_empty() || link.href.len() > HREF_MAX {
            return;
        }
        let access = link.access();
        let acquisition = Acquisition {
            access,
            kind,
            href: url::resolve(base, &link.href),
            media_type: link.media_type.to_ascii_string(),
            indirect: link.indirect,
            price: core::mem::take(&mut link.price),
        };
        if self.acquisitions.len() < ACQUISITIONS_MAX {
            self.acquisitions.push(acquisition);
        } else if access == Access::Download {
            // Full: a download takes the place of the last link that is not
            // one, so the book stays downloadable.
            let other = self
                .acquisitions
                .iter_mut()
                .rev()
                .find(|known| known.access != Access::Download);
            if let Some(other) = other {
                *other = acquisition;
            }
        }
    }

    fn metadata<S: Source>(&mut self, reader: &mut Reader<S>, locale: &str) {
        if !reader.object() {
            return;
        }
        let mut key = Key::new();
        while reader.next_key(&mut key) {
            let (field, max) = match key.find(&METADATA) {
                Some(0) => (&mut self.title, TITLE_MAX),
                Some(1) => (&mut self.subtitle, TITLE_MAX),
                Some(2) => (&mut self.description, DESCRIPTION_MAX),
                Some(3) => (&mut self.published, FIELD_MAX),
                Some(4) => (&mut self.identifier, FIELD_MAX),
                Some(index @ (5 | 6)) => {
                    let list = if index == 5 {
                        &mut self.authors
                    } else {
                        &mut self.subjects
                    };
                    names(reader, locale, NAME_MAX, &mut |name| {
                        if list.len() < NAMES_MAX {
                            list.push(String::from(name));
                        }
                    });
                    continue;
                }
                Some(7) => {
                    let language = &mut self.language;
                    names(reader, locale, 16, &mut |code| {
                        if language.len() + code.len() + 2 <= FIELD_MAX {
                            if !language.is_empty() {
                                language.push_str(", ");
                            }
                            language.push_str(code);
                        }
                    });
                    continue;
                }
                Some(8) => {
                    self.publisher.clear();
                    names(reader, locale, FIELD_MAX, &mut |name| {
                        if self.publisher.is_empty() {
                            self.publisher.push_str(name);
                        }
                    });
                    continue;
                }
                Some(9) => {
                    self.pages = reader.integer();
                    continue;
                }
                Some(BELONGS_TO) if reader.kind() == json::Kind::Object && reader.object() => {
                    while reader.next_key(&mut key) {
                        if key.find(&METADATA) == Some(SERIES) && self.series.is_empty() {
                            self.series(reader, locale);
                        } else {
                            reader.skip();
                        }
                    }
                    continue;
                }
                _ => {
                    reader.skip();
                    continue;
                }
            };
            field.clear();
            let whole = localized(reader, field, max, locale);
            if max == DESCRIPTION_MAX {
                self.description_cut = !whole;
            }
        }
    }

    /// `belongsTo.series`: a name, an object `{name, position}`, or an array
    /// of either; the first is kept.
    fn series<S: Source>(&mut self, reader: &mut Reader<S>, locale: &str) {
        let array = reader.kind() == json::Kind::Array;
        if array {
            reader.array();
        }
        while !array || reader.next_item() {
            if !self.series.is_empty() {
                reader.skip();
            } else if reader.kind() == json::Kind::Object && reader.object() {
                self.series_position.clear();
                let mut key = Key::new();
                while reader.next_key(&mut key) {
                    match key.find(&METADATA) {
                        Some(NAME) => {
                            localized(reader, &mut self.series, NAME_MAX, locale);
                        }
                        Some(POSITION) => {
                            self.series_position.clear();
                            reader.text(&mut self.series_position, 16);
                        }
                        _ => reader.skip(),
                    }
                }
            } else {
                self.series_position.clear();
                reader.text(&mut self.series, NAME_MAX);
            }
            if self.series.is_empty() {
                // A position without a name says nothing.
                self.series_position.clear();
            }
            if !array {
                break;
            }
        }
    }
}
