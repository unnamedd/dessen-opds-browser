//! The app reads a feed from the card a window at a time. Every window size
//! from 1 to 64 bytes, across every feed, must give what reading the whole
//! document at once gives: the index and every publication's details.

use crate::common::{describe, feed, fixture, publication};

const FEEDS: &[(&str, &str)] = &[
    (
        "test.opds.io/2.0/home.json",
        "https://test.opds.io/2.0/home.json",
    ),
    (
        "test.opds.io/2.0/navigation.json",
        "https://test.opds.io/2.0/navigation.json",
    ),
    (
        "test.opds.io/2.0/publications.json",
        "https://test.opds.io/2.0/publications.json",
    ),
    (
        "opds.example/paged/1.json",
        "https://opds.example/paged/1.json",
    ),
    (
        "opds.example/paged/2.json",
        "https://opds.example/paged/2.json",
    ),
    ("opds.example/dune.json", "https://opds.example/dune.json"),
];

#[test]
fn every_window_reads_the_same_index() {
    for &(path, base) in FEEDS {
        let document = fixture(path);
        let whole = describe(&feed(&document, base, document.len()).unwrap());
        for window in 1..=64 {
            let read = describe(&feed(&document, base, window).unwrap());
            assert_eq!(read, whole, "{path} through a {window}-byte window");
        }
    }
}

#[test]
fn every_window_reads_the_same_details() {
    for &(path, base) in FEEDS {
        let document = fixture(path);
        let index = feed(&document, base, document.len()).unwrap();
        let mut offsets: Vec<u32> = index
            .rows
            .iter()
            .filter(|row| row.kind == opds::RowKind::Publication)
            .map(|row| row.offset)
            .collect();
        if index.publication {
            offsets.push(0);
        }
        for offset in offsets {
            let whole = format!(
                "{:?}",
                publication(&document, offset, base, document.len()).unwrap()
            );
            for window in 1..=64 {
                let read = format!(
                    "{:?}",
                    publication(&document, offset, base, window).unwrap()
                );
                assert_eq!(
                    read, whole,
                    "{path} @{offset} through a {window}-byte window"
                );
            }
        }
    }
}
