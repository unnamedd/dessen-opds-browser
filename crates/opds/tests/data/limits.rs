//! Broken documents never panic or hang, and the caps hold on feeds larger
//! than the app's memory.

use std::fmt::Write as _;

use crate::common::{Rows, WINDOW, describe, feed, fixture, publication};
use opds::feed::{AUTHORS_MAX, ROWS_MAX, TITLE_MAX};
use opds::{Error, publication as details};

const BASE: &str = "https://opds.example/big.json";

const LONG_NAMES: &str =
    r#"["First Author With A Long Name", "Second Author With A Long Name", "Third"]"#;

/// A feed of `count` publications, its `next` link last.
fn big_feed(count: usize, title: &str, authors: &str) -> Vec<u8> {
    let mut out = String::from(r#"{"metadata": {"title": "Big"}, "publications": ["#);
    for index in 0..count {
        if index > 0 {
            out.push(',');
        }
        let _ = write!(
            out,
            r#"{{"metadata": {{"title": "{index} {title}", "author": {authors}}},
                "links": [{{"rel": "http://opds-spec.org/acquisition/open-access", "href": "/b/{index}.epub", "type": "application/epub+zip"}}]}}"#
        );
    }
    out.push_str(r#"], "links": [{"rel": "next", "href": "big2.json"}]}"#);
    out.into_bytes()
}

#[test]
fn a_feed_larger_than_memory_keeps_its_caps_and_its_next_page() {
    let document = big_feed(1000, &"Long Title ".repeat(20), LONG_NAMES);
    assert!(document.len() > 200_000, "{}", document.len());
    let feed = feed(&document, BASE, WINDOW).unwrap();
    assert!(feed.more);
    assert!(!feed.rows_vec().is_empty() && feed.rows_vec().len() <= ROWS_MAX);
    assert_eq!(
        feed.next(document.as_slice()).as_deref(),
        Some("https://opds.example/big2.json")
    );
    for row in &feed.rows_vec() {
        assert!(feed.title_of(row).len() <= TITLE_MAX);
        assert!(feed.authors_of(row).len() <= AUTHORS_MAX);
    }
    assert_eq!(
        feed.authors_of(&feed.rows_vec()[0]),
        "First Author With A Long Name, Second Author With A Long Name",
        "whole names only: the third does not fit"
    );
    // The last row kept is whole, and its details are where the index says.
    let rows = feed.rows_vec();
    let last = rows.last().unwrap();
    let details = publication(&document, last.offset, WINDOW).unwrap();
    assert!(
        details
            .title
            .as_str()
            .starts_with(feed.title_of(last).trim_end())
    );
}

