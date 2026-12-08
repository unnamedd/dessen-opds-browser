//! What the tests share: the fixtures (the app's `tests/fixtures/net/`, in
//! the layout `dsn`'s `net=` reads), and the data layer run over a document
//! through a window of a given size, as the app reads a file.

use std::fmt::Write as _;

use opds::json::Reader;
use opds::{Error, Feed, Publication};

/// A fixture by its path under `tests/fixtures/net/` (host, then path).
pub fn fixture(path: &str) -> Vec<u8> {
    let full = format!(
        "{}/../../tests/fixtures/net/{path}",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read(&full).unwrap_or_else(|error| panic!("{full}: {error}"))
}

/// The window the app reads through (`net::WINDOW`).
pub const WINDOW: usize = 512;

pub fn feed(document: &[u8], base: &str, window: usize) -> Result<Feed, Error> {
    let mut window = vec![0; window];
    Feed::read(&mut Reader::new(document, &mut window), base, "")
}

pub fn publication(
    document: &[u8],
    offset: u32,
    base: &str,
    window: usize,
) -> Result<Publication, Error> {
    let mut window = vec![0; window];
    Publication::read(&mut Reader::at(document, &mut window, offset), base, "")
}

/// Everything a feed index holds, as text, to compare two readings.
pub fn describe(feed: &Feed) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "{:?} items={:?} more={} publication={} next={:?} previous={:?} first={:?} last={:?} search={:?}",
        feed.title,
        feed.items,
        feed.more,
        feed.publication,
        feed.next(),
        feed.previous(),
        feed.first(),
        feed.last(),
        feed.search("q"),
    );
    for row in &feed.rows {
        let _ = writeln!(
            out,
            "{:?} group={} {:?} @{} {:?} by {:?} -> {:?}",
            row.kind,
            row.group,
            row.access,
            row.offset,
            feed.title_of(row),
            feed.authors_of(row),
            feed.href_of(row),
        );
    }
    out
}
