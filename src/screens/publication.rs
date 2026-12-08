//! A publication: its cover, authors and facts, its description, and
//! Download (or Read, once it is on the card) and More Info.

use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::iter;

use opds::words::{self, Fact};
use opds::{Access, Error, Publication, text};
use opds_browser::net::{self, Downloaded};
use opds_browser::session::Session;
use xpui::SwipeDir;
use xpui::prelude::*;
use xpui::{
    Alignment, Badge, BadgeState, ButtonStyle, Font, NavigationScreen, PagedView, Paging, join,
    present,
};

use super::Msg;
use super::more_info::MoreInfo;
use crate::components::{Cover, Facts};

/// The most bytes of the description shown in one piece: a piece always
/// fits one page, on the smallest screen.
pub const PIECE_MAX: usize = 320;
/// The most bytes of the description shown at all.
pub const SUMMARY_MAX: usize = 1536;

/// Where the book is.
enum Copy {
    /// Not on the card.
    None,
    /// On the card, at this path.
    Saved(String),
    /// The download failed.
    Failed(Error),
}

/// One publication, on a screen of its own.
pub struct Book {
    session: Rc<Session>,
    /// The screen holds a page of the catalog (a publication document
    /// opened as a page): leaving it leaves the page.
    owns_page: bool,
    publication: Publication,
    authors: String,
    facts: Vec<Fact>,
    /// The description, in pieces that fit a page.
    pieces: Vec<String>,
    copy: Copy,
    /// What the copy's state means, in a sentence ("" for none).
    said: String,
    paging: Paging,
}

impl Book {
    /// The screen for `publication`, read from the page on screen; looks
    /// on the card for a copy a download already made.
    pub fn new(session: Rc<Session>, mut publication: Publication, owns_page: bool) -> Book {
        let pieces = text::pieces(&publication.summary(SUMMARY_MAX), PIECE_MAX);
        // Shown in pieces from here on: the description itself is not kept.
        publication.description = String::new();
        let copy = match publication.access() {
            Access::Download => net::downloaded(publication.author(), &publication.title)
                .map_or(Copy::None, Copy::Saved),
            _ => Copy::None,
        };
        let mut book = Book {
            session,
            owns_page,
            authors: words::names(&publication.authors),
            facts: words::facts(&publication),
            publication,
            pieces,
            copy,
            said: String::new(),
            paging: Paging::new(),
        };
        book.say();
        book
    }

    /// Puts the copy's state into words.
    fn say(&mut self) {
        self.said = match &self.copy {
            Copy::Saved(path) => join!("On the card as ", path.trim_start_matches('/')),
            Copy::Failed(error) => String::from(words::problem(*error).reason),
            Copy::None if self.publication.access() == Access::Download => String::new(),
            Copy::None => String::from(words::access_line(self.publication.access())),
        };
    }

    /// The cover beside the authors, the copy's state and the facts.
    fn header(&self) -> impl Element<Msg> + use<'_> {
        let authors = (!self.authors.is_empty())
            .then(|| Text::new(self.authors.as_str()).bold().line_limit(2));
        let said = (!self.said.is_empty()).then(|| {
            Text::new(self.said.as_str())
                .font(Font::ui_small())
                .line_limit(3)
        });
        let about = vstack![8;
            authors,
            self.mark(),
            said,
            Facts { facts: &self.facts },
        ];
        hstack![16; Cover, about.flexible()].align(Alignment::Start)
    }

    /// The copy's state, on a badge: solid once it is on the card, grey
    /// when it cannot be had here or the download failed.
    fn mark(&self) -> Option<Badge<Msg>> {
        let (word, state) = match &self.copy {
            Copy::Saved(_) => ("Downloaded", BadgeState::Done),
            Copy::Failed(error) => (words::problem(*error).title, BadgeState::Wrong),
            Copy::None if self.publication.access() == Access::NotHere => {
                (words::NOT_HERE, BadgeState::Wrong)
            }
            Copy::None => return None,
        };
        Some(Badge::new(word).state(state))
    }

    /// More Info, and the one next step: Read once the book is on the card,
    /// else Download when it can be had.
    fn actions(&self) -> impl Element<Msg> + use<> {
        let next = match &self.copy {
            Copy::Saved(_) => Some(("Read", Msg::Read)),
            _ if self.publication.access() == Access::Download => Some(("Download", Msg::Download)),
            _ => None,
        };
        let next = next
            .map(|(title, message)| PushButton::new(title, message).style(ButtonStyle::Prominent));
        HStack::controls()
            .push(PushButton::new("More Info", Msg::MoreInfo))
            .push_some(next)
    }

    fn download(&mut self) {
        let Some(acquisition) = self.publication.download() else {
            return;
        };
        let author = self.publication.author();
        self.copy = match net::download(acquisition, author, &self.publication.title) {
            Ok(Downloaded::Saved(path) | Downloaded::Already(path)) => Copy::Saved(path),
            Err(error) => Copy::Failed(error),
        };
        self.say();
    }
}

impl Screen for Book {
    type Message = Msg;

    fn body(&self) -> impl Element<Msg> {
        let pieces = self
            .pieces
            .iter()
            .map(|piece| Text::new(piece.as_str()).wrap().boxed());
        let items = iter::once(self.header().boxed()).chain(pieces);
        let pages = PagedView::new(self.paging.clone(), 16, items).turns(Msg::Previous, Msg::Next);
        NavigationScreen::new(pages)
            .title(self.publication.title.as_str())
            .paging(self.paging.clone())
            .footer(self.actions())
    }

    fn update(&mut self, message: Msg) {
        match message {
            Msg::Download => self.download(),
            Msg::Read => {
                if let Copy::Saved(path) = &self.copy {
                    net::open_book(path);
                }
            }
            Msg::MoreInfo => {
                present(MoreInfo::look_up(net::lookups(&self.publication)));
            }
            Msg::Next => {
                self.paging.next();
            }
            Msg::Previous => {
                self.paging.previous();
            }
            _ => {}
        }
    }

    fn on_swipe(&self, direction: SwipeDir) -> Option<Msg> {
        super::turn(direction)
    }

    /// Leaving: let go of the publication now, not after the page below
    /// is read again (XPUI drops a popped screen after uncovering the one
    /// below it).
    fn on_exit(&mut self) {
        if self.owns_page {
            self.session.leave();
        }
        self.publication = Publication::default();
        self.pieces = Vec::new();
        self.facts = Vec::new();
    }
}
