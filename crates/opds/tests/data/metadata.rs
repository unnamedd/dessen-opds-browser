//! metadata.dev: the lookup URLs, and its answers as saved (two live, one
//! made by hand for "no such book").

use crate::common::fixture;
use opds::Error;
use opds::json::Reader;
use opds::metadata::{self, Book, Field};

fn read(document: &[u8], window: usize) -> Result<Book, Error> {
    let mut window = vec![0; window];
    metadata::read(&mut Reader::new(document, &mut window))
}

/// The fixture path dsn's net= layout gives a URL: no scheme, `?` as `%3F`.
fn fixture_for(address: &str) -> Vec<u8> {
    let path = address
        .strip_prefix("https://")
        .unwrap()
        .replace('?', "%3F");
    fixture(&path)
}

#[test]
fn lookup_by_isbn() {
    let address = metadata::lookup_url(
        metadata::isbn("urn:isbn:978-0-441-01359-3").as_deref(),
        "Dune",
        "Frank Herbert",
    )
    .unwrap();
    assert_eq!(address, "https://api.metadata.dev/books/9780441013593");
    let dune = read(&fixture_for(&address), 1024).unwrap();
    assert_eq!(dune.get(Field::Title), "Dune");
    assert_eq!(dune.get(Field::Author), "Frank Herbert");
    assert!(
        dune.get(Field::Description)
            .starts_with("On the desert planet Arrakis")
    );
    assert_eq!(
        (dune.get(Field::Series), dune.get(Field::SeriesPosition)),
        ("Dune", "4")
    );
    assert_eq!(dune.genres, ["Science Fiction", "Classics", "Dystopian"]);
    assert_eq!((dune.pages, dune.year), (Some(436), Some(2005)));
    assert_eq!(dune.get(Field::Publisher), "", "null");
    assert_eq!(dune.get(Field::Published), "2005-08-01");
    assert_eq!(dune.get(Field::Language), "en");
    assert_eq!(dune.get(Field::Isbn), "9780441013593");
}

#[test]
fn lookup_by_title_and_author_keeps_the_first_book() {
    let address = metadata::lookup_url(None, "The Hobbit", "Tolkien").unwrap();
    assert_eq!(
        address,
        "https://api.metadata.dev/books?title=The%20Hobbit&author=Tolkien"
    );
    let document = fixture_for(&address);
    let hobbit = read(&document, 1024).unwrap();
    assert_eq!(hobbit.get(Field::Title), "The Hobbit");
    assert_eq!(hobbit.get(Field::Author), "J.R.R. Tolkien");
    assert_eq!(hobbit.get(Field::Isbn), "9780007322602");
    assert_eq!(hobbit.get(Field::Publisher), "HarperCollins Publishers");
    assert_eq!(hobbit.genres.len(), 4);
    for window in 1..=64 {
        assert_eq!(
            format!("{:?}", read(&document, window).unwrap()),
            format!("{hobbit:?}"),
            "{window}"
        );
    }
}

#[test]
fn no_such_book() {
    let address = metadata::lookup_url(Some("9780000000002"), "", "").unwrap();
    assert_eq!(fixture_for(&format!("{address}.status")), b"404\n");
    assert_eq!(
        read(&fixture_for(&address), 1024).err(),
        Some(Error::NotFound)
    );
    assert_eq!(read(br#"{"books": []}"#, 1024).err(), Some(Error::NotFound));
    assert_eq!(read(b"<html></html>", 1024).err(), Some(Error::BadAnswer));
    assert_eq!(read(b"[]", 1024).err(), Some(Error::BadAnswer));
    assert_eq!(
        read(br#"{"books": [{"title": "Cut"#, 1024).err(),
        Some(Error::Malformed)
    );
}

#[test]
fn the_documented_example_with_a_long_description() {
    let description = "word ".repeat(1500);
    let document = format!(
        r#"{{"id": "9780441013593", "title": "Dune", "author": "Frank Herbert", "description": "{description}", "asin": null}}"#
    );
    let dune = read(document.as_bytes(), 256).unwrap();
    assert!(dune.get(Field::Description).len() <= metadata::DESCRIPTION_MAX);
    assert!(dune.description_cut);
    assert!(
        dune.summary(10_000).ends_with("wor\u{2026}"),
        "cut inside a word, as written"
    );
}

#[test]
fn lookups_fall_back_from_the_isbn_to_the_title() {
    let [first, second] = metadata::lookups(Some("9780441013593"), "Dune", "Frank Herbert");
    assert_eq!(
        first.as_deref(),
        Some("https://api.metadata.dev/books/9780441013593")
    );
    assert_eq!(
        second.as_deref(),
        Some("https://api.metadata.dev/books?title=Dune&author=Frank%20Herbert")
    );
    assert_eq!(
        metadata::lookups(None, "Dune", ""),
        [
            Some(String::from("https://api.metadata.dev/books?title=Dune")),
            None
        ]
    );
    assert_eq!(metadata::lookups(None, " ", "A"), [None, None]);
    assert!(
        metadata::falls_back(Error::Network),
        "a 404 is reported as a failure"
    );
    assert!(metadata::falls_back(Error::NotFound));
    for error in [
        Error::Unavailable,
        Error::Malformed,
        Error::BadAnswer,
        Error::Storage,
        Error::TooLarge,
    ] {
        assert!(!metadata::falls_back(error), "{error:?}");
    }
}

#[test]
fn lookups_without_an_isbn() {
    assert_eq!(metadata::lookup_url(None, "  ", "Someone"), None);
    assert_eq!(
        metadata::lookup_url(None, "Le Myst\u{e8}re de la chambre jaune", "").as_deref(),
        Some("https://api.metadata.dev/books?title=Le%20Myst%C3%A8re%20de%20la%20chambre%20jaune")
    );
}

#[test]
fn isbns_in_identifiers() {
    assert_eq!(
        metadata::isbn("urn:isbn:9780441013593").as_deref(),
        Some("9780441013593")
    );
    assert_eq!(
        metadata::isbn("URN:ISBN:0-441-01359-7").as_deref(),
        Some("0441013597")
    );
    assert_eq!(
        metadata::isbn("isbn:080442957X").as_deref(),
        Some("080442957X")
    );
    assert_eq!(metadata::isbn("urn:isbn:97804410135"), None, "11 digits");
    assert_eq!(metadata::isbn("urn:isbn:978044101359X"), None);
    assert_eq!(metadata::isbn("http://www.feedbooks.com/book/54"), None);
    assert_eq!(metadata::isbn("urn:uuid:1234"), None);
}
