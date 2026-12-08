//! The navigation stack: the feed pages the reader went through, and the
//! card file each was fetched into, so Back reads a file instead of the
//! network.
//!
//! Each of the first [`LEVELS`] levels has two files, `feed<level>a.json`
//! and `feed<level>b.json`. A page is fetched into the file the page on
//! screen does not use, and becomes the level's page only once it is
//! indexed ([`Pages::commit`]): a failed fetch or a broken page leaves the
//! page on screen and its file as they were. Deeper levels share one more
//! pair; a page there keeps its file only until a later page takes it, and
//! Back to it says to fetch again ([`Back::Fetch`]) rather than read
//! another page's file.

use alloc::string::String;
use alloc::vec::Vec;

/// The levels with files of their own.
pub const LEVELS: u8 = 8;

/// One of the cache files.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Slot {
    /// The level, up to [`LEVELS`] (shared by every deeper level).
    pair: u8,
    /// 0 or 1: `a` or `b`.
    side: u8,
}

impl Slot {
    /// Its name in the app's folder: `feed3b.json`.
    pub fn name(self) -> [u8; 11] {
        let mut name = *b"feed0a.json";
        name[4] = b'0' + self.pair;
        name[5] = b'a' + self.side;
        name
    }
}

/// How a page is reached.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    /// One level deeper: a navigation row, a group's "see all", a search,
    /// or a catalog's first page.
    Open,
    /// In place of the page on screen: the next or previous page, a reload,
    /// or a page Back has to fetch again.
    Replace,
}

/// What Back shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Back {
    /// The page's file is still there: index it again (from
    /// [`Pages::top`]'s URL).
    Read(Slot),
    /// A deeper page took its file: fetch [`Pages::top`]'s URL again, with
    /// [`Step::Replace`].
    Fetch,
}

/// A page on the stack.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Page {
    /// What its links resolve against: the final URL when the device says,
    /// else the one asked for.
    pub url: String,
    file: Option<Slot>,
}

/// The stack, from the catalog's first page to the page on screen.
#[derive(Default, Debug)]
pub struct Pages {
    pages: Vec<Page>,
}

impl Pages {
    /// How many pages deep: 0 before a catalog is opened.
    pub fn depth(&self) -> usize {
        self.pages.len()
    }

    /// The page on screen.
    pub fn top(&self) -> Option<&Page> {
        self.pages.last()
    }

    /// The file to fetch a page into for `step`: of its level's two, the
    /// one the page on screen does not use (else one no page uses). A page
    /// below that held it loses it: it is about to be written.
    pub fn take(&mut self, step: Step) -> Slot {
        let level = match step {
            Step::Open => self.pages.len(),
            Step::Replace => self.pages.len().saturating_sub(1),
        };
        let pair = u8::try_from(level).unwrap_or(u8::MAX).min(LEVELS);
        let first = Some(Slot { pair, side: 0 });
        let side = match self.pages.last().and_then(|page| page.file) {
            Some(shown) if shown.pair == pair => 1 - shown.side,
            _ => u8::from(self.pages.iter().any(|page| page.file == first)),
        };
        let slot = Slot { pair, side };
        for page in &mut self.pages {
            if page.file == Some(slot) {
                page.file = None;
            }
        }
        slot
    }

    /// The page fetched into `file` (from [`Pages::take`]) for `step` was
    /// indexed: it is the page on screen now.
    pub fn commit(&mut self, step: Step, url: String, file: Slot) {
        let page = Page {
            url,
            file: Some(file),
        };
        match (step, self.pages.last_mut()) {
            (Step::Replace, Some(top)) => *top = page,
            _ => self.pages.push(page),
        }
    }

    /// Whether the page on screen still holds its file: false once a
    /// deeper page took it (it must be fetched again before it is read).
    pub fn top_has_file(&self) -> bool {
        self.pages.last().is_some_and(|page| page.file.is_some())
    }

