//! A feed as one list: its title, and a row for each navigation link, group
//! heading and publication of its first page and of the pages after it
//! that the reader asked for ([`Feed::append`]), in document order.
//!
//! **The rows are on the card, not in memory.** They are kept in chunks of
//! [`CHUNK`] rows, a file each, through a [`RowStore`] the app gives;
//! memory holds one chunk, the window, read
//! again from the card when a row of another is asked for
//! ([`Feed::row`]), and the one it held before, while that is as it is on
//! the card: the rows in sight often straddle two chunks, and each frame
//! asks for them more than once. A page of 32 rows and a list of 500 cost
//! the same memory: the two chunks and the list's [`Part`]s.
//!
//! A publication row keeps only what a list shows (title, authors, what can
//! be done with it), its page, and the byte offset of its object in that
//! page's document, from which [`crate::Publication::read`] reads the
//! details again. A link (a row's, the next page's) is kept as the offset of
//! its href in the document, read again when it is followed.
//!
//! Past [`ROWS_MAX`] rows, [`PAGES_MAX`] pages or [`PARTS_MAX`] parts,
//! further rows are left out and [`Feed::more`] is set.

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;

use crate::json::{Kind, Reader, Source};
use crate::url;
use crate::vocabulary::{Access, HREF_MAX};

/// The bytes read from the document at a time to read a link again (on
/// the stack).
const HREF_WINDOW: usize = 128;

/// The href at `at` in `document` (as `Link::href_at` found it), resolved
/// against `base`; None at 0, or when it is no longer there (the file
/// changed under the index). Out of line, as are the other reads from the
/// card: their buffers are never in the frame of a caller that goes on to
/// parse a page.
#[inline(never)]
pub fn read_href(document: impl Source, at: u32, base: &str) -> Option<String> {
    if at == 0 {
        return None;
    }
    let mut window = [0; HREF_WINDOW];
    let mut reader = Reader::at(document, &mut window, at);
    let mut href = String::new();
    let whole = reader.kind() == Kind::String && reader.text(&mut href, HREF_MAX);
    (whole && !href.is_empty()).then(|| url::resolve(base, &href))
}

mod chunks;
mod kept;
mod parts;
mod reading;

pub use chunks::{Memory, RowStore};
use parts::Kept as KeptPart;
pub use parts::{Part, Parts};

/// The rows in a chunk, a small file.
pub const CHUNK: usize = 16;
/// The most rows a list keeps, over all its pages (32 chunks).
pub const ROWS_MAX: usize = 512;
/// The most pages a list reads, its first included.
pub const PAGES_MAX: u8 = 16;
/// The most parts (runs of one group's rows of one sort) a list keeps.
pub const PARTS_MAX: usize = 24;
/// The longest row title kept, in bytes (cut at a character boundary).
pub const TITLE_MAX: usize = 120;
/// The longest authors line kept ("A, B, C"), in bytes.
pub const AUTHORS_MAX: usize = 64;

/// The members the feed walkers read, by name; the constants say which.
const MEMBERS: [&str; 8] = [
    "metadata",
    "links",
    "navigation",
    "publications",
    "groups",
    "authentication",
    "title",
    "author",
];
const METADATA: usize = 0;
const LINKS: usize = 1;
const NAVIGATION: usize = 2;
const PUBLICATIONS: usize = 3;
const GROUPS: usize = 4;
const AUTHENTICATION: usize = 5;
const TITLE: usize = 6;
const AUTHOR: usize = 7;

/// What a row is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RowKind {
    /// A group's title, before its rows; its href, if any, is "see all".
    Heading,
    /// A link to another feed.
    Navigation,
    /// A link to something that is not OPDS 2.0 (a web page, an OPDS 1
    /// feed): shown, but it cannot be opened here.
    Other,
    /// A publication.
    Publication,
}

/// Where a piece of row text is in the window's text.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
struct Span {
    start: u16,
    end: u16,
}

