//! A catalog being browsed: the device's language and the navigation stack
//! ([`Pages`]) that every screen of the catalog shares, and the pages they
//! show. Each feed screen keeps its own [`Page`]; the stack only decides
//! which card file each page is fetched into, so a page below keeps its
//! file while deeper pages are open. A list's rows are on the card beside
//! that file; a covered screen keeps its list there too and lets go of it
//! ([`Session::cover`]), so the heap holds one list however deep the
//! reader goes.

use alloc::boxed::Box;
use alloc::string::String;
use core::cell::{Cell, RefCell};
use core::ops::Range;

use opds::catalogs::Catalog;
use opds::feed::CHUNK;

use opds::pages::{Pages, Step};
use opds::{Error, Feed, Publication};

use crate::net::{self, Fetched, File, SignIn};

/// One feed on screen: its first page's file and its list.
pub struct Page {
    pub fetched: Fetched,
    /// Empty while its screen is covered, when it was kept on the card.
    pub feed: Feed,
    covered: bool,
    kept: bool,
}

/// The document a publication was read from, and its URL: its links are
/// read from there again when followed.
pub struct Document {
    pub file: File,
    pub base: String,
}

impl Document {
    /// Where the link whose href is `at` leads (an acquisition's, a
    /// subject's, a cover's).
    pub fn link(&self, at: u32) -> Option<String> {
        opds::feed::read_href(&self.file, at, &self.base)
    }
}

/// What every screen of a catalog shares.
pub struct Session {
    /// The device's language, for language maps: boxed, a word smaller
    /// than a `String`, which keeps the session in its heap block.
    locale: Box<str>,
    pages: RefCell<Pages>,
    /// Where the open catalog is in the saved list, for its Edit Server.
    catalog: Cell<usize>,
    /// The open catalog's sign-in, when it has one: boxed, so a catalog
    /// without one costs a word. Taken while a request uses it.
    sign_in: Cell<Option<Box<SignIn>>>,
}

impl Session {
    pub fn new() -> Session {
        Session {
            locale: net::locale().into_boxed_str(),
            pages: RefCell::new(Pages::default()),
            catalog: Cell::new(0),
            sign_in: Cell::new(None),
        }
    }

    /// `catalog`, at `index` in the saved list, is the one browsed: its
    /// requests are signed with its user name and password, if it has one.
    pub fn browse(&self, index: usize, catalog: &Catalog) {
        self.catalog.set(index);
        self.sign_in(catalog);
    }

    /// Signs in as `catalog` says from now on: after its Edit Server.
    pub fn sign_in(&self, catalog: &Catalog) {
        self.sign_in.set(SignIn::of(catalog).map(Box::new));
    }

    /// Where the open catalog is in the saved list.
    pub fn catalog(&self) -> usize {
        self.catalog.get()
    }

    /// `run` with the open catalog's sign-in: for a request (it decides
    /// whether its address may have it).
    pub fn signed<T>(&self, run: impl FnOnce(Option<&SignIn>) -> T) -> T {
        let sign_in = self.sign_in.take();
        let answer = run(sign_in.as_deref());
        self.sign_in.set(sign_in);
        answer
    }

    /// The page at `address`, one level deeper than the page on screen,
    /// asked for with the `accept` header (`http::FEED_ACCEPT` for a feed,
    /// `http::PUB_ACCEPT` for a publication's document). A failure leaves
    /// the stack as it was.
    pub fn open(&self, address: &str, accept: &'static str) -> Result<Page, Error> {
        self.fetch(Step::Open, address, accept)
    }

    /// The list's next page, read onto its end: the network sign shows
    /// while it loads. A failure leaves the list as it was.
    pub fn more(&self, page: &mut Page) -> Result<(), Error> {
        let Page { fetched, feed, .. } = page;
        let before = feed.len();
        self.signed(|sign_in| net::more(fetched, feed, &self.locale, sign_in))?;
        let rows = before..feed.len();
        mark(feed, rows);
        Ok(())
    }

