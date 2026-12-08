//! A feed page: its links and publications, by group; its next and
//! previous pages and its search in the bar.

use alloc::rc::Rc;
use alloc::string::String;

use opds::{Error, RowKind, words};
use opds_browser::net;
use opds_browser::session::{Page, Session};
use xpui::prelude::*;
use xpui::{ContentUnavailable, NavigationScreen, ScrollView, present};

use super::Msg;
use super::publication::Book;
use crate::components::{FeedPart, Problem};

/// One page of a catalog, on a screen of its own.
pub struct Feed {
    session: Rc<Session>,
    /// The bar's title: the feed's own, else what opened it.
    title: String,
    /// What the page was opened from, to try again.
    address: String,
    page: Result<Page, Error>,
    /// What the last turn of page or search did, when it failed.
    notice: Option<&'static str>,
}

/// Opens the page at `address` one level deeper, on a screen of its own:
/// a feed page, or a publication's when the document is one. A page that
/// fails opens too, saying why, with Retry.
pub fn open(session: &Rc<Session>, title: &str, address: &str) {
    let page = session.open(address);
    if let Ok(page) = &page
        && page.feed.publication
    {
        match net::publication(&page.fetched, 0, &session.locale) {
            Ok(publication) => {
                present(Book::new(Rc::clone(session), publication, true));
                return;
            }
            Err(error) => {
                session.leave();
                present(Feed::new(session, title, address, Err(error)));
                return;
            }
        }
    }
    present(Feed::new(session, title, address, page));
}

impl Feed {
    fn new(session: &Rc<Session>, title: &str, address: &str, page: Result<Page, Error>) -> Feed {
        let mut feed = Feed {
            session: Rc::clone(session),
            title: String::from(title),
            address: String::from(address),
            page,
            notice: None,
        };
        feed.name();
        feed
    }

    /// Titles the screen with the feed's own title, once there is one.
    fn name(&mut self) {
        if let Ok(page) = &self.page
            && !page.feed.title.is_empty()
        {
            self.title.clone_from(&page.feed.title);
        }
    }

    fn content(&self) -> AnyElement<'_, Msg> {
        match &self.page {
            Err(error) => Problem { error: *error }.boxed(),
            Ok(page) if page.feed.rows.is_empty() => {
                ContentUnavailable::new("Nothing Here", "This page lists no books and no links.")
                    .boxed()
            }
            Ok(page) => {
                let parts = page.feed.parts().map(|part| FeedPart {
                    feed: &page.feed,
                    part,
                });
                ScrollView::new(VStack::new(16).extend(parts)).boxed()
            }
        }
    }

    /// Search, Previous and Next, as the page offers them.
    fn actions<'a>(&self) -> impl Iterator<Item = PushButton<'a, Msg>> + use<'a> {
        let offered = match &self.page {
            Ok(page) => [
                page.feed.can_search(),
                page.feed.has_previous(),
                page.feed.has_next(),
            ],
            Err(_) => [false; 3],
        };
        [
            ("Search", Msg::Search),
            ("Previous", Msg::Previous),
            ("Next", Msg::Next),
        ]
        .into_iter()
        .zip(offered)
        .filter(|&(_, shown)| shown)
        .map(|((title, message), _)| PushButton::new(title, message))
    }

    /// The line under the page: what went wrong last, else what to do.
    fn line(&self) -> Option<&'static str> {
        let page = self.page.as_ref().ok()?;
        if page.feed.rows.is_empty() {
            return None;
        }
        Some(match self.notice {
            Some(notice) => notice,
            None if page.feed.more => {
                "This page has more than the reader keeps: these are the first."
            }
            None => "Choose a book to see it, or a link to open it.",
        })
    }

    /// The row at `index` was chosen.
    fn choose(&mut self, index: usize) {
        let Ok(page) = &mut self.page else {
            return;
        };
        let Some(&row) = page.feed.rows.get(index) else {
            return;
        };
        match row.kind {
            RowKind::Publication => match self.session.publication(page, row.offset) {
                Ok(publication) => {
                    present(Book::new(Rc::clone(&self.session), publication, false));
                }
                Err(error) => self.notice = Some(words::problem(error).reason),
            },
            RowKind::Navigation | RowKind::Heading => {
                if let Some(address) = page.feed.href_of(&row) {
                    open(&self.session, page.feed.title_of(&row), &address);
                }
            }
            RowKind::Other => {}
        }
    }

    /// The next or previous page, in place of this one.
    fn turn(&mut self, next: bool) {
        let Ok(page) = &self.page else {
            return;
        };
        let address = if next {
            page.feed.next()
        } else {
            page.feed.previous()
        };
        let Some(address) = address else {
            return;
        };
        match self.session.replace(&address) {
            Ok(turned) => {
                self.page = Ok(turned);
                self.notice = None;
                self.name();
            }
            Err(error) => self.notice = Some(words::problem(error).reason),
        }
    }

    fn search(&mut self) {
        let Ok(page) = &self.page else {
            return;
        };
        let Some(query) = net::ask("Search") else {
            return;
        };
        if let Some(address) = page.feed.search(&query) {
            open(&self.session, &query, &address);
        }
    }

    /// Opens the page again, after it failed.
    fn retry(&mut self) {
        if self.page.is_err() {
            self.page = self.session.open(&self.address);
            self.name();
        }
    }
}

impl Screen for Feed {
    type Message = Msg;

    fn body(&self) -> impl Element<Msg> {
        let screen = NavigationScreen::new(self.content())
            .title(self.title.as_str())
            .toolbar(self.actions());
        match self.line() {
            Some(line) => screen.hint(line),
            None => screen,
        }
    }

    fn update(&mut self, message: Msg) {
        match message {
            Msg::Open(index) => self.choose(index),
            Msg::Next => self.turn(true),
            Msg::Previous => self.turn(false),
            Msg::Search => self.search(),
            Msg::Retry => self.retry(),
            _ => {}
        }
    }

    /// A screen over this one: let go of the page's index until it shows
    /// again, so the heap holds one index however deep the reader goes.
    fn on_cover(&mut self) {
        if let Ok(page) = &mut self.page {
            self.session.cover(page);
        }
    }

    /// Shows again: read the page again (from its file, else the network).
    /// If that fails the page is off the stack: the screen says why, and
    /// Retry opens it again.
    fn on_uncover(&mut self) {
        if let Ok(page) = &mut self.page
            && let Err(error) = self.session.uncover(page)
        {
            self.address.clone_from(&page.fetched.requested);
            self.page = Err(error);
        }
    }

    fn on_exit(&mut self) {
        if self.page.is_ok() {
            self.session.leave();
        }
    }
}
