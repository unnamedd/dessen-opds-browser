use alloc::string::String;

use opds::{Access, words};
use xpui::prelude::*;
use xpui::{Alignment, Badge, BadgeState, Font};

use crate::screens::Msg;

/// A publication in a list: its title and authors, and a mark for what can
/// be had of it here. Tapping it, or Confirm on it, opens it.
pub struct BookRow {
    pub title: String,
    pub authors: String,
    pub access: Access,
    /// Its row in the feed page.
    pub index: usize,
}

impl View<Msg> for BookRow {
    fn body(self) -> impl View<Msg> {
        let authors =
            (!self.authors.is_empty()).then(|| Text::new(self.authors).font(Font::ui_small()));
        let words = vstack![2; Text::new(self.title).bold().line_limit(2), authors];
        // The words take what the mark leaves, and the spacer after them the
        // rest of it, so every mark ends at the row's trailing edge.
        let words = hstack![0; words, Spacer::new()].flexible();
        hstack![8; words, mark(self.access)]
            .align(Alignment::Center)
            .padding(4)
            .on_tap(Msg::Open(self.index))
            .focus_ring()
    }
}

/// The badge for what can be had: outlined to get it, solid when it is on
/// the card already, grey when it cannot be had here, none when there is
/// nothing to get.
fn mark(access: Access) -> Option<Badge<'static>> {
    let state = match access {
        Access::NotHere => BadgeState::Wrong,
        Access::Downloaded => BadgeState::Done,
        _ => BadgeState::Todo,
    };
    words::mark(access).map(|word| Badge::new(word).state(state))
}