/// A feed link longer than the href cap (512 bytes) is dropped, not cut:
/// a cut URL would lead elsewhere.
#[test]
fn the_href_cap() {
    let link = |length: usize| {
        let href = format!("/{}", "n".repeat(length - 1));
        let document =
            format!(r#"{{"publications": [], "links": [{{"rel": "next", "href": "{href}"}}]}}"#);
        let feed = feed(document.as_bytes(), BASE, WINDOW).unwrap();
        feed.next(document.as_bytes()).is_some()
    };
    assert!(link(512));
    assert!(!link(513));
}

/// A page's links are kept as where they are in the document, not as
/// text: a page of long links costs its index no more, and a link is read
/// again when followed. Read from a document that no longer has it there,
/// a link is none, never other text.
#[test]
fn links_are_read_again_from_the_document() {
    let href = format!("/{}", "n".repeat(500));
    let document = format!(
        r#"{{"navigation": [{{"href": "{href}", "title": "T"}}], "links": [{{"rel": "next", "href": "{href}"}}]}}"#
    );
    let feed = feed(document.as_bytes(), BASE, WINDOW).unwrap();
    let whole = format!("https://opds.example{href}");
    assert_eq!(
        feed.href_of(&feed.rows_vec()[0], document.as_bytes()),
        Some(whole.clone())
    );
    assert_eq!(feed.next(document.as_bytes()), Some(whole));
    let blank = vec![b' '; document.len()];
    assert_eq!(feed.href_of(&feed.rows_vec()[0], blank.as_slice()), None);
    assert_eq!(feed.next(blank.as_slice()), None);
}

/// A summary is allocated once, at about its size: a long description
/// is never copied whole on the way to its cut.
#[test]
fn a_summary_is_allocated_once() {
    for text in ["word ".repeat(400), "x".repeat(2000), "\u{e9}".repeat(900)] {
        let summary = opds::text::plain(&text, 100, false);
        assert!(summary.len() <= 100 && summary.ends_with(opds::text::ELLIPSIS));
        assert!(summary.capacity() <= 106, "{}", summary.capacity());
    }
    let short = opds::text::plain("<p>Short.</p>", 100, true);
    assert_eq!(short.capacity(), 13 + 6);
}

#[test]
fn the_row_cap() {
    let document = big_feed(ROWS_MAX + 5, "Short", r#""A""#);
    let feed = feed(&document, BASE, WINDOW).unwrap();
    assert_eq!(feed.rows_vec().len(), ROWS_MAX);
    assert!(feed.more);
    let fits = big_feed(ROWS_MAX, "Short", r#""A""#);
    let feed = crate::common::feed(&fits, BASE, WINDOW).unwrap();
    assert_eq!(feed.rows_vec().len(), ROWS_MAX);
    assert!(!feed.more);
}

/// Text is no longer capped by the page: each row keeps its title and
/// authors at their caps, on the card.
#[test]
fn long_text_costs_the_card_not_rows() {
    let document = big_feed(ROWS_MAX, &"\u{e9}".repeat(100), LONG_NAMES);
    let feed = feed(&document, BASE, WINDOW).unwrap();
    assert!(!feed.more);
    assert_eq!(feed.len(), ROWS_MAX, "every row");
    for row in feed.rows_vec() {
        let first = feed.title_of(&row);
        assert!(
            first.len() <= TITLE_MAX && first.ends_with('\u{e9}'),
            "cut at a character"
        );
        assert!(feed.authors_of(&row).len() <= AUTHORS_MAX);
    }
}

#[test]
fn a_long_description_is_capped() {
    let description = "\u{e9}\\n\\\"".repeat(3000);
    let document = format!(
        r#"{{"metadata": {{"title": "Long", "description": "{description}"}}, "links": []}}"#
    );
    let long = publication(document.as_bytes(), 0, WINDOW).unwrap();
    assert!(long.description.as_str().len() <= details::DESCRIPTION_MAX);
    assert!(long.description.as_str().len() > details::DESCRIPTION_MAX - 4);
    assert!(long.description.as_str().starts_with("\u{e9}\n\""));
}

#[test]
fn every_cut_of_a_feed_fails_cleanly() {
    let document = fixture("test.opds.io/2.0/home.json");
    for end in (0..document.len()).step_by(7) {
        let result = feed(&document[..end], BASE, 64);
        assert!(
            matches!(
                result.as_ref().err(),
                Some(Error::Malformed | Error::NotOpds)
            ),
            "cut at {end}: {:?}",
            result.map(|feed| describe(&feed, &document))
        );
    }
}

/// A tiny deterministic generator, so the damage is the same on every run.
struct Noise(u64);

impl Noise {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

#[test]
fn damaged_documents_never_panic() {
    let original = fixture("test.opds.io/2.0/publications.json");
    let bytes = b"{}[]\":,\\ 0e-tnu\xc3\xff";
    let mut noise = Noise(0x9E37_79B9_7F4A_7C15);
    for _ in 0..1500 {
        let mut damaged = original.clone();
        for _ in 0..=noise.next() % 8 {
            let at = usize::try_from(noise.next() % damaged.len() as u64).unwrap();
            damaged[at] = bytes[usize::try_from(noise.next() % bytes.len() as u64).unwrap()];
        }
        if let Ok(index) = feed(&damaged, BASE, 32) {
            for row in &index.rows_vec() {
                let _ = publication(&damaged, row.offset, 32);
                let _ = index.href_of(row, damaged.as_slice());
            }
        }
        let mut window = [0; 32];
        let _ = opds::metadata::read(&mut opds::json::Reader::new(
            damaged.as_slice(),
            &mut window,
        ));
    }
}

/// The heap a publication can hold at most: every string at its cap.
#[test]
fn a_publication_has_a_bounded_heap() {
    let long = "x".repeat(5000);
    let href = format!("https://h/{}", "p".repeat(500));
    let links = (0..8)
        .map(|index| {
            let rel = ["buy", "open-access"][index % 2];
            format!(
                r#"{{"rel": "http://opds-spec.org/acquisition/{rel}", "href": "{href}", "type": "application/epub+zip"}}"#
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    let names = (0..9)
        .map(|_| format!("\"{}\"", "n".repeat(200)))
        .collect::<Vec<_>>()
        .join(",");
    let field = "q".repeat(300);
    // Seventeen subjects of 15 bytes, each with a link: sixteen fill the
    // 256 bytes of names with their newlines, and the count's cap.
    let subjects = (0..17)
        .map(|_| {
            format!(
                r#"{{"name": "{}", "links": [{{"href": "{href}"}}]}}"#,
                "s".repeat(15)
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    let document = format!(
        r#"{{"metadata": {{"title": "{long}", "description": "{long}", "author": [{names}], "publisher": "{field}", "published": "{field}", "identifier": "{field}", "language": [{names}], "subject": [{subjects}], "belongsTo": {{"series": {{"name": "{field}", "position": "{field}"}}}}}}, "links": [{links}]}}"#
    );
    let book = publication(document.as_bytes(), 0, WINDOW).unwrap();
    let strings = [
        &book.title,
        &book.description,
        &book.language,
        &book.publisher,
        &book.published,
        &book.identifier,
        &book.series,
        &book.series_position,
        &book.subjects,
    ];
    // Each allocation as the heap sees it: its capacity (a `String` is 12
    // bytes on the device, held in a `Vec`).
    let mut heap: usize = strings.iter().map(|text| text.capacity()).sum();
    heap += book.authors.capacity() * 12 + book.authors.iter().map(String::capacity).sum::<usize>();
    heap += book.acquisitions.capacity() * 12;
    heap += book.subject_links.capacity() * 4;
    assert_eq!(book.acquisitions.len(), 3);
    assert_eq!(book.subject_links.len(), 16);
    let download = book
        .acquisition()
        .unwrap()
        .href(document.as_bytes(), "https://h/");
    assert_eq!(download, Some(href.clone()), "read from the document");
    println!("worst-case publication heap: {heap} bytes");
    assert!(heap <= 8 * 1024, "{heap} bytes");
}

/// A card that fails partway through a file.
struct Failing<'document> {
    document: &'document [u8],
    after: u32,
}

impl opds::json::Source for &Failing<'_> {
    fn read_at(&mut self, offset: u32, out: &mut [u8]) -> Option<usize> {
        if offset >= self.after {
            return None;
        }
        let mut document = self.document;
        document.read_at(offset, out)
    }
}

#[test]
fn a_card_error_is_a_storage_error() {
    use opds::json::Reader;
    let document = fixture("test.opds.io/2.0/publications.json");
    let failing = Failing {
        document: &document,
        after: 4096,
    };
    let mut window = [0; 1024];
    let feed = opds::Feed::read(&mut Reader::new(&failing, &mut window), BASE, "");
    assert_eq!(feed.err(), Some(Error::Storage));
    let at_start = Failing {
        document: &document,
        after: 0,
    };
    let feed = opds::Feed::read(&mut Reader::new(&at_start, &mut window), BASE, "");
    assert_eq!(
        feed.err(),
        Some(Error::Storage),
        "a file that cannot be read at all"
    );
    let book = details::Publication::read(&mut Reader::at(&failing, &mut window, 0), "");
    assert_eq!(book.err(), Some(Error::Storage));
}