/// One row of the list.
#[derive(Clone, Copy, Debug)]
pub struct Row {
    pub kind: RowKind,
    /// 0 for a page's own collections, then 1, 2... for each group of the
    /// list, counted on across its pages.
    pub group: u8,
    /// For a publication: what its acquisition links allow.
    pub access: Access,
    /// For a free publication: the card was looked at for it already, by
    /// [`Feed::mark_downloaded`].
    pub looked: bool,
    /// The page whose document holds it: 0 for the first.
    pub page: u8,
    /// Its place in the list.
    pub index: u16,
    /// For a publication: where its object starts in its page's document.
    /// For a link or a heading: where its href (a heading's "see all") is
    /// in the document, 0 when it has none.
    pub offset: u32,
    title: Span,
    detail: Span,
}

/// The chunk in memory: its rows and their text.
struct Window {
    /// Which chunk it holds; [`NONE`] before one is read.
    chunk: usize,
    /// It changed since it was read: write it back before another.
    dirty: bool,
    rows: Vec<Row>,
    text: String,
    /// The chunk the window held before, kept only while it is as it is on
    /// the card: asked for again, it is the window again, not read again.
    /// Here, not beside the window in [`Feed`], which is moved through the
    /// frames that read a page.
    before: Option<Box<Window>>,
}

/// The window holds no chunk.
const NONE: usize = usize::MAX;

/// A feed, as one list.
#[derive(Default)]
pub struct Feed {
    /// The URL the first page was fetched from: its hrefs are relative to it.
    pub base: String,
    pub title: String,
    /// Rows were left out: the list reached a cap.
    pub more: bool,
    /// The document is one publication (`application/opds-publication+json`),
    /// not a feed: read it with [`crate::Publication::read`] at offset 0.
    pub publication: bool,
    /// How many rows.
    count: usize,
    /// How many pages were read; the last one's document holds `next`.
    pages: u8,
    /// How many groups the pages read so far had.
    groups: u8,
    /// Where the last page's `next` href is in its document (0: none).
    next: u32,
    parts: Vec<KeptPart>,
    /// Boxed: a list is moved through the frames that read its first page,
    /// each holding a copy of what is not. None until a row is read, and
    /// after [`Feed::release`].
    window: RefCell<Option<Box<Window>>>,
    store: Option<Box<dyn RowStore>>,
}

impl Feed {
    /// How many rows the list has.
    pub fn len(&self) -> usize {
        self.count
    }

    /// Whether it has none.
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// How many pages it was read from.
    pub fn pages(&self) -> u8 {
        self.pages
    }

    /// Row `index`, read from the card when the window holds another chunk;
    /// None past the last, or when its chunk cannot be read.
    pub fn row(&self, index: usize) -> Option<Row> {
        self.with_row(index, |row, _, _| *row)
    }

    /// Row `index`'s title and, for a publication, its authors, joined with
    /// ", ": copied out of the window, which the next row may replace.
    pub fn texts(&self, index: usize) -> Option<(String, String)> {
        self.with_row(index, |_, title, detail| {
            (String::from(title), String::from(detail))
        })
    }

    /// `row`'s title.
    pub fn title_of(&self, row: &Row) -> String {
        self.texts(usize::from(row.index)).unwrap_or_default().0
    }

    /// `row`'s authors, joined with ", ", for a publication.
    pub fn authors_of(&self, row: &Row) -> String {
        self.texts(usize::from(row.index)).unwrap_or_default().1
    }

    /// Marks [`Access::Downloaded`] the free publications in row `index`'s
    /// chunk that `on_card(author, title)` finds on the card already, the
    /// author the first of the row's: their rows say so in place of "Free".
    /// Each is looked for once ([`Row::looked`], kept with the row), as its
    /// chunk comes into sight rather than as the page is read: a look at the
    /// card costs a file open.
    pub fn mark_downloaded(&mut self, index: usize, on_card: &mut dyn FnMut(&str, &str) -> bool) {
        if index >= self.count || !self.window_at(index / CHUNK) {
            return;
        }
        let Some(window) = self.window.get_mut().as_deref_mut() else {
            return;
        };
        let Window {
            rows, text, dirty, ..
        } = window;
        let words = |span: Span| {
            text.get(usize::from(span.start)..usize::from(span.end))
                .unwrap_or("")
        };
        for row in rows
            .iter_mut()
            .filter(|row| row.access == Access::Download && !row.looked)
        {
            // The authors are joined with ", ": the first ends at its comma.
            let author = words(row.detail).split(',').next().unwrap_or_default();
            if on_card(author, words(row.title)) {
                row.access = Access::Downloaded;
            }
            row.looked = true;
            *dirty = true;
        }
    }

