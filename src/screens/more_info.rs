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
    /// Looks the book up, by `lookups` in turn; `None` when the reader
    /// stopped it, and no screen opens.
    pub fn look_up(lookups: [Option<String>; 2]) -> Option<MoreInfo> {
        let answer = ask(&lookups);
        if answer.as_ref().is_err_and(|error| !error.is_said()) {
            return None;
        }
        Some(MoreInfo {
            lookups,
            answer,
            paging: Paging::new(),
        })
    }

    fn content(&self) -> impl View<Msg> + use<'_> {
        let answer = match &self.answer {
            Ok(answer) => answer,
            Err(error) => {
                return Either::First(Problem {
                    error: *error,
                    catalog: false,
                });
            }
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
/// not kept); "Looking Up" on the panel while it is asked.
fn ask(lookups: &[Option<String>; 2]) -> Result<Answer, Error> {
    let book = net::connected("Looking Up").and_then(|_looking| net::lookup(lookups))?;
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

    fn body(&self) -> impl View<Msg> {
        NavigationScreen::new(self.content())
            .paging(self.paging.clone())
            .hint("From metadata.dev.")
    }

    fn on_swipe(&self, direction: SwipeDir) -> Option<Msg> {
        super::turn(direction)
    }

    fn update(&mut self, message: Msg) {
        match message {
            Msg::Retry => match ask(&self.lookups) {
                Err(error) if !error.is_said() => {}
                answer => self.answer = answer,
            },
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