    /// Leaves the page on screen; what to show instead, None when that was
    /// the catalog's first page.
    pub fn back(&mut self) -> Option<Back> {
        self.pages.pop();
        let top = self.pages.last()?;
        Some(top.file.map_or(Back::Fetch, Back::Read))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(slot: Slot) -> String {
        String::from(core::str::from_utf8(&slot.name()).unwrap())
    }

    /// Opens or replaces a page, as the app does when indexing succeeds.
    fn go(pages: &mut Pages, step: Step, url: &str) -> String {
        let slot = pages.take(step);
        pages.commit(step, String::from(url), slot);
        name(slot)
    }

    #[test]
    fn pages_alternate_two_files_and_commit_only_when_indexed() {
        let mut pages = Pages::default();
        assert!(!pages.top_has_file(), "no page");
        assert_eq!(pages.back(), None);
        assert_eq!(go(&mut pages, Step::Open, "home"), "feed0a.json");
        assert_eq!(go(&mut pages, Step::Open, "list"), "feed1a.json");
        assert_eq!(
            go(&mut pages, Step::Replace, "list2"),
            "feed1b.json",
            "the next page"
        );
        // A fetch that fails is never committed: the page on screen keeps
        // its file, and the next try uses the other one again.
        assert_eq!(name(pages.take(Step::Replace)), "feed1a.json");
        assert_eq!(go(&mut pages, Step::Replace, "list3"), "feed1a.json");
        assert_eq!(pages.top().unwrap().url, "list3");
        assert_eq!(pages.depth(), 2);
        assert_eq!(
            pages.back().map(|back| match back {
                Back::Read(slot) => name(slot),
                Back::Fetch => String::from("fetch"),
            }),
            Some(String::from("feed0a.json"))
        );
        assert_eq!(pages.top().unwrap().url, "home");
        assert_eq!(
            go(&mut pages, Step::Open, "other"),
            "feed1a.json",
            "level 1 is free again"
        );
        assert_eq!(pages.back(), Some(Back::Read(Slot { pair: 0, side: 0 })));
        assert_eq!(pages.back(), None, "out of the catalog");
        assert_eq!(pages.depth(), 0);
    }

    #[test]
    fn deep_levels_share_a_pair_and_fetch_again() {
        let mut pages = Pages::default();
        let names: Vec<String> = (0..12)
            .map(|level| go(&mut pages, Step::Open, &alloc::format!("p{level}")))
            .collect();
        assert_eq!(names[7], "feed7a.json");
        assert_eq!(
            &names[8..],
            ["feed8a.json", "feed8b.json", "feed8a.json", "feed8b.json"]
        );
        // p11 is on screen (feed8b); p10 (feed8a) still has its file; p9 and
        // p8 lost theirs to deeper pages.
        assert!(pages.top_has_file());
        assert_eq!(pages.back(), Some(Back::Read(Slot { pair: 8, side: 0 })));
        assert!(pages.top_has_file(), "p10 kept feed8a");
        assert_eq!(pages.back(), Some(Back::Fetch));
        assert!(!pages.top_has_file(), "p9 lost its file");
        assert_eq!(pages.top().unwrap().url, "p9");
        // Fetching p9 again replaces it, into the file p10 left.
        assert_eq!(go(&mut pages, Step::Replace, "p9"), "feed8a.json");
        assert_eq!(pages.back(), Some(Back::Fetch), "p8's file went to p10");
        assert_eq!(go(&mut pages, Step::Replace, "p8"), "feed8a.json");
        assert_eq!(pages.back(), Some(Back::Read(Slot { pair: 7, side: 0 })));
    }

    #[test]
    fn a_file_about_to_be_written_is_nobody_else_s() {
        let mut pages = Pages::default();
        for level in 0..10 {
            go(&mut pages, Step::Open, &alloc::format!("p{level}"));
        }
        // p8 holds feed8a, p9 (on screen) feed8b: the next page of p9 goes
        // to feed8a, so p8 must fetch again even if that page fails.
        assert_eq!(name(pages.take(Step::Replace)), "feed8a.json");
        assert_eq!(pages.back(), Some(Back::Fetch));
    }
}
