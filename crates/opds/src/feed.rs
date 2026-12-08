//! One OPDS 2.0 feed page as an index: its title and links, and a row for
//! each navigation link, group heading and publication, in document order.
//!
//! A publication row keeps only what a list shows (title, authors, what can
//! be done with it) and the byte offset of its object, from which
//! [`crate::Publication::read`] reads the details again. All row text lives
//! in one string, so a row costs 20 bytes plus its text.
//!
//! Memory is bounded and allocated once, when the index starts: room for
//! [`ROWS_MAX`] rows and [`TEXT_CAPACITY`] bytes of text (a fixed 6.5 KB,
//! so the heap never holds a growing copy beside the old one). Past
//! [`ROWS_MAX`] rows or [`TEXT_MAX`] bytes of text, further rows are left
//! out and [`Feed::more`] is set; the feed's own links (a `next` page after
//! the publications) are still read, so the next page stays reachable.

use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;

use crate::Error;
use crate::json::{Key, Kind, Reader, Source};
use crate::url;
use crate::vocabulary::{Access, HREF_MAX, Link, Wanted, localized, names, read_link, relation};

/// The most rows a page keeps (catalogs page at 20 to 50).
pub const ROWS_MAX: usize = 32;
/// The most bytes of row text (titles, authors, hrefs) a page keeps.
pub const TEXT_MAX: usize = 2 * 1024;
/// The row text allocated: [`TEXT_MAX`] and the longest row that can start
/// below it (a navigation link's title and href).
pub const TEXT_CAPACITY: usize = TEXT_MAX + TITLE_MAX + HREF_MAX;
/// The longest row title kept, in bytes (cut at a character boundary).
pub const TITLE_MAX: usize = 120;
/// The longest authors line kept ("A, B, C"), in bytes.
pub const AUTHORS_MAX: usize = 64;

/// The members the feed walkers read, by name; the constants say which.
const MEMBERS: [&str; 9] = [
    "metadata",
    "links",
    "navigation",
    "publications",
    "groups",
    "authentication",
    "title",
    "author",
    "numberOfItems",
];
const METADATA: usize = 0;
const LINKS: usize = 1;
const NAVIGATION: usize = 2;
const PUBLICATIONS: usize = 3;
const GROUPS: usize = 4;
const AUTHENTICATION: usize = 5;
const TITLE: usize = 6;
const AUTHOR: usize = 7;
const ITEMS: usize = 8;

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

/// Where a piece of row text is in [`Feed`]'s text.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
struct Span {
    start: u16,
    end: u16,
}

/// One row of the index.
#[derive(Clone, Copy, Debug)]
pub struct Row {
    pub kind: RowKind,
    /// 0 for the feed's own collections, then 1, 2... for each group.
    pub group: u8,
    /// For a publication: what its acquisition links allow.
    pub access: Access,
    /// For a publication: where its object starts in the document.
    pub offset: u32,
    title: Span,
    detail: Span,
    href: Span,
}

/// A feed page, indexed.
#[derive(Default)]
pub struct Feed {
    /// The URL the document was fetched from: every href is relative to it.
    pub base: String,
    pub title: String,
    pub rows: Vec<Row>,
    /// Rows were left out: the page had more than the caps allow.
    pub more: bool,
    /// The document is one publication (`application/opds-publication+json`),
    /// not a feed: read it with [`crate::Publication::read`] at offset 0.
    pub publication: bool,
    /// `metadata.numberOfItems`: how many there are in all pages.
    pub items: Option<u32>,
    text: String,
    next: String,
    previous: String,
    first: String,
    last: String,
    search: String,
}

