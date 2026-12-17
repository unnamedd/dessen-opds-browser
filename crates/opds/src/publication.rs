//! One publication's details, read from the offset the feed index recorded
//! (or from the start of a publication document).
//!
//! Caps: a title of [`TITLE_MAX`] bytes, [`NAMES_MAX`] authors of
//! [`NAME_MAX`] bytes each, a description of [`DESCRIPTION_MAX`] bytes (as
//! written, HTML and all: see [`Publication::summary`]) and
//! [`ACQUISITIONS_MAX`] acquisition links with hrefs of up to [`HREF_MAX`]
//! bytes (a download replaces another kind when they are full), each kept
//! as where it is in the document and read when it is followed
//! ([`Acquisition::href`]), as is the one cover image of `images` it
//! picks ([`Publication::cover`]), and subjects' names of [`SUBJECT_MAX`] bytes
//! in [`SUBJECTS_MAX`] bytes in all. What is
//! past a cap is left out; a cut string ends at a character boundary. The
//! worst case is about 5 KB of heap live (`tests/data/limits.rs`).

use alloc::string::String;
use alloc::vec::Vec;

use crate::json::{Key, Reader, Source};
use crate::metadata;
use crate::text;
use crate::vocabulary::{Link, Wanted, localized, names, read_link};
use crate::{Error, json};

mod subjects;

pub use subjects::Subjects;

mod cover;

pub use cover::{COVER_HEIGHT, COVER_SLOTS, cover_key};

mod acquisition;

pub use acquisition::{Acquisition, Kind, Offer};

pub const TITLE_MAX: usize = 256;
pub const NAME_MAX: usize = 96;
pub const NAMES_MAX: usize = 6;
pub const DESCRIPTION_MAX: usize = 2048;
pub const ACQUISITIONS_MAX: usize = 3;
/// The longest acquisition href kept: a longer one is left out.
pub const HREF_MAX: usize = 512;
/// The longest short field kept (language, publisher, date, identifier).
pub const FIELD_MAX: usize = 128;
/// The longest subject's name kept, the most bytes of them in all, and the
/// most subjects.
pub const SUBJECT_MAX: usize = 96;
pub const SUBJECTS_MAX: usize = 256;
pub const SUBJECTS_COUNT_MAX: usize = 16;

/// The members read, by name; the index says which (the metadata's first,
/// in field order).
const METADATA: [&str; 16] = [
    "title",
    "description",
    "published",
    "identifier",
    "author",
    "language",
    "publisher",
    "numberOfPages",
    "belongsTo",
    "metadata",
    "links",
    "series",
    "name",
    "position",
    "subject",
    "images",
];
const BELONGS_TO: usize = 8;
const METADATA_KEY: usize = 9;
const LINKS: usize = 10;
const SERIES: usize = 11;
const NAME: usize = 12;
const POSITION: usize = 13;
const SUBJECT: usize = 14;
const IMAGES: usize = 15;

/// A publication's details.
#[derive(Default, Debug)]
pub struct Publication {
    pub title: String,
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
    /// The first series it belongs to, and its position as written ("0.2").
    pub series: String,
    pub series_position: String,
    pub pages: Option<u32>,
    /// A URI: `urn:isbn:...` for a book with an ISBN.
    pub identifier: String,
    /// The subjects' names, a newline between two: read them through
    /// [`Publication::subjects`].
    pub subjects: String,
    /// Where each subject's link's href is in the document, in the same
    /// order, or 0 for one with none: [`Publication::subject_link`].
    pub subject_links: Vec<u32>,
    pub acquisitions: Vec<Acquisition>,
    /// Where the cover's href is (the image [`COVER_HEIGHT`] picks); 0
    /// when it has none: [`Publication::cover`] reads it.
    pub cover: u32,
    /// The cover's type says PNG; else it is a JPEG, or has no type.
    pub cover_png: bool,
}

impl Publication {
    /// Reads the publication object `reader` is at; `locale` picks a
    /// language map's translation.
    pub fn read<S: Source>(reader: &mut Reader<S>, locale: &str) -> Result<Publication, Error> {
        let mut publication = Publication {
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
        };
        while reader.next_key(&mut key) {
            let found = key.find(&METADATA);
            if found == Some(METADATA_KEY) {
                publication.metadata(reader, locale);
            } else if found == Some(LINKS) && reader.kind() == json::Kind::Array && reader.array() {
                let mut link = Link::default();
                while reader.next_item() {
                    read_link(reader, &mut link, wanted, locale);
                    publication.offer_acquisition(&link);
                }
            } else if found == Some(IMAGES) {
                (publication.cover, publication.cover_png) = cover::read(reader);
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

    /// The subjects' names, in the document's order: categories, genres.
    pub fn subjects(&self) -> Subjects<'_> {
        Subjects(&self.subjects)
    }

    /// Where the href of the link of the subject at `index` is in the
    /// document, when it has one: [`crate::feed::read_href`] reads it.
    pub fn subject_link(&self, index: usize) -> Option<u32> {
        self.subject_links.get(index).copied().filter(|&at| at != 0)
    }

    /// The first author, or "".
    pub fn author(&self) -> &str {
        self.authors.first().map_or("", String::as_str)
    }

    /// The ISBN in the identifier, if it is a `urn:isbn:`.
    pub fn isbn(&self) -> Option<String> {
        metadata::isbn(&self.identifier)
    }

    fn metadata<S: Source>(&mut self, reader: &mut Reader<S>, locale: &str) {
        if !reader.object() {
            return;
        }
        let mut key = Key::new();
        while reader.next_key(&mut key) {
            let (field, max) = match key.find(&METADATA) {
                Some(0) => (&mut self.title, TITLE_MAX),
                Some(1) => (&mut self.description, DESCRIPTION_MAX),
                Some(2) => (&mut self.published, FIELD_MAX),
                Some(3) => (&mut self.identifier, FIELD_MAX),
                Some(4) => {
                    let authors = &mut self.authors;
                    names(reader, locale, NAME_MAX, &mut |name, _| {
                        if authors.len() < NAMES_MAX {
                            authors.push(String::from(name));
                        }
                    });
                    continue;
                }
                Some(5) => {
                    let language = &mut self.language;
                    names(reader, locale, 16, &mut |code, _| {
                        if language.len() + code.len() + 2 <= FIELD_MAX {
                            if !language.is_empty() {
                                language.push_str(", ");
                            }
                            language.push_str(code);
                        }
                    });
                    continue;
                }
                Some(6) => {
                    self.publisher.clear();
                    names(reader, locale, FIELD_MAX, &mut |name, _| {
                        if self.publisher.is_empty() {
                            self.publisher.push_str(name);
                        }
                    });
                    continue;
                }
                Some(7) => {
                    self.pages = reader.integer();
                    continue;
                }
                Some(SUBJECT) => {
                    let (kept, links) = (&mut self.subjects, &mut self.subject_links);
                    names(reader, locale, SUBJECT_MAX, &mut |name, link| {
                        subjects::keep(kept, links, name, link);
                    });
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
