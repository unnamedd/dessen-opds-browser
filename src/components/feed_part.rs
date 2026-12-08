use opds::feed::Part;
use opds::{Feed, RowKind, words};
use xpui::prelude::*;
use xpui::{List, ListRow, Section};

use super::BookRow;
use crate::screens::Msg;

/// One part of a feed page: a group's heading over its rows, or rows
/// alone. Links are a list; publications are book rows.
pub struct FeedPart<'a> {
    pub feed: &'a Feed,
    pub part: Part,
}

impl View for FeedPart<'_> {
    type Message = Msg;

    fn body(self) -> impl Element<Msg> {
        let rows = if self.part.publications {
            Either::First(books(self.feed, self.part.clone()))
        } else {
            Either::Second(links(self.feed, self.part.clone()))
        };
        match self.part.heading {
            Some(heading) => {
                let row = &self.feed.rows[heading];
                let see_all = self
                    .feed
                    .links_to(row)
                    .then(|| List::new().push(ListRow::new("See All").on_tap(Msg::Open(heading))));
                let title = self.feed.title_of(row);
                Either::First(Section::new(title, vstack![8; rows, see_all]))
            }
            None => Either::Second(rows),
        }
    }
}

/// A part's publications, a ring's room apart.
fn books(feed: &Feed, part: Part) -> impl Element<Msg> + use<'_> {
    VStack::controls().extend(part.rows.map(|index| {
        let row = &feed.rows[index];
        BookRow {
            title: feed.title_of(row),
            authors: feed.authors_of(row),
            access: row.access,
            index,
        }
    }))
}

/// A part's links: one that leads to a feed opens it; one this app cannot
/// open says so.
fn links(feed: &Feed, part: Part) -> List<Msg> {
    List::new().extend(part.rows.map(|index| {
        let row = &feed.rows[index];
        let link = ListRow::new(feed.title_of(row));
        match row.kind {
            RowKind::Navigation if feed.links_to(row) => link.on_tap(Msg::Open(index)),
            _ => link.value(words::NOT_HERE),
        }
    }))
}