impl Feed {
    /// Indexes the document `reader` is at the start of. `base` is the URL
    /// it was fetched from; `locale` picks a language map's translation.
    pub fn read<S: Source>(
        reader: &mut Reader<S>,
        base: &str,
        locale: &str,
    ) -> Result<Feed, Error> {
        let mut feed = Feed {
            base: String::from(base),
            rows: Vec::with_capacity(ROWS_MAX),
            text: String::with_capacity(TEXT_CAPACITY),
            ..Feed::default()
        };
        if reader.kind() != Kind::Object {
            return Err(reader.error().unwrap_or(Error::NotOpds));
        }
        reader.object();
        let mut key = Key::new();
        let mut collections = false;
        let mut acquisitions = false;
        let mut authentication = false;
        while reader.next_key(&mut key) {
            let found = key.find(&MEMBERS);
            collections |= matches!(found, Some(NAVIGATION | PUBLICATIONS | GROUPS));
            match found {
                Some(METADATA) => feed.metadata(reader, locale),
                Some(LINKS) => acquisitions |= feed.links(reader),
                Some(NAVIGATION) => feed.navigation(reader, 0, locale),
                Some(PUBLICATIONS) => feed.publications(reader, 0, locale),
                Some(GROUPS) => feed.groups(reader, locale),
                _ => {
                    authentication |= found == Some(AUTHENTICATION);
                    reader.skip();
                }
            }
        }
        if let Some(error) = reader.error() {
            return Err(error);
        }
        if !collections {
            if acquisitions {
                feed.publication = true;
            } else if authentication {
                return Err(Error::NeedsSignIn);
            } else {
                return Err(Error::NotOpds);
            }
        }
        Ok(feed)
    }

    /// Gives back the room the index did not fill, once it is read: a
    /// screen that keeps its page while deeper ones are open then holds
    /// what the page uses, not the fixed 6.5 KB it was read into.
    pub fn compact(&mut self) {
        self.rows.shrink_to_fit();
        self.text.shrink_to_fit();
    }

    /// A row's title.
    pub fn title_of(&self, row: &Row) -> &str {
        self.span(row.title)
    }

    /// A publication row's authors, joined with ", ".
    pub fn authors_of(&self, row: &Row) -> &str {
        self.span(row.detail)
    }

    /// Where a navigation row leads, or a heading's "see all": absolute.
    pub fn href_of(&self, row: &Row) -> Option<String> {
        self.absolute(self.span(row.href))
    }

    /// Whether a row leads somewhere (a navigation link, a heading's "see
    /// all"), without resolving where: [`Feed::href_of`] does.
    pub fn links_to(&self, row: &Row) -> bool {
        !self.span(row.href).is_empty()
    }

    /// Whether there is a next page, without resolving it.
    pub fn has_next(&self) -> bool {
        !self.next.is_empty()
    }

    /// Whether there is a previous page, without resolving it.
    pub fn has_previous(&self) -> bool {
        !self.previous.is_empty()
    }

    /// The next page.
    pub fn next(&self) -> Option<String> {
        self.absolute(&self.next)
    }

    /// The previous page.
    pub fn previous(&self) -> Option<String> {
        self.absolute(&self.previous)
    }

    /// The first page.
    pub fn first(&self) -> Option<String> {
        self.absolute(&self.first)
    }

    /// The last page.
    pub fn last(&self) -> Option<String> {
        self.absolute(&self.last)
    }

    /// Whether the feed offers a search (a templated `search` link).
    pub fn can_search(&self) -> bool {
        !self.search.is_empty()
    }

    /// The URL that searches the feed for `query`.
    pub fn search(&self, query: &str) -> Option<String> {
        if self.search.is_empty() {
            return None;
        }
        Some(url::resolve(
            &self.base,
            &url::expand(&self.search, query.trim_ascii()),
        ))
    }

