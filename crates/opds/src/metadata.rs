//! metadata.dev (<https://metadata.dev/docs>): the URL that looks a book up,
//! and the few fields of its answer worth showing. Reads need no key.
//!
//! `GET /books/{isbn}` answers one book (404 when unknown);
//! `GET /books?title=&author=` answers `{"books": [...]}`, of which the
//! first is kept. An error is `{"error": "..."}`. Missing values are `null`.

use alloc::string::String;
use alloc::vec::Vec;

use crate::Error;
use crate::json::{Key, Kind, Reader, Source};
use crate::{text, url};

/// Where the API is.
pub const API: &str = "https://api.metadata.dev";
/// The longest description kept (metadata.dev's go up to 6,000 characters).
pub const DESCRIPTION_MAX: usize = 2048;
pub const GENRES_MAX: usize = 6;
const FIELD_MAX: usize = 128;

/// A text field of a [`Book`], in the order of `MEMBERS`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Field {
    Title,
    Author,
    Series,
    SeriesPosition,
    Publisher,
    Published,
    Language,
    Isbn,
    /// As written (it may be HTML): show it through [`Book::summary`].
    Description,
}

/// The text a book can hold: every field at its cap, once.
const TEXT_MAX: usize = 8 * FIELD_MAX + DESCRIPTION_MAX;

/// What metadata.dev says about a book. Its text fields share one string.
#[derive(Default, Debug)]
pub struct Book {
    text: String,
    /// Where each [`Field`] is in `text`.
    spans: [(u16, u16); 9],
    /// The description was longer than [`DESCRIPTION_MAX`] and was cut.
    pub description_cut: bool,
    pub genres: Vec<String>,
    pub pages: Option<u32>,
    pub year: Option<u32>,
}

impl Book {
    /// A text field ("" when the answer had none).
    pub fn get(&self, field: Field) -> &str {
        let (start, end) = self.spans[field as usize];
        self.text
            .get(usize::from(start)..usize::from(end))
            .unwrap_or("")
    }

    /// The description as plain paragraphs of at most `max` bytes, ending
    /// with an ellipsis when it was cut.
    pub fn summary(&self, max: usize) -> String {
        text::plain(self.get(Field::Description), max, self.description_cut)
    }
}

/// The lookups to try for a book, in order: by ISBN when it has one, then
/// by title and author. Try the next only when [`falls_back`] says so.
pub fn lookups(isbn: Option<&str>, title: &str, author: &str) -> [Option<String>; 2] {
    let by_title = lookup_url(None, title, author);
    match isbn {
        Some(_) => [lookup_url(isbn, title, author), by_title],
        None => [by_title, None],
    }
}

/// Whether a failed lookup is worth the next one: an unknown ISBN answers
/// 404, which the device reports as a failure like any other, so any
/// network failure (or "not found") tries the title next.
pub fn falls_back(error: Error) -> bool {
    matches!(error, Error::Network | Error::NotFound)
}

/// The lookup for a book: by ISBN when there is one, else by title and
/// author (the author left out when unknown). None without a title or ISBN.
pub fn lookup_url(isbn: Option<&str>, title: &str, author: &str) -> Option<String> {
    let mut out = String::from(API);
    if let Some(isbn) = isbn {
        out.push_str("/books/");
        url::push_encoded(&mut out, isbn);
        return Some(out);
    }
    let title = title.trim_ascii();
    if title.is_empty() {
        return None;
    }
    out.push_str("/books?title=");
    url::push_encoded(&mut out, title);
    let author = author.trim_ascii();
    if !author.is_empty() {
        out.push_str("&author=");
        url::push_encoded(&mut out, author);
    }
    Some(out)
}

/// The ISBN in an identifier (`urn:isbn:978-0-441-01359-3`, `isbn:...`),
/// as 10 or 13 characters without hyphens or spaces.
pub fn isbn(identifier: &str) -> Option<String> {
    let identifier = identifier.trim_ascii().as_bytes();
    let rest = [&b"urn:isbn:"[..], b"isbn:"].iter().find_map(|prefix| {
        let head = identifier.get(..prefix.len())?;
        head.eq_ignore_ascii_case(prefix)
            .then(|| &identifier[prefix.len()..])
    })?;
    let mut digits = String::new();
    for &byte in rest {
        match byte {
            b'0'..=b'9' => digits.push(char::from(byte)),
            b'x' | b'X' => digits.push('X'),
            b'-' | b' ' => {}
            _ => return None,
        }
    }
    let check = digits.bytes().position(|byte| byte == b'X');
    let valid = matches!((digits.len(), check), (10, None | Some(9)) | (13, None));
    valid.then_some(digits)
}

/// Reads an answer: one book, or the first of `books`. [`Error::NotFound`]
/// for an error answer or an empty list, [`Error::BadAnswer`] for anything
/// that is not a JSON object.
pub fn read<S: Source>(reader: &mut Reader<S>) -> Result<Book, Error> {
    let mut book = Book {
        text: String::with_capacity(TEXT_MAX),
        ..Book::default()
    };
    if !reader.object() {
        return Err(match reader.error() {
            Some(Error::Storage) => Error::Storage,
            _ => Error::BadAnswer,
        });
    }
    let mut key = Key::new();
    let mut book_found = false;
    while reader.next_key(&mut key) {
        let found = key.find(&MEMBERS);
        if found == Some(BOOKS) {
            if reader.array() {
                while reader.next_item() {
                    if book_found {
                        reader.skip();
                    } else if reader.object() {
                        book_found = true;
                        while reader.next_key(&mut key) {
                            member(reader, key.find(&MEMBERS), &mut book);
                        }
                    }
                }
            }
        } else {
            book_found |= matches!(found, Some(0 | ID));
            member(reader, found, &mut book);
        }
    }
    if let Some(error) = reader.error() {
        return Err(error);
    }
    if !book_found || book.get(Field::Title).is_empty() {
        return Err(Error::NotFound);
    }
    Ok(book)
}

/// The members read, by name; the index says which field.
const MEMBERS: [&str; 14] = [
    "title",
    "author",
    "series",
    "series_position",
    "publisher",
    "published_date",
    "language",
    "isbn",
    "description",
    "page_count",
    "release_year",
    "genres",
    "books",
    "id",
];
const BOOKS: usize = 12;
const ID: usize = 13;

/// Reads the member at `index` in [`MEMBERS`] (None: one not read).
fn member<S: Source>(reader: &mut Reader<S>, index: Option<usize>, book: &mut Book) {
    let field = match index {
        Some(field @ 0..=8) => field,
        Some(9) => return book.pages = reader.integer(),
        Some(10) => return book.year = reader.integer(),
        Some(11) if reader.array() => {
            while reader.next_item() {
                let mut genre = String::new();
                if reader.kind() == Kind::String && book.genres.len() < GENRES_MAX {
                    reader.text(&mut genre, 48);
                    book.genres.push(genre);
                } else {
                    reader.skip();
                }
            }
            return;
        }
        // Not an array: `array` skipped it.
        Some(11) => return,
        _ => return reader.skip(),
    };
    let max = if field == Field::Description as usize {
        DESCRIPTION_MAX
    } else {
        FIELD_MAX
    };
    let start = book.text.len();
    if start + max > TEXT_MAX {
        // A field given again and again: the first ones are kept.
        return reader.skip();
    }
    let whole = reader.text(&mut book.text, max);
    let clamp = |at: usize| u16::try_from(at).unwrap_or(0);
    book.spans[field] = (clamp(start), clamp(book.text.len()));
    if field == Field::Description as usize {
        book.description_cut = !whole;
    }
}
