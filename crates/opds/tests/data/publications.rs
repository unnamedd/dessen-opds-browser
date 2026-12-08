//! Publication details, read again from the offsets the index recorded.

use crate::common::{WINDOW, feed, fixture, publication};
use opds::publication::Kind;
use opds::{Access, Error};

const PUBLICATIONS: &str = "https://test.opds.io/2.0/publications.json";

fn all() -> Vec<opds::Publication> {
    let document = fixture("test.opds.io/2.0/publications.json");
    let feed = feed(&document, PUBLICATIONS, WINDOW).unwrap();
    feed.rows
        .iter()
        .map(|row| publication(&document, row.offset, PUBLICATIONS, WINDOW).unwrap())
        .collect()
}

#[test]
fn every_field_of_the_first_publication() {
    let first = &all()[0];
    assert_eq!(first.title.as_str(), "Voyage au centre de la Terre");
    assert_eq!(first.subtitle.as_str(), "Un super sous-titre");
    assert_eq!(first.authors, ["Jules Verne"]);
    assert!(
        first
            .description
            .as_str()
            .starts_with("Le professeur Lidenbrock")
    );
    assert!(
        first
            .description
            .as_str()
            .ends_with("d'\u{e9}tonnantes d\u{e9}couvertes...")
    );
    assert_eq!(first.language.as_str(), "fr");
    assert_eq!(first.publisher.as_str(), "Feedbooks");
    assert_eq!(first.published.as_str(), "1864-01-01");
    assert_eq!(first.pages, Some(251));
    assert_eq!(first.subjects, ["Science Fiction", "Action & Aventure"]);
    assert_eq!(
        (first.series.as_str(), first.series_position.as_str()),
        ("Les classiques SF de Verne", "5")
    );
    assert_eq!(
        first.identifier.as_str(),
        "http://fr.feedbooks.com/book/1474/voyage-au-centre-de-la-terre"
    );
    assert_eq!(first.isbn(), None, "a Feedbooks URL is not an ISBN");
    assert_eq!(first.images.len(), 2);
    let small = &first.images[0];
    assert_eq!(
        small.href,
        "https://test.opds.io/assets/centredelaterre/small.jpg"
    );
    assert_eq!(
        (small.media_type.as_str(), small.width, small.height),
        ("image/jpeg", 146, 110)
    );
    assert_eq!(first.acquisitions.len(), 1);
    let download = first.download().unwrap();
    assert_eq!(
        download.href,
        "https://test.opds.io/assets/centredelaterre/file.epub"
    );
    assert_eq!(download.kind, Kind::OpenAccess);
    assert_eq!(first.access(), Access::Download);
}

#[test]
fn every_shape_the_test_catalog_uses() {
    let all = all();
    assert_eq!(all[1].title.as_str(), "Title in multiple languages");
    assert_eq!(all[1].language.as_str(), "fr, en", "language as an array");
    assert_eq!(
        all[1].images[0].href, "https://test.opds.io/centredelaterre/small.jpg",
        "kept as written: the catalog's own broken href (a 404)"
    );
    assert_eq!(all[2].authors, ["Jules Verne", "Second Author"]);
    assert_eq!(all[3].authors, ["Jules Verne"]);
    assert_eq!(all[4].authors, ["Jules Verne", "Second Author"]);
    assert_eq!(
        all[5].authors,
        ["Jules Verne"],
        "the other roles are not authors"
    );
    assert_eq!(
        all[6].subjects,
        ["Science Fiction"],
        "a subject as a string"
    );
    assert_eq!(
        all[7].subjects,
        ["Fiction", "Science Fiction"],
        "subjects as strings"
    );
    assert_eq!(
        (all[8].series.as_str(), all[8].series_position.as_str()),
        ("First Series", "")
    );
    assert_eq!(
        (all[9].series.as_str(), all[9].series_position.as_str()),
        ("Prequel Series", "0.2")
    );
    let buy = &all[10].acquisitions[0];
    assert_eq!(
        (buy.kind, buy.price.as_str(), buy.access()),
        (Kind::Buy, "2.99 EUR", Access::NotHere)
    );
    assert!(all[10].download().is_none());
    let sample = &all[11].acquisitions[0];
    assert_eq!(
        (sample.kind, sample.access()),
        (Kind::Sample, Access::None),
        "rel as an array"
    );
    assert_eq!(all[11].access(), Access::None);
    assert_eq!(all[12].acquisitions[0].kind, Kind::Subscribe);
    assert_eq!(all[12].acquisitions[0].price, "4.99 EUR");
    assert_eq!(all[13].acquisitions[0].kind, Kind::Borrow);
    assert_eq!(all[13].access(), Access::NotHere);
}

