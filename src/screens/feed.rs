//! A feed: its links and publications, by group, as one list: as the
//! reader nears its end, its next page is read onto it.

use alloc::string::String;

use opds::catalogs::Catalog;
use opds::{Error, RowKind, http, url, words};
use opds_browser::net;
use opds_browser::session::{Page, Session};
use xpui::prelude::*;
use xpui::{ContentUnavailable, NavigationScreen, ScrollView, present};

use super::Msg;
use super::editor::Editor;
use super::publication;
use crate::components::{FeedPart, Problem, signs_in};

/// One page of a catalog, on a screen of its own.
pub struct Feed {
    session: &'static Session,
    /// The bar's title: what was opened (the link's or the catalog's
    /// title), else the feed's own.
    title: String,
    /// What the page was opened from, and the `Accept` line it was asked
    /// with, to try again.
    address: String,
    accept: &'static str,
    page: Result<Page, Error>,
    /// Why the next page could not be read, or a book opened, last.
    notice: Option<&'static str>,
    /// The publication row the reader opened, looked up again on the
    /// card as the list shows again.
    opened: Option<usize>,
}

/// Opens the page at `address` one level deeper, on a screen of its own:
/// a feed page, or a publication's when the document is one. A page that
/// fails opens too, saying why, with Retry. Its bar says `title`, what was
/// opened, or the feed's own title when that is empty. Once Wi-Fi is
/// joined, "Opening" and the title, cut to one short line, show while it
/// loads. Stopped by the reader, nothing opens: false.
/// `accept`: `http::FEED_ACCEPT` for a feed, `http::PUB_ACCEPT` for a
/// publication's document.
pub fn open(
    session: &'static Session,
    title: &str,
    (address, accept): (&str, &'static str),
) -> bool {
    let opening = words::opening(title);
    let mut page = net::connected(&opening).and_then(|_opening| session.open(address, accept));
    if page.as_ref().is_err_and(|error| !error.is_said()) {
        return false;
    }
    if let Ok(found) = &mut page
        && found.feed.publication
    {
        if let Err(error) = publication::show(session, found, (0, 0), true) {
            session.leave();
            present(Feed::new(session, title, (address, accept), Err(error)));
        }
        return true;
    }
    present(Feed::new(session, title, (address, accept), page));
    true
}

impl Feed {
    fn new(
        session: &'static Session,
        title: &str,
        (address, accept): (&str, &'static str),
        page: Result<Page, Error>,
    ) -> Feed {
        let mut feed = Feed {
            session,
            title: String::from(title),
            address: String::from(address),
            accept,
            page,
            notice: None,
            opened: None,
        };
        feed.name();
        feed
    }

    /// Titles the screen with the feed's own title when what opened it has
    /// none: the bar says what was opened, since a feed's title repeats on
    /// every page of it.
    fn name(&mut self) {
        if self.title.is_empty()
            && let Ok(page) = &self.page
        {
            self.title.clone_from(&page.feed.title);
        }
    }

    fn content(&self) -> AnyView<'_, Msg> {
        match &self.page {
            Err(error) => Problem {
                error: *error,
                catalog: true,
            }
            .boxed(),
            Ok(page) if page.feed.is_empty() => {
                ContentUnavailable::new("Nothing Here", "This page lists no books and no links.")
                    .boxed()
            }
            Ok(page) => {
                // A few rows before the end, the next page is read.
                let feed = &page.feed;
                let more = feed.has_next().then(|| feed.len().saturating_sub(3));
                let parts = feed.parts().map(|part| FeedPart { feed, part, more });
                ScrollView::new(VStack::new(16).extend(parts)).boxed()
            }
        }
    }

    /// The line under the page: what went wrong last, else what to do.
    fn line(&self) -> Option<&'static str> {
        let page = self.page.as_ref().ok()?;
        if page.feed.is_empty() {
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
        let Some(row) = page.feed.row(index) else {
            return;
        };
        match row.kind {
            RowKind::Publication => {
                self.opened = Some(index);
                let at = (row.page, row.offset);
                if let Err(error) = publication::show(self.session, page, at, false) {
                    self.on_uncover();
                    self.notice = Some(words::problem(error).reason);
                }
            }
            RowKind::Navigation | RowKind::Heading => {
                let document = net::page_file(&page.fetched, row.page);
                let Some(address) = page.feed.href_of(&row, &document) else {
                    return;
                };
                let title = page.feed.title_of(&row);
                // As for a book: the rows are on the card, and go before the
                // next page is read, so the two never share the heap. The
                // list itself goes as the screen is covered (`on_cover`),
                // after XPUI has seen where focus was.
                page.feed.release();
                if !open(self.session, &title, (&address, http::FEED_ACCEPT)) {
                    self.on_uncover();
                }
            }
            RowKind::Other => {}
        }
    }

    /// The list's next page, read onto its end; a failure says why on the
    /// line, and is tried again when the reader comes near the end again.
    fn more(&mut self) {
        let Ok(page) = &mut self.page else {
            return;
        };
        self.notice = match self.session.more(page) {
            Ok(()) => None,
            Err(error) if error.is_said() => Some(words::problem(error).reason),
            Err(_) => self.notice,
        };
    }

    /// The catalog browsed, as saved, with where it is in the list: when it
    /// is still the one this page is on (Edit Server may have deleted it).
    fn catalog(&self) -> Option<(usize, Catalog)> {
        let index = self.session.catalog();
        let mut catalogs = net::load_catalogs().catalogs;
        let catalog = (index < catalogs.len()).then(|| catalogs.swap_remove(index))?;
        url::same_origin(&catalog.url, &self.address).then_some((index, catalog))
    }

    /// Opens Edit Server for the catalog browsed, to sign in.
    fn edit_server(&self) {
        if let Some((index, catalog)) = self.catalog() {
            present(Editor::edit(index, &catalog));
        }
    }

    /// Back from Edit Server: signs in as it is saved now, and opens the
    /// page again.
    fn sign_in_again(&mut self) {
        if let Some((_, catalog)) = self.catalog() {
            self.session.sign_in(&catalog);
        }
        self.retry();
    }

    /// Opens the page again, after it failed; stopped by the reader, the
    /// screen stays as it was.
    fn retry(&mut self) {
        if self.page.is_err() {
            let page = net::connected("Loading")
                .and_then(|_loading| self.session.open(&self.address, self.accept));
            if page.as_ref().is_err_and(|error| !error.is_said()) {
                return;
            }
            self.page = page;
            self.name();
        }
    }
}

impl Screen for Feed {
    type Message = Msg;

    fn body(&self) -> impl View<Msg> {
        let screen = NavigationScreen::new(self.content()).title(self.title.as_str());
        match self.line() {
            Some(line) => screen.hint(line),
            None => screen,
        }
    }

    fn update(&mut self, message: Msg) {
        match message {
            Msg::Open(index) => self.choose(index),
            Msg::More => self.more(),
            Msg::Retry => self.retry(),
            Msg::SignIn => self.edit_server(),
            _ => {}
        }
    }

    /// A screen over this one: let go of the chunk of rows it holds, so the
    /// heap holds one however deep the reader goes.
    fn on_cover(&mut self) {
        if let Ok(page) = &mut self.page {
            self.session.cover(page);
        }
    }

    /// Shows again: the list is as it was, or its first page is read
    /// again when a deeper page took its file. If that fails the page is off the stack: the screen says why, and
    /// Retry opens it again. Back from Edit Server over a refused sign-in,
    /// the page is opened again as the server is saved now.
    fn on_uncover(&mut self) {
        match &mut self.page {
            Ok(page) => match self.session.uncover(page) {
                // Back from a publication: a download may have put it on
                // the card.
                Ok(()) => {
                    if let Some(index) = self.opened.take() {
                        self.session.recheck(page, index);
                    }
                }
                Err(error) => {
                    self.address.clone_from(&page.fetched.requested);
                    self.page = Err(error);
                }
            },
            Err(error) if signs_in(*error) => self.sign_in_again(),
            Err(_) => {}
        }
    }

    fn on_exit(&mut self) {
        if self.page.is_ok() {
            self.session.leave();
        }
    }
}