    /// Row `index` is looked for on the card again by the next
    /// [`Feed::mark_downloaded`] of its chunk: a download may have put it
    /// there.
    pub fn look_again(&mut self, index: usize) {
        self.set(Some(index), |row, _| row.looked = false);
    }

    /// `look(row, title, authors)` on row `index`, the window holding its
    /// chunk.
    fn with_row<T>(&self, index: usize, look: impl FnOnce(&Row, &str, &str) -> T) -> Option<T> {
        if index >= self.count || !self.window_at(index / CHUNK) {
            return None;
        }
        let slot = self.window.borrow();
        let window = slot.as_deref()?;
        let row = window.rows.get(index % CHUNK)?;
        let text = |span: Span| {
            window
                .text
                .get(usize::from(span.start)..usize::from(span.end))
                .unwrap_or("")
        };
        Some(look(row, text(row.title), text(row.detail)))
    }

    /// Where a navigation row leads, or a heading's "see all": absolute,
    /// read from `document`, its page's.
    pub fn href_of(&self, row: &Row, document: impl Source) -> Option<String> {
        let at = if self.links_to(row) { row.offset } else { 0 };
        read_href(document, at, &self.base_of(row.page)?)
    }

    /// The URL of page `page`, which its relative links resolve against.
    #[inline(never)]
    pub fn base_of(&self, page: u8) -> Option<String> {
        if page == 0 {
            return Some(self.base.clone());
        }
        let mut url = String::new();
        let store = self.store.as_deref()?;
        chunks::read_text(store, chunks::base_key(page), usize::MAX, &mut url, 0)?;
        Some(url)
    }

    /// Whether a row leads somewhere (a navigation link, a heading's "see
    /// all"), without reading where: [`Feed::href_of`] does.
    pub fn links_to(&self, row: &Row) -> bool {
        row.kind != RowKind::Publication && row.offset != 0
    }

    /// Whether the list goes on, on a next page it may still read: the last
    /// page has a `next`, and no cap is reached.
    pub fn has_next(&self) -> bool {
        self.next != 0 && !self.more && self.pages < PAGES_MAX
    }

    /// The next page, read from `document`, the last page's (page
    /// [`Feed::pages`] - 1).
    pub fn next(&self, document: impl Source) -> Option<String> {
        read_href(
            document,
            self.next,
            &self.base_of(self.pages.checked_sub(1)?)?,
        )
    }

    /// The heap the list holds: its window and the chunk before, parts,
    /// title and URL (the rows are on the card).
    pub fn memory(&self) -> usize {
        let held = |window: &Window| {
            size_of::<Window>() + window.rows.capacity() * size_of::<Row>() + window.text.capacity()
        };
        let slot = self.window.borrow();
        slot.as_deref().map_or(0, |window| {
            held(window) + window.before.as_deref().map_or(0, held)
        }) + self.parts.capacity() * size_of::<KeptPart>()
            + self.title.capacity()
            + self.base.capacity()
    }

    /// Lets go of the window's memory, the rows staying on the card: a
    /// covered screen keeps its list this way, read back when it shows.
    pub fn release(&mut self) {
        self.forget_before();
        if self.flush() {
            *self.window.get_mut() = None;
        }
    }
}

impl Feed {
    /// Lets go of the chunk kept before the window's.
    fn forget_before(&mut self) {
        if let Some(window) = self.window.get_mut() {
            window.before = None;
        }
    }
}

impl Row {
    fn new(kind: RowKind, group: u8) -> Row {
        Row {
            kind,
            group,
            access: Access::None,
            looked: false,
            page: 0,
            index: 0,
            offset: 0,
            title: Span::default(),
            detail: Span::default(),
        }
    }
}