    /// Row `index` of `page`, a publication the reader opened, says
    /// Downloaded if a download put it on the card while it was open.
    pub fn recheck(&self, page: &mut Page, index: usize) {
        page.feed.look_again(index);
        mark(&mut page.feed, index..index + 1);
    }

    /// The page on screen was left (its screen popped).
    pub fn leave(&self) {
        self.pages.borrow_mut().back();
    }

    /// The screen showing `page` was covered by another: its list is kept
    /// on the card and let go of (when it cannot be kept, only the chunk
    /// it holds is let go of).
    pub fn cover(&self, page: &mut Page) {
        if page.covered {
            return;
        }
        page.kept = page.feed.keep();
        if page.kept {
            page.feed = Feed::default();
        } else {
            page.feed.release();
        }
        page.covered = true;
    }

    /// The screen showing `page` shows again: its list is read back as it
    /// was kept (its first page indexed again when that fails), or, when a
    /// deeper page took its file, its first page is fetched again.
    /// A failure takes the page off the stack (its screen then holds no
    /// page: show the problem, and open it again to retry).
    pub fn uncover(&self, page: &mut Page) -> Result<(), Error> {
        if !core::mem::take(&mut page.covered) {
            return Ok(());
        }
        let restored = match self.refetched(page) {
            // Read back as kept, its rows say Downloaded as they did;
            // indexed again, they are looked up again.
            Ok(false) if core::mem::take(&mut page.kept) => match net::load(&page.fetched) {
                Some(feed) => {
                    page.feed = feed;
                    Ok(())
                }
                None => net::reindex(&page.fetched, &self.locale).map(|mut feed| {
                    let rows = 0..feed.len();
                    mark(&mut feed, rows);
                    page.feed = feed;
                }),
            },
            other => other.map(drop),
        };
        if restored.is_err() {
            self.pages.borrow_mut().back();
        }
        restored
    }

    /// A publication's details, from `offset` in the document of page
    /// `number` of `page` (the list on screen), and that document. A page
    /// whose file a deeper page took is fetched again first, into `page`.
    /// The list lets go of its rows before the publication is read, so
    /// the two never share the heap.
    pub fn publication(
        &self,
        page: &mut Page,
        number: u8,
        offset: u32,
    ) -> Result<(Publication, Document), Error> {
        self.refetched(page)?;
        let document = Document {
            file: net::page_file(&page.fetched, number),
            base: page.feed.base_of(number).ok_or(Error::Storage)?,
        };
        page.feed.release();
        let publication = net::publication(&document.file, offset, &self.locale)?;
        Ok((publication, document))
    }

    /// Fetches `page` (the page on screen) again, into `page`, when a deeper
    /// page took its file, "Loading" on the panel while it does; whether it
    /// did.
    fn refetched(&self, page: &mut Page) -> Result<bool, Error> {
        if self.pages.borrow().top_file().is_some() {
            return Ok(false);
        }
        let fetched = net::connected("Loading").and_then(|_loading| {
            self.fetch(Step::Replace, &page.fetched.requested, page.fetched.accept)
        });
        *page = fetched?;
        Ok(true)
    }

    fn fetch(&self, step: Step, address: &str, accept: &'static str) -> Result<Page, Error> {
        let (fetched, feed) = self.signed(|sign_in| {
            net::open(
                &mut self.pages.borrow_mut(),
                (step, address, accept),
                &self.locale,
                sign_in,
            )
        })?;
        let mut feed = feed;
        let rows = 0..feed.len();
        mark(&mut feed, rows);
        Ok(Page {
            fetched,
            feed,
            covered: false,
            kept: false,
        })
    }
}

/// Marks the free publications of `rows` that a download put on the card
/// already: they say Downloaded, not Free. One look at the card each, as
/// the page is read, and kept with the rows: a list read back from the card
/// is not looked at again.
fn mark(feed: &mut Feed, rows: Range<usize>) {
    let first = rows.start / CHUNK * CHUNK;
    for index in (first..rows.end).step_by(CHUNK) {
        feed.mark_downloaded(index, &mut |author, title| {
            net::downloaded(author, title).is_some()
        });
    }
}

impl Default for Session {
    fn default() -> Session {
        Session::new()
    }
}