#[test]
fn a_publication_document_with_what_cannot_be_had_here() {
    let base = "https://opds.example/dune.json";
    let dune = publication(&fixture("opds.example/dune.json"), 0, base, WINDOW).unwrap();
    assert_eq!(dune.title.as_str(), "Dune");
    assert_eq!(dune.subtitle.as_str(), "Book \"One\"");
    assert_eq!(dune.authors, ["Frank Herbert"]);
    assert_eq!(dune.isbn().as_deref(), Some("9780441013593"));
    assert_eq!(dune.language.as_str(), "en, fr");
    assert_eq!(
        dune.publisher.as_str(),
        "Chilton Books",
        "a publisher as an object"
    );
    assert_eq!(dune.year(), "1965");
    assert_eq!(dune.subjects, ["Science Fiction", "Classics"]);
    assert_eq!(
        (dune.series.as_str(), dune.series_position.as_str()),
        ("Dune Chronicles", "1")
    );
    assert_eq!(
        dune.summary(200),
        "On the desert planet Arrakis\u{2026}\nPaul & the Fremen. tabs and\\backslashes"
    );
    let kinds: Vec<_> = dune
        .acquisitions
        .iter()
        .map(|link| (link.kind, link.access()))
        .collect();
    assert_eq!(
        kinds,
        [
            (Kind::Buy, Access::NotHere),
            (Kind::Acquisition, Access::NotHere),
            (Kind::OpenAccess, Access::NotHere),
        ],
        "the first three: the preview is past the cap"
    );
    assert!(dune.acquisitions[1].indirect, "an LCP license");
    assert_eq!(dune.acquisitions[0].price, "9.99 USD");
    assert_eq!(
        dune.acquisitions[2].href,
        "https://opds.example/free/dune.pdf"
    );
    assert!(dune.download().is_none());
    assert_eq!(dune.access(), Access::NotHere);
}

#[test]
fn the_thumbnail_is_the_smallest_decodable_image_tall_enough() {
    let dune = publication(
        &fixture("opds.example/dune.json"),
        0,
        "https://opds.example/dune.json",
        WINDOW,
    )
    .unwrap();
    assert_eq!(dune.images.len(), 2, "the WebP is not kept");
    let pick = |height| dune.thumbnail(height).map(|image| image.href.as_str());
    assert_eq!(
        pick(200),
        Some("https://opds.example/covers/dune-small.jpg")
    );
    assert_eq!(
        pick(300),
        Some("https://opds.example/covers/dune-small.jpg")
    );
    assert_eq!(
        pick(301),
        Some("https://opds.example/covers/dune-large.png")
    );
    assert_eq!(
        pick(2000),
        Some("https://opds.example/covers/dune-large.png"),
        "else the tallest"
    );
    assert_eq!(
        pick(50),
        Some("https://opds.example/covers/dune-small.jpg"),
        "WebP cannot be decoded"
    );
    let first = &all()[0];
    assert_eq!(
        first.thumbnail(120).map(|image| image.href.as_str()),
        Some("https://test.opds.io/assets/centredelaterre/normal.jpg")
    );
}

#[test]
fn download_prefers_open_access() {
    let document = br#"{"metadata": {"title": "Two Ways"}, "links": [
        {"rel": "http://opds-spec.org/acquisition", "href": "/generic.epub", "type": "application/epub+zip"},
        {"rel": "http://opds-spec.org/acquisition/open-access", "href": "/free.epub", "type": "application/epub+zip"}]}"#;
    let both = publication(document, 0, "https://opds.example/", WINDOW).unwrap();
    assert_eq!(
        both.download().unwrap().href,
        "https://opds.example/free.epub"
    );
    let generic =
        br#"{"links": [{"rel": "acquisition", "href": "g.epub", "type": "application/epub+zip"}]}"#;
    let one = publication(generic, 0, "https://opds.example/a/", WINDOW).unwrap();
    assert_eq!(
        one.download().unwrap().href,
        "https://opds.example/a/g.epub"
    );
}

#[test]
fn a_bad_offset_is_malformed() {
    let document = fixture("test.opds.io/2.0/publications.json");
    assert_eq!(
        publication(&document, 5, PUBLICATIONS, WINDOW).err(),
        Some(Error::Malformed)
    );
    assert_eq!(
        publication(&document, 1_000_000, PUBLICATIONS, WINDOW).err(),
        Some(Error::Malformed)
    );
}

