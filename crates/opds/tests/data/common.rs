//! What the tests share: the fixtures (the app's `tests/fixtures/net/`, in
//! the layout `dsn`'s `net=` reads), and the data layer run over a document
//! through a window of a given size, as the app reads a file.

use std::fmt::Write as _;

use opds::json::Reader;
use opds::{Error, Feed, Publication, Row};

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

/// `text` for the rest of the test: a row's title, to compare in a tuple.
pub fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

/// Every row of a list, read from its store.
pub trait Rows {
    fn rows_vec(&self) -> Vec<Row>;
}

impl Rows for Feed {
    fn rows_vec(&self) -> Vec<Row> {
        (0..self.len()).map_while(|index| self.row(index)).collect()
    }
}

pub fn feed(document: &[u8], base: &str, window: usize) -> Result<Feed, Error> {
    let mut window = vec![0; window];
    Feed::read(&mut Reader::new(document, &mut window), base, "")
}

pub fn publication(document: &[u8], offset: u32, window: usize) -> Result<Publication, Error> {
    let mut window = vec![0; window];
    Publication::read(&mut Reader::at(document, &mut window, offset), "")
}

/// Everything a feed index holds, as text, its links read from
/// `document`, to compare two readings.
pub fn describe(feed: &Feed, document: &[u8]) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "{:?} more={} publication={} next={:?}",
        feed.title,
        feed.more,
        feed.publication,
        feed.next(document),
    );
    for row in &feed.rows_vec() {
        let _ = writeln!(
            out,
            "{:?} group={} {:?} @{} {:?} by {:?} -> {:?}",
            row.kind,
            row.group,
            row.access,
            row.offset,
            feed.title_of(row),
            feed.authors_of(row),
            feed.href_of(row, document),
        );
    }
    out
}