    /// The rows in the parts a screen shows them in: the feed's own rows
    /// first (a feed may list its publications after its groups), then
    /// each group in order. A part is a run of one group's rows of one sort
    /// (links, or publications), the group's heading with its first run.
    pub fn parts(&self) -> Parts<'_> {
        Parts {
            rows: &self.rows,
            at: 0,
            groups: false,
        }
    }

    fn absolute(&self, href: &str) -> Option<String> {
        (!href.is_empty()).then(|| url::resolve(&self.base, href))
    }

    fn span(&self, span: Span) -> &str {
        self.text
            .get(usize::from(span.start)..usize::from(span.end))
            .unwrap_or("")
    }

    fn metadata<S: Source>(&mut self, reader: &mut Reader<S>, locale: &str) {
        if !reader.object() {
            return;
        }
        let mut key = Key::new();
        while reader.next_key(&mut key) {
            match key.find(&MEMBERS) {
                Some(TITLE) => {
                    self.title.clear();
                    localized(reader, &mut self.title, TITLE_MAX, locale);
                }
                Some(ITEMS) => self.items = reader.integer(),
                _ => reader.skip(),
            }
        }
    }

    /// The feed's links; whether one of them acquires a publication (then
    /// the document is a publication, not a feed).
    fn links<S: Source>(&mut self, reader: &mut Reader<S>) -> bool {
        let mut acquisitions = false;
        if !reader.array() {
            return false;
        }
        let wanted = Wanted {
            href: true,
            title: 0,
            details: false,
        };
        let mut link = Link::default();
        while reader.next_item() {
            read_link(reader, &mut link, wanted, "");
            acquisitions |= link.relations & relation::ACQUIRING != 0;
            let target = match link.relations {
                bits if bits & relation::NEXT != 0 => &mut self.next,
                bits if bits & relation::PREVIOUS != 0 => &mut self.previous,
                bits if bits & relation::FIRST != 0 => &mut self.first,
                bits if bits & relation::LAST != 0 => &mut self.last,
                bits if bits & relation::SEARCH != 0
                    && (link.templated || link.href.bytes().any(|byte| byte == b'{'))
                    && !link.media_type.has("xml") =>
                {
                    &mut self.search
                }
                _ => continue,
            };
            *target = core::mem::take(&mut link.href);
        }
        acquisitions
    }

    fn groups<S: Source>(&mut self, reader: &mut Reader<S>, locale: &str) {
        if !reader.array() {
            return;
        }
        let mut group: u8 = 0;
        while reader.next_item() {
            group = group.saturating_add(1);
            if !reader.object() {
                continue;
            }
            // The heading comes first, though its title may come last.
            let heading = self.push_row(Row::new(RowKind::Heading, group));
            let mut key = Key::new();
            while reader.next_key(&mut key) {
                let found = key.find(&MEMBERS);
                if found == Some(METADATA) && reader.kind() == Kind::Object && reader.object() {
                    while reader.next_key(&mut key) {
                        if key.find(&MEMBERS) == Some(TITLE) {
                            let title = self.read_span(reader, TITLE_MAX, locale);
                            self.set(heading, |row| row.title = title);
                        } else {
                            reader.skip();
                        }
                    }
                } else if found == Some(LINKS) && reader.kind() == Kind::Array && reader.array() {
                    let wanted = Wanted {
                        href: true,
                        title: 0,
                        details: false,
                    };
                    let mut link = Link::default();
                    while reader.next_item() {
                        read_link(reader, &mut link, wanted, "");
                        if link.relations & relation::SELF != 0 && heading.is_some() {
                            let href = self.push_text(&link.href);
                            self.set(heading, |row| row.href = href);
                        }
                    }
                } else if found == Some(NAVIGATION) {
                    self.navigation(reader, group, locale);
                } else if found == Some(PUBLICATIONS) {
                    self.publications(reader, group, locale);
                } else {
                    reader.skip();
                }
            }
        }
    }

    fn navigation<S: Source>(&mut self, reader: &mut Reader<S>, group: u8, locale: &str) {
        if !reader.array() {
            return;
        }
        let wanted = Wanted {
            href: true,
            title: TITLE_MAX,
            details: false,
        };
        let mut link = Link::default();
        while reader.next_item() {
            read_link(reader, &mut link, wanted, locale);
            // A long media type is classified by its start: an OPDS 1
            // `application/atom+xml;profile=opds-catalog;kind=navigation`
            // is not OPDS 2.0.
            let kind = if link.media_type.head().is_empty() || link.media_type.has("json") {
                RowKind::Navigation
            } else {
                RowKind::Other
            };
            let mark = self.text.len();
            let mut row = Row::new(kind, group);
            row.title = self.push_text(&link.title);
            row.href = self.push_text(&link.href);
            if self.push_row(row).is_none() {
                self.text.truncate(mark);
            }
        }
    }

    fn publications<S: Source>(&mut self, reader: &mut Reader<S>, group: u8, locale: &str) {
        if !reader.array() {
            return;
        }
        while reader.next_item() {
            let mut row = Row::new(RowKind::Publication, group);
            row.offset = reader.offset();
            let mark = self.text.len();
            if !reader.object() {
                continue;
            }
            let mut key = Key::new();
            while reader.next_key(&mut key) {
                let found = key.find(&MEMBERS);
                if found == Some(METADATA) && reader.kind() == Kind::Object && reader.object() {
                    while reader.next_key(&mut key) {
                        match key.find(&MEMBERS) {
                            Some(TITLE) => row.title = self.read_span(reader, TITLE_MAX, locale),
                            Some(AUTHOR) => row.detail = self.read_authors(reader, locale),
                            _ => reader.skip(),
                        }
                    }
                } else if found == Some(LINKS) && reader.kind() == Kind::Array && reader.array() {
                    let wanted = Wanted {
                        href: false,
                        title: 0,
                        details: false,
                    };
                    let mut link = Link::default();
                    while reader.next_item() {
                        read_link(reader, &mut link, wanted, "");
                        row.access = row.access.max(link.access());
                    }
                } else {
                    reader.skip();
                }
            }
            if self.push_row(row).is_none() {
                self.text.truncate(mark);
            }
        }
    }

    /// Adds a row unless a cap is reached (then marks the feed as cut);
    /// its index.
    fn push_row(&mut self, row: Row) -> Option<usize> {
        if self.more || self.rows.len() >= ROWS_MAX || self.text.len() > TEXT_MAX {
            self.more = true;
            return None;
        }
        self.rows.push(row);
        Some(self.rows.len() - 1)
    }

    fn set(&mut self, index: Option<usize>, change: impl FnOnce(&mut Row)) {
        if let Some(row) = index.and_then(|index| self.rows.get_mut(index)) {
            change(row);
        }
    }

    fn push_text(&mut self, text: &str) -> Span {
        let start = self.text.len();
        if self.more || start + text.len() > TEXT_CAPACITY {
            return Span::default();
        }
        self.text.push_str(text);
        self.span_from(start)
    }

    /// Reads a title or a language map straight into the row text.
    fn read_span<S: Source>(&mut self, reader: &mut Reader<S>, max: usize, locale: &str) -> Span {
        let start = self.text.len();
        if self.more {
            reader.skip();
            return Span::default();
        }
        localized(
            reader,
            &mut self.text,
            max.min(TEXT_CAPACITY - start),
            locale,
        );
        self.span_from(start)
    }

    fn read_authors<S: Source>(&mut self, reader: &mut Reader<S>, locale: &str) -> Span {
        let start = self.text.len();
        if self.more {
            reader.skip();
            return Span::default();
        }
        let text = &mut self.text;
        names(reader, locale, AUTHORS_MAX, &mut |name| {
            let separator = if text.len() > start { ", " } else { "" };
            let length = text.len() + separator.len() + name.len();
            if length - start <= AUTHORS_MAX && length <= TEXT_CAPACITY {
                text.push_str(separator);
                text.push_str(name);
            }
        });
        self.span_from(start)
    }

    fn span_from(&self, start: usize) -> Span {
        let clamp = |at: usize| u16::try_from(at).unwrap_or(u16::MAX);
        Span {
            start: clamp(start),
            end: clamp(self.text.len()),
        }
    }
}

