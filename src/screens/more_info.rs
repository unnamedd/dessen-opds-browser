//! More Info: what metadata.dev says about a publication, looked up when
//! the reader asks.

use alloc::string::String;
use alloc::vec::Vec;
use core::iter;

use opds::Error;
use opds::text;
use opds::words::{self, Fact};
use opds_browser::net;
use xpui::SwipeDir;
use xpui::prelude::*;
use xpui::{NavigationScreen, PagedView, Paging};

use super::Msg;
use super::publication::{PIECE_MAX, SUMMARY_MAX};
use crate::components::{Facts, Problem};

/// What metadata.dev said, as the screen shows it.
struct Answer {
    facts: Vec<Fact>,
    /// The description, in pieces that fit a page.
    pieces: Vec<String>,
}

/// metadata.dev's facts and description of a book.
pub struct MoreInfo {
    /// The lookups to try, from [`net::lookups`]: to try again.
    lookups: [Option<String>; 2],
    answer: Result<Answer, Error>,
    paging: Paging,
}

impl MoreInfo {
    /// Looks the book up, by `lookups` in turn.
    pub fn look_up(lookups: [Option<String>; 2]) -> MoreInfo {
        let answer = ask(&lookups);
        MoreInfo {
            lookups,
            answer,
            paging: Paging::new(),
        }
    }

    fn content(&self) -> impl Element<Msg> + use<'_> {
        let answer = match &self.answer {
            Ok(answer) => answer,
            Err(error) => return Either::First(Problem { error: *error }),
        };
        let pieces = answer
            .pieces
            .iter()
            .map(|piece| Text::new(piece.as_str()).wrap().boxed());
        let facts = Facts {
            facts: &answer.facts,
        };
        let items = iter::once(facts.boxed()).chain(pieces);
        Either::Second(
            PagedView::new(self.paging.clone(), 16, items).turns(Msg::Previous, Msg::Next),
        )
    }
}

/// metadata.dev's answer, kept as the screen shows it (the book itself is
/// not kept).
fn ask(lookups: &[Option<String>; 2]) -> Result<Answer, Error> {
    let book = net::lookup(lookups)?;
    Ok(Answer {
        facts: words::book_facts(&book),
        pieces: text::pieces(&book.summary(SUMMARY_MAX), PIECE_MAX),
    })
}

impl Screen for MoreInfo {
    type Message = Msg;

    fn title(&self) -> Option<&'static str> {
        Some("More Info")
    }

    fn body(&self) -> impl Element<Msg> {
        NavigationScreen::new(self.content())
            .paging(self.paging.clone())
            .hint("From metadata.dev.")
    }

    fn on_swipe(&self, direction: SwipeDir) -> Option<Msg> {
        super::turn(direction)
    }

    fn update(&mut self, message: Msg) {
        match message {
            Msg::Retry => self.answer = ask(&self.lookups),
            Msg::Next => {
                self.paging.next();
            }
            Msg::Previous => {
                self.paging.previous();
            }
            _ => {}
        }
    }
}
