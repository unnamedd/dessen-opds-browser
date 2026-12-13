//! Reading pages into the list ([`Feed::index`], [`Feed::append`]): the
//! first page's title, each page's `next`, and its navigation,
//! publications and groups, each kept as a row in the window, whose text
//! goes into the window's string.

use alloc::boxed::Box;
use alloc::string::String;

use super::chunks::base_key;
use super::{
    AUTHENTICATION, AUTHOR, AUTHORS_MAX, CHUNK, Feed, GROUPS, LINKS, MEMBERS, METADATA, Memory,
    NAVIGATION, PUBLICATIONS, ROWS_MAX, Row, RowKind, RowStore, Span, TITLE, TITLE_MAX, Window,
};
use crate::Error;
use crate::json::{Key, Kind, Reader, Source};
use crate::vocabulary::{Link, Wanted, localized, names, read_link, relation};

impl Feed {
    /// Indexes the document `reader` is at the start of, its rows kept in
    /// memory: for a host, and tests. See [`Feed::index`].
    pub fn read<S: Source>(
        reader: &mut Reader<S>,
        base: &str,
        locale: &str,
    ) -> Result<Feed, Error> {
        Feed::index(reader, base, locale, Box::new(Memory::default()))
    }

    /// Indexes the document `reader` is at the start of, the list's first
    /// page, its rows kept in `store`. `base` is the URL it was fetched
    /// from; `locale` picks a language map's translation.
    pub fn index<S: Source>(
        reader: &mut Reader<S>,
        base: &str,
        locale: &str,
        store: Box<dyn RowStore>,
    ) -> Result<Feed, Error> {
        let mut feed = Feed {
            base: String::from(base),
            store: Some(store),
            ..Feed::default()
        };
        feed.page(reader, locale)?;
        Ok(feed)
    }

    /// Reads the list's next page, fetched from `base`, onto its end: the
    /// list stays as it was when it fails.
    pub fn append<S: Source>(
        &mut self,
        reader: &mut Reader<S>,
        base: &str,
        locale: &str,
    ) -> Result<(), Error> {
        let page = self.pages;
        // A page is read with one chunk in memory, as the first was.
        self.forget_before();
        let store = self.store.as_deref().ok_or(Error::Storage)?;
        if !store.write(base_key(page), base.as_bytes()) {
            return Err(Error::Storage);
        }
        let kept = (self.count, self.parts.len(), self.parts.last().copied());
        let (groups, next, more) = (self.groups, self.next, self.more);
        let read = self.page(reader, locale);
        if read.is_err() || self.publication {
            self.publication = false;
            self.parts.truncate(kept.1);
            if let (Some(last), Some(part)) = (self.parts.last_mut(), kept.2) {
                *last = part;
            }
            (self.count, self.groups, self.next, self.more) = (kept.0, groups, next, more);
            self.pages = page;
            return Err(read.err().unwrap_or(Error::NotOpds));
        }
        Ok(())
    }