#[test]
fn a_full_list_of_acquisitions_keeps_the_download() {
    let document = br#"{"links": [
        {"rel": "http://opds-spec.org/acquisition/buy", "href": "/1", "type": "application/epub+zip"},
        {"rel": "http://opds-spec.org/acquisition/borrow", "href": "/2", "type": "application/epub+zip"},
        {"rel": "http://opds-spec.org/acquisition/subscribe", "href": "/3", "type": "application/epub+zip"},
        {"rel": "http://opds-spec.org/acquisition/sample", "href": "/4", "type": "application/epub+zip"},
        {"rel": "http://opds-spec.org/acquisition/open-access", "href": "/5", "type": "application/epub+zip"},
        {"rel": "http://opds-spec.org/acquisition/open-access", "href": "/6", "type": "application/epub+zip"}]}"#;
    let many = publication(document, 0, "https://opds.example/", WINDOW).unwrap();
    let hrefs: Vec<_> = many
        .acquisitions
        .iter()
        .map(|link| link.href.as_str())
        .collect();
    assert_eq!(
        hrefs,
        [
            "https://opds.example/1",
            "https://opds.example/6",
            "https://opds.example/5"
        ],
        "each download took, in place, the last link that was not a download"
    );
    assert_eq!(many.download().unwrap().access(), Access::Download);
}

#[test]
fn an_indirect_acquisition_is_not_a_download() {
    for indirect in [
        r#"[{"type": "application/epub+zip"}]"#,
        r#"{"type": "application/epub+zip"}"#,
    ] {
        let document = format!(
            r#"{{"links": [{{"rel": "http://opds-spec.org/acquisition/open-access", "href": "x", "type": "application/epub+zip", "properties": {{"indirectAcquisition": {indirect}}}}}]}}"#
        );
        let book = publication(document.as_bytes(), 0, "https://h/", WINDOW).unwrap();
        assert!(book.acquisitions[0].indirect, "{indirect}");
        assert_eq!(book.access(), Access::NotHere, "{indirect}");
        assert!(book.download().is_none());
    }
    let plain = publication(
        br#"{"links": [{"rel": "open-access", "href": "x", "type": "application/epub+zip", "properties": {"indirectAcquisition": null}}]}"#,
        0,
        "https://h/",
        WINDOW,
    )
    .unwrap();
    assert_eq!(
        plain.access(),
        Access::Download,
        "null is no indirect acquisition"
    );
}

#[test]
fn covers_without_a_type_go_by_their_extension() {
    let document = br#"{"images": [
        {"href": "a.webp"}, {"href": "b.JPG?size=small", "height": 100}, {"href": "c.png#x"},
        {"href": "d.gif"}, {"href": "jpg"}]}"#;
    let book = publication(document, 0, "https://h/", WINDOW).unwrap();
    let hrefs: Vec<_> = book
        .images
        .iter()
        .map(|image| image.href.as_str())
        .collect();
    assert_eq!(hrefs, ["https://h/b.JPG?size=small", "https://h/c.png#x"]);
    let long = format!(
        r#"{{"images": [{{"href": "{}.jpg", "type": "image/jpeg"}}]}}"#,
        "p".repeat(600)
    );
    assert!(
        publication(long.as_bytes(), 0, "https://h/", WINDOW)
            .unwrap()
            .images
            .is_empty(),
        "a cover href past 512 bytes"
    );
}

#[test]
fn a_cut_description_says_so() {
    let body =
        "a".repeat(2030) + "<a href=\\\"http://example.org/very/long\\\">link</a> &amp; more";
    let document = format!(r#"{{"metadata": {{"title": "T", "description": "{body}"}}}}"#);
    let book = publication(document.as_bytes(), 0, "https://h/", WINDOW).unwrap();
    assert!(book.description_cut);
    let summary = book.summary(4000);
    assert!(summary.ends_with('\u{2026}'), "{summary}");
    assert!(!summary.contains('<'), "the tag the cut broke is left out");
    assert_eq!(summary.len(), 2030 + '\u{2026}'.len_utf8());
    let short = publication(
        br#"{"metadata": {"description": "<p>Short.</p>"}}"#,
        0,
        "https://h/",
        WINDOW,
    )
    .unwrap();
    assert!(!short.description_cut);
    assert_eq!(short.summary(100), "Short.");
    assert_eq!(short.summary(5), "Sh\u{2026}");
}

#[test]
fn a_series_position_belongs_to_its_series() {
    let read = |series: &str| {
        let document = format!(r#"{{"metadata": {{"belongsTo": {{"series": {series}}}}}}}"#);
        let book = publication(document.as_bytes(), 0, "https://h/", WINDOW).unwrap();
        (
            String::from(book.series.as_str()),
            String::from(book.series_position.as_str()),
        )
    };
    assert_eq!(
        read(r#"[{"position": 3}, {"name": "B", "position": 4}]"#),
        ("B".into(), "4".into())
    );
    assert_eq!(
        read(r#"[{"position": 3}, "C"]"#),
        ("C".into(), String::new())
    );
    assert_eq!(read(r#"{"position": 3}"#), (String::new(), String::new()));
    assert_eq!(
        read(r#"{"name": "D", "position": 2, "position": 7}"#),
        ("D".into(), "7".into()),
        "the last position given"
    );
}
