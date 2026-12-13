use core::ops::Range;

use opds::feed::Part;
use opds::{Access, Feed, RowKind, words};
use xpui::prelude::*;
use xpui::{CONTROL_SPACING, LazyVStack, List, ListRow, Section, Theme, ThemeMetric};

use super::BookRow;
use crate::screens::Msg;

/// One part of a feed: a group's heading over its rows, or rows alone.
/// Publications are book rows in a lazy stack; links are one `List` that
/// makes its rows as they come into sight. Both are built only while in
/// sight, from the card. The row at `more`, a few before the end, reads the
/// next page as it comes into sight (`on_appear`): for links, the list of
/// the last rows from it.
pub struct FeedPart<'a> {
    pub feed: &'a Feed,
    pub part: Part,
    pub more: Option<usize>,
}

impl View<Msg> for FeedPart<'_> {
    fn body(self) -> impl View<Msg> {
        let (feed, more) = (self.feed, self.more);
        let rows = self.part.rows.clone();
        let items = if self.part.publications {
            Either::First(books(feed, rows, more))
        } else {
            Either::Second(links(feed, rows, more))
        };
        match self.part.heading {
            Some(heading) => {
                let title = feed
                    .row(heading)
                    .map(|row| (feed.title_of(&row), feed.links_to(&row)));
                let (title, see_all) = title.unwrap_or_default();
                let see_all = see_all
                    .then(|| List::new().push(ListRow::new("See All").on_tap(Msg::Open(heading))));
                Either::First(Section::new(title, vstack![8; items, see_all]))
            }
            None => Either::Second(items),
        }
    }
}

/// Publication rows `rows`, each built only while in sight.
fn books(feed: &Feed, rows: Range<usize>, more: Option<usize>) -> impl View<Msg> + '_ {
    let start = rows.start;
    LazyVStack::new(
        CONTROL_SPACING,
        ForEach::new(0..rows.len(), move |item| {
            let view = book(feed, start + item);
            if more == Some(start + item) {
                Either::First(view.on_appear(Msg::More))
            } else {
                Either::Second(view)
            }
        }),
    )
}

/// Link rows `rows`: one list, and the rows from `more` on in a second,
/// which reads the next page as it comes into sight.
fn links(feed: &Feed, rows: Range<usize>, more: Option<usize>) -> impl View<Msg> + '_ {
    let split = more
        .filter(|index| rows.contains(index))
        .unwrap_or(rows.end);
    let list = |rows: Range<usize>| List::from(ForEach::new(rows, move |index| link(feed, index)));
    let tail = (split < rows.end).then(|| list(split..rows.end).on_appear(Msg::More));
    vstack![Theme::metric(ThemeMetric::ListRowGap); list(rows.start..split), tail]
}

/// Publication row `index`.
fn book(feed: &Feed, index: usize) -> BookRow {
    let (title, authors) = feed.texts(index).unwrap_or_default();
    let access = feed.row(index).map_or(Access::None, |row| row.access);
    BookRow {
        title,
        authors,
        access,
        index,
    }
}

/// Link row `index`: one that leads to a feed opens it; one this app
/// cannot open says so.
fn link(feed: &Feed, index: usize) -> ListRow<'static, Msg> {
    let link = ListRow::new(feed.texts(index).unwrap_or_default().0);
    match feed.row(index) {
        Some(row) if row.kind == RowKind::Navigation && feed.links_to(&row) => {
            link.on_tap(Msg::Open(index))
        }
        _ => link.value(words::NOT_HERE),
    }
}