/// A run of rows a screen shows together: see [`Feed::parts`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Part {
    /// The group's heading row, on the group's first run.
    pub heading: Option<usize>,
    /// The run holds publications (else links: navigation and other).
    pub publications: bool,
    /// The rows, after the heading.
    pub rows: Range<usize>,
}

/// The parts of a feed's rows: see [`Feed::parts`].
pub struct Parts<'feed> {
    rows: &'feed [Row],
    at: usize,
    /// The second pass, over the groups (the first is over group 0).
    groups: bool,
}

impl Iterator for Parts<'_> {
    type Item = Part;

    fn next(&mut self) -> Option<Part> {
        let first = loop {
            match self.rows.get(self.at) {
                None if self.groups => return None,
                None => {
                    self.groups = true;
                    self.at = 0;
                }
                Some(row) if (row.group > 0) == self.groups => break row,
                Some(_) => self.at += 1,
            }
        };
        let heading = (first.kind == RowKind::Heading).then_some(self.at);
        let start = self.at + usize::from(heading.is_some());
        let group = first.group;
        let publications = self
            .rows
            .get(start)
            .is_some_and(|row| row.group == group && row.kind == RowKind::Publication);
        let length = self.rows[start..]
            .iter()
            .take_while(|row| {
                row.group == group
                    && row.kind != RowKind::Heading
                    && (row.kind == RowKind::Publication) == publications
            })
            .count();
        self.at = start + length;
        Some(Part {
            heading,
            publications,
            rows: start..self.at,
        })
    }
}

impl Row {
    fn new(kind: RowKind, group: u8) -> Row {
        Row {
            kind,
            group,
            access: Access::None,
            offset: 0,
            title: Span::default(),
            detail: Span::default(),
            href: Span::default(),
        }
    }
}
