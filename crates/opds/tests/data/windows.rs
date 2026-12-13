//! The app reads a feed from the card a window at a time. Every window size
//! from 1 to 64 bytes, across every feed, must give what reading the whole
//! document at once gives: the index and every publication's details.

use crate::common::{Rows, describe, feed, fixture, publication};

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
        let whole = describe(&feed(&document, base, document.len()).unwrap(), &document);
        for window in 1..=64 {
            let read = describe(&feed(&document, base, window).unwrap(), &document);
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
            .rows_vec()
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
                publication(&document, offset, document.len()).unwrap()
            );
            for window in 1..=64 {
                let read = format!("{:?}", publication(&document, offset, window).unwrap());
                assert_eq!(
                    read, whole,
                    "{path} @{offset} through a {window}-byte window"
                );
            }
        }
    }
}

/// Every kind of JSON white space (space, tab, line feed, carriage return)
/// between the values of every feed, in every window: the same index.
#[test]
fn every_kind_of_white_space_reads_the_same_index() {
    for &(path, base) in FEEDS {
        let document = fixture(path);
        let whole = describe(&feed(&document, base, document.len()).unwrap(), &document);
        let blanks = every_blank(&document);
        for blank in *b"\t\r" {
            assert!(blanks.contains(&blank), "{path}");
        }
        for window in 1..=64 {
            let read = describe(&feed(&blanks, base, window).unwrap(), &blanks);
            assert_eq!(read, whole, "{path} through a {window}-byte window");
        }
    }
}

/// `document` with its white space outside strings made each kind in turn:
/// the same length, so every offset stays.
fn every_blank(document: &[u8]) -> Vec<u8> {
    let mut string = false;
    let mut escaped = false;
    let mut count = 0;
    document
        .iter()
        .map(|&byte| {
            if string {
                if escaped {
                    escaped = false;
                } else if byte == b'\\' {
                    escaped = true;
                } else if byte == b'"' {
                    string = false;
                }
                byte
            } else if byte == b'"' {
                string = true;
                byte
            } else if matches!(byte, b' ' | b'\t' | b'\n' | b'\r') {
                count += 1;
                b" \t\n\r"[count % 4]
            } else {
                byte
            }
        })
        .collect()
}

/// A kept index's text is read straight from the window, a byte at a
/// time: a character cut by the window's end is put back together.
#[test]
fn raw_text_is_assembled_across_windows() {
    let mut window = [0; 3];
    let words = "x\u{e9}\u{1F600}\u{4e2d}".as_bytes();
    let mut bytes = words.to_vec();
    bytes.extend_from_slice(b"\xffzz");
    let mut reader = opds::json::Reader::new(bytes.as_slice(), &mut window);
    let mut first = [0; 1];
    assert!(reader.fill(&mut first));
    let mut text = String::new();
    assert!(reader.raw_text(&mut text, words.len() - 1));
    assert_eq!(text, "\u{e9}\u{1F600}\u{4e2d}");
    text.clear();
    assert!(reader.raw_text(&mut text, 2), "invalid UTF-8 is read too");
    assert_eq!(text, "\u{FFFD}z");
    text.clear();
    assert!(!reader.raw_text(&mut text, 2), "the file ends first");
    assert_eq!(text, "z");
}
