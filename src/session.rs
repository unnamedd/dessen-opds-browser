//! A catalog being browsed: the device's language and the navigation stack
//! ([`Pages`]) that every screen of the catalog shares, and the pages they
//! show. Each feed screen keeps its own [`Page`]; the stack only decides
//! which card file each page is fetched into, so a page below keeps its
//! file while deeper pages are open. A covered screen lets go of its page's
//! index ([`Session::cover`]) and reads it again from that file when it
//! shows again ([`Session::uncover`]), so the heap holds one index however
//! deep the reader goes.

use alloc::string::String;
use core::cell::RefCell;

use opds::pages::{Pages, Step};
use opds::{Error, Feed, Publication};

use crate::net::{self, Fetched};

/// One feed page on screen: its file and its index.
pub struct Page {
    pub fetched: Fetched,
    /// Empty while its screen is covered.
    pub feed: Feed,
    covered: bool,
}

/// What every screen of a catalog shares.
pub struct Session {
    /// The device's language, for language maps.
    pub locale: String,
    pages: RefCell<Pages>,
}

impl Session {
    pub fn new() -> Session {
        Session {
            locale: net::locale(),
            pages: RefCell::new(Pages::default()),
        }
    }

    /// The page at `address`, one level deeper than the page on screen.
    /// A failure leaves the stack as it was.
    pub fn open(&self, address: &str) -> Result<Page, Error> {
        self.fetch(Step::Open, address)
    }

    /// The page at `address` in place of the page on screen: the next or
    /// previous page. A failure leaves the page on screen as it was.
    pub fn replace(&self, address: &str) -> Result<Page, Error> {
        self.fetch(Step::Replace, address)
    }

    /// The page on screen was left (its screen popped).
    pub fn leave(&self) {
        self.pages.borrow_mut().back();
    }

    /// The screen showing `page` was covered by another: its index is let
    /// go (the file stays on the card) until [`Session::uncover`].
    pub fn cover(&self, page: &mut Page) {
        page.feed = Feed::default();
        page.covered = true;
    }

    /// The screen showing `page` shows again: its index is read again from
    /// its file, or the page is fetched again when a deeper page took the
    /// file. A failure takes the page off the stack (its screen then holds
    /// no page: show the problem, and open it again to retry).
    pub fn uncover(&self, page: &mut Page) -> Result<(), Error> {
        if !core::mem::take(&mut page.covered) {
            return Ok(());
        }
        let restored = match self.refetched(page) {
            Ok(false) => net::reindex(&page.fetched, &self.locale).map(|mut feed| {
                feed.compact();
                page.feed = feed;
            }),
            other => other.map(drop),
        };
        if restored.is_err() {
            self.pages.borrow_mut().back();
        }
        restored
    }

    /// A publication's details, from its offset in `page` (the page on
    /// screen). A page whose file a deeper page took is fetched again
    /// first, into `page`.
    pub fn publication(&self, page: &mut Page, offset: u32) -> Result<Publication, Error> {
        self.refetched(page)?;
        net::publication(&page.fetched, offset, &self.locale)
    }

    /// Fetches `page` (the page on screen) again, into `page`, when a deeper
    /// page took its file; whether it did.
    fn refetched(&self, page: &mut Page) -> Result<bool, Error> {
        if self.pages.borrow().top_has_file() {
            return Ok(false);
        }
        *page = self.replace(&page.fetched.requested)?;
        Ok(true)
    }

    fn fetch(&self, step: Step, address: &str) -> Result<Page, Error> {
        let (fetched, mut feed) =
            net::open(&mut self.pages.borrow_mut(), step, address, &self.locale)?;
        // Each open screen keeps its page: keep only what it uses.
        feed.compact();
        Ok(Page {
            fetched,
            feed,
            covered: false,
        })
    }
}

impl Default for Session {
    fn default() -> Session {
        Session::new()
    }
}