    /// Reads one page onto the list: page [`Feed::pages`].
    fn page<S: Source>(&mut self, reader: &mut Reader<S>, locale: &str) -> Result<(), Error> {
        self.next = 0;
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
                Some(METADATA) if self.pages == 0 => self.metadata(reader, locale),
                Some(LINKS) => acquisitions |= self.links(reader),
                Some(NAVIGATION) => self.navigation(reader, 0, locale),
                Some(PUBLICATIONS) => self.publications(reader, 0, locale),
                Some(GROUPS) => self.groups(reader, locale),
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
                self.publication = true;
            } else if authentication {
                return Err(Error::NeedsSignIn);
            } else {
                return Err(Error::NotOpds);
            }
        }
        if !self.flush() {
            return Err(Error::Storage);
        }
        self.pages += 1;
        Ok(())
    }

    fn metadata<S: Source>(&mut self, reader: &mut Reader<S>, locale: &str) {
        if !reader.object() {
            return;
        }
        let mut key = Key::new();
        while reader.next_key(&mut key) {
            if key.find(&MEMBERS) == Some(TITLE) {
                self.title.clear();
                localized(reader, &mut self.title, TITLE_MAX, locale);
            } else {
                reader.skip();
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
        };
        let mut link = Link::default();
        while reader.next_item() {
            read_link(reader, &mut link, wanted, "");
            acquisitions |= link.relations & relation::ACQUIRING != 0;
            if link.relations & relation::NEXT != 0 {
                self.next = link.href_at();
            }
        }
        acquisitions
    }

    fn groups<S: Source>(&mut self, reader: &mut Reader<S>, locale: &str) {
        if !reader.array() {
            return;
        }
        while reader.next_item() {
            self.groups = self.groups.saturating_add(1);
            let group = self.groups;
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
                            let mut title = String::new();
                            localized(reader, &mut title, TITLE_MAX, locale);
                            self.set(heading, |row, text| row.title = push(text, &title));
                        } else {
                            reader.skip();
                        }
                    }
                } else if found == Some(LINKS) && reader.kind() == Kind::Array && reader.array() {
                    let wanted = Wanted {
                        href: true,
                        title: 0,
                    };
                    let mut link = Link::default();
                    while reader.next_item() {
                        read_link(reader, &mut link, wanted, "");
                        if link.relations & relation::SELF != 0 {
                            let at = link.href_at();
                            self.set(heading, |row, _| row.offset = at);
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
            let mut row = Row::new(kind, group);
            row.offset = link.href_at();
            self.set_text(|text| row.title = push(text, &link.title));
            self.push_row(row);
        }
    }

    fn publications<S: Source>(&mut self, reader: &mut Reader<S>, group: u8, locale: &str) {
        if !reader.array() {
            return;
        }
        while reader.next_item() {
            let mut row = Row::new(RowKind::Publication, group);
            row.offset = reader.offset();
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
            self.push_row(row);
        }
    }

    /// Adds a row to the window, the chunk it goes in, unless a cap is
    /// reached (then marks the list as cut); its index.
    fn push_row(&mut self, mut row: Row) -> Option<usize> {
        let index = self.count;
        if self.more
            || index >= ROWS_MAX
            || !self.window_at(index / CHUNK)
            || !self.part(index, &row)
        {
            self.more = true;
            return None;
        }
        row.page = self.pages;
        row.index = u16::try_from(index).unwrap_or(u16::MAX);
        let window = self.window_mut();
        // Rows of a page that failed may be past the count: dropped here.
        window.rows.truncate(index % CHUNK);
        window.rows.push(row);
        window.dirty = true;
        self.count += 1;
        Some(index)
    }

    /// The window, as [`Feed::window_at`] left it.
    fn window_mut(&mut self) -> &mut Window {
        self.window.get_mut().get_or_insert_with(Box::default)
    }

    /// `change(row, text)` on row `index` and the text of its chunk.
    pub(super) fn set(&mut self, index: Option<usize>, change: impl FnOnce(&mut Row, &mut String)) {
        let Some(index) = index.filter(|&index| self.window_at(index / CHUNK)) else {
            return;
        };
        let window = self.window_mut();
        if let Some(row) = window.rows.get_mut(index % CHUNK) {
            change(row, room(&mut window.text));
            window.dirty = true;
        }
    }

    /// `write(text)` on the text of the chunk the next row goes in, unless
    /// the list is cut; whether it was.
    fn set_text(&mut self, write: impl FnOnce(&mut String)) -> bool {
        let open = !self.more && self.window_at(self.count / CHUNK);
        if open {
            write(room(&mut self.window_mut().text));
        }
        open
    }

    /// Reads a title or a language map straight into the row text.
    fn read_span<S: Source>(&mut self, reader: &mut Reader<S>, max: usize, locale: &str) -> Span {
        let mut span = Span::default();
        let written = self.set_text(|text| {
            let start = text.len();
            localized(reader, text, max, locale);
            span = span_from(text, start);
        });
        if !written {
            reader.skip();
        }
        span
    }

    fn read_authors<S: Source>(&mut self, reader: &mut Reader<S>, locale: &str) -> Span {
        let mut span = Span::default();
        let written = self.set_text(|text| {
            let start = text.len();
            names(reader, locale, AUTHORS_MAX, &mut |name, _| {
                let separator = if text.len() > start { ", " } else { "" };
                if text.len() + separator.len() + name.len() - start <= AUTHORS_MAX {
                    text.push_str(separator);
                    text.push_str(name);
                }
            });
            span = span_from(text, start);
        });
        if !written {
            reader.skip();
        }
        span
    }
}

/// `text`, with room for one more title or authors line: grown a line at
/// a time, never doubled, so a chunk's text never asks for much more than
/// it holds.
fn room(text: &mut String) -> &mut String {
    text.reserve_exact(TITLE_MAX);
    text
}

/// `piece` put at the end of `text`; where it is.
fn push(text: &mut String, piece: &str) -> Span {
    let start = text.len();
    text.push_str(piece);
    span_from(text, start)
}

fn span_from(text: &str, start: usize) -> Span {
    let clamp = |at: usize| u16::try_from(at).unwrap_or(u16::MAX);
    Span {
        start: clamp(start),
        end: clamp(text.len()),
    }
}
