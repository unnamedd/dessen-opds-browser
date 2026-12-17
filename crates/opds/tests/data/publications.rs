//! Publication details, read again from the offsets the index recorded.

use crate::common::{Rows, WINDOW, feed, fixture, publication};
use opds::publication::{COVER_SLOTS, Kind, cover_key};
use opds::{Access, Error};

const PUBLICATIONS: &str = "https://test.opds.io/2.0/publications.json";

fn all() -> Vec<opds::Publication> {
    let document = fixture("test.opds.io/2.0/publications.json");
    let feed = feed(&document, PUBLICATIONS, WINDOW).unwrap();
    feed.rows_vec()
        .iter()
        .map(|row| publication(&document, row.offset, WINDOW).unwrap())
        .collect()
}

#[test]
fn every_field_of_the_first_publication() {
    let first = &all()[0];
    assert_eq!(first.title.as_str(), "Voyage au centre de la Terre");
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
    assert_eq!(
        (first.series.as_str(), first.series_position.as_str()),
        ("Les classiques SF de Verne", "5")
    );
    assert_eq!(
        first.identifier.as_str(),
        "http://fr.feedbooks.com/book/1474/voyage-au-centre-de-la-terre"
    );
    assert_eq!(first.isbn(), None, "a Feedbooks URL is not an ISBN");
    assert_eq!(first.acquisitions.len(), 1);
    let download = first.acquisition().unwrap();
    let document = fixture("test.opds.io/2.0/publications.json");
    assert_eq!(
        download.href(document.as_slice(), PUBLICATIONS).as_deref(),
        Some("https://test.opds.io/assets/centredelaterre/file.epub")
    );
    assert_eq!(download.kind, Kind::OpenAccess);
    assert_eq!(first.access(), Access::Download);
}

#[test]
fn every_shape_the_test_catalog_uses() {
    let all = all();
    assert_eq!(all[1].title.as_str(), "Title in multiple languages");
    assert_eq!(all[1].language.as_str(), "fr, en", "language as an array");
    assert_eq!(all[2].authors, ["Jules Verne", "Second Author"]);
    assert_eq!(all[3].authors, ["Jules Verne"]);
    assert_eq!(all[4].authors, ["Jules Verne", "Second Author"]);
    assert_eq!(
        all[5].authors,
        ["Jules Verne"],
        "the other roles are not authors"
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
    assert_eq!((buy.kind, buy.access()), (Kind::Buy, Access::Buy));
    assert_eq!(all[10].acquisition().map(|link| link.kind), Some(Kind::Buy));
    let sample = &all[11].acquisitions[0];
    assert_eq!(
        (sample.kind, sample.access()),
        (Kind::Sample, Access::None),
        "rel as an array"
    );
    assert_eq!(all[11].access(), Access::None);
    assert_eq!(all[12].acquisitions[0].kind, Kind::Subscribe);
    assert_eq!(all[13].acquisitions[0].kind, Kind::Borrow);
    assert_eq!(all[13].access(), Access::Borrow);
}

#[test]
fn a_publication_document_with_what_cannot_be_had_here() {
    let base = "https://opds.example/dune.json";
    let document = fixture("opds.example/dune.json");
    let dune = publication(&document, 0, WINDOW).unwrap();
    assert_eq!(dune.title.as_str(), "Dune");
    assert_eq!(dune.authors, ["Frank Herbert"]);
    assert_eq!(dune.isbn().as_deref(), Some("9780441013593"));
    assert_eq!(dune.language.as_str(), "en, fr");
    assert_eq!(
        dune.publisher.as_str(),
        "Chilton Books",
        "a publisher as an object"
    );
    assert_eq!(dune.year(), "1965");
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
            (Kind::Buy, Access::Buy),
            (Kind::Acquisition, Access::NotHere),
            (Kind::OpenAccess, Access::NotHere),
        ],
        "the first three: the preview is past the cap"
    );
    assert!(dune.acquisitions[1].indirect, "an LCP license");
    assert_eq!(
        dune.acquisitions[2]
            .href(document.as_slice(), base)
            .as_deref(),
        Some("https://opds.example/free/dune.pdf")
    );
    assert_eq!(dune.acquisition().map(|link| link.kind), Some(Kind::Buy));
    assert_eq!(dune.access(), Access::Buy);
}

#[test]
fn download_prefers_open_access() {
    let document = br#"{"metadata": {"title": "Two Ways"}, "links": [
        {"rel": "http://opds-spec.org/acquisition", "href": "/generic.epub", "type": "application/epub+zip"},
        {"rel": "http://opds-spec.org/acquisition/open-access", "href": "/free.epub", "type": "application/epub+zip"}]}"#;
    let both = publication(document, 0, WINDOW).unwrap();
    let href = |book: &opds::Publication, document: &[u8], base: &str| {
        book.acquisition()?.href(document, base)
    };
    assert_eq!(
        href(&both, document, "https://opds.example/").as_deref(),
        Some("https://opds.example/free.epub")
    );
    let generic =
        br#"{"links": [{"rel": "acquisition", "href": "g.epub", "type": "application/epub+zip"}]}"#;
    let one = publication(generic, 0, WINDOW).unwrap();
    assert_eq!(
        href(&one, generic, "https://opds.example/a/").as_deref(),
        Some("https://opds.example/a/g.epub")
    );
}

#[test]
fn a_bad_offset_is_malformed() {
    let document = fixture("test.opds.io/2.0/publications.json");
    assert_eq!(
        publication(&document, 5, WINDOW).err(),
        Some(Error::Malformed)
    );
    assert_eq!(
        publication(&document, 1_000_000, WINDOW).err(),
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
    let many = publication(document, 0, WINDOW).unwrap();
    let hrefs: Vec<_> = many
        .acquisitions
        .iter()
        .map(|link| {
            link.href(document.as_slice(), "https://opds.example/")
                .unwrap()
        })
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
    assert_eq!(many.acquisition().unwrap().access(), Access::Download);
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
        let book = publication(document.as_bytes(), 0, WINDOW).unwrap();
        assert!(book.acquisitions[0].indirect, "{indirect}");
        assert_eq!(book.access(), Access::NotHere, "{indirect}");
        assert!(book.acquisition().is_none());
    }
    let plain = publication(
        br#"{"links": [{"rel": "open-access", "href": "x", "type": "application/epub+zip", "properties": {"indirectAcquisition": null}}]}"#,
        0,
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
fn a_cut_description_says_so() {
    let body =
        "a".repeat(2030) + "<a href=\\\"http://example.org/very/long\\\">link</a> &amp; more";
    let document = format!(r#"{{"metadata": {{"title": "T", "description": "{body}"}}}}"#);
    let book = publication(document.as_bytes(), 0, WINDOW).unwrap();
    assert!(book.description_cut);
    let summary = book.summary(4000);
    assert!(summary.ends_with('\u{2026}'), "{summary}");
    assert!(!summary.contains('<'), "the tag the cut broke is left out");
    assert_eq!(summary.len(), 2030 + '\u{2026}'.len_utf8());
    let short = publication(
        br#"{"metadata": {"description": "<p>Short.</p>"}}"#,
        0,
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
        let book = publication(document.as_bytes(), 0, WINDOW).unwrap();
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

#[test]
fn the_cover_is_the_shortest_image_that_fills_the_box() {
    let document = fixture("test.opds.io/2.0/publications.json");
    // small.jpg is 110 tall, under COVER_HEIGHT; normal.jpg 346.
    assert_eq!(opds::publication::COVER_HEIGHT, 120);
    assert_eq!(
        all()[0].cover(document.as_slice(), PUBLICATIONS).as_deref(),
        Some("https://test.opds.io/assets/centredelaterre/normal.jpg"),
        "none short enough that fills the box: the tallest"
    );
    let home = fixture("test.opds.io/2.0/home.json");
    let base = "https://test.opds.io/2.0/home.json";
    let feed = feed(&home, base, WINDOW).unwrap();
    let moby = feed
        .rows_vec()
        .iter()
        .filter(|row| row.kind == opds::RowKind::Publication)
        .map(|row| publication(&home, row.offset, WINDOW).unwrap())
        .find(|book| book.title.as_str() == "Moby-Dick")
        .expect("Moby-Dick");
    // small.jpg is 169 tall, normal.jpg 400: the shorter fills the box.
    assert_eq!(
        moby.cover(home.as_slice(), base).as_deref(),
        Some("https://test.opds.io/assets/moby/small.jpg")
    );
    assert!(!moby.cover_png, "a JPEG");
}

#[test]
fn the_cover_says_whether_it_is_a_png() {
    // The board picks its decoder by the file's name: the app names the
    // fetched picture by the type the feed gives.
    let document = br#"{"metadata": {"title": "T"}, "images": [
        {"href": "a.png", "type": "image/png", "height": 300},
        {"href": "b.jpg", "type": "image/jpeg", "height": 600}]}"#;
    let book = publication(document, 0, WINDOW).unwrap();
    assert_eq!(
        book.cover(document.as_slice(), "https://opds.example/")
            .as_deref(),
        Some("https://opds.example/a.png")
    );
    assert!(book.cover_png);
    let document = br#"{"metadata": {"title": "T"}, "images": [{"href": "c"}]}"#;
    let book = publication(document, 0, WINDOW).unwrap();
    assert_ne!(book.cover, 0, "no type: taken, as a JPEG");
    assert!(!book.cover_png);
}

#[test]
fn an_image_the_board_cannot_decode_is_left_out() {
    let document = fixture("opds.example/dune.json");
    let dune = publication(&document, 0, WINDOW).unwrap();
    // A PNG 1200 tall, a WebP 100 tall and a JPEG 300 tall: the WebP would
    // be the shortest, but the board does not read it.
    assert_eq!(
        dune.cover(document.as_slice(), "https://opds.example/dune.json")
            .as_deref(),
        Some("https://opds.example/covers/dune-small.jpg")
    );
    // A WebP that would fill the box best is passed over for the JPEG.
    let document = br#"{"metadata": {"title": "T"}, "images": [
        {"href": "a.webp", "type": "image/webp", "height": 150},
        {"href": "b.jpg", "height": 300}]}"#;
    let book = publication(document, 0, WINDOW).unwrap();
    assert_eq!(
        book.cover(document.as_slice(), "https://opds.example/")
            .as_deref(),
        Some("https://opds.example/b.jpg")
    );
    let none = opds::Publication::default();
    assert_eq!(
        none.cover(document.as_slice(), "https://opds.example/dune.json"),
        None
    );
}

#[test]
fn a_cover_is_cached_by_its_address_and_height() {
    let address = "https://opds.example/covers/stalled.jpg";
    let key = cover_key(address, 150);
    // The key of the converted cover tests/fixtures/storage/kept holds.
    assert_eq!(key, 0x001f_92ea_u32.to_le_bytes());
    assert_eq!(key, cover_key(address, 150), "the same every time");
    assert_ne!(key, cover_key(address, 151), "another height");
    assert_ne!(key, cover_key("https://opds.example/covers/first.png", 150));
}

#[test]
fn the_cached_covers_fit_a_few_hundred_kilobytes() {
    // A 1-bit BMP: 62 bytes of header and palette, rows padded to 4 bytes.
    let bmp = |width: usize, height: usize| 62 + height * width.div_ceil(32) * 4;
    assert_eq!(bmp(97, 150), 2_462, "the kept fixture's size");
    // A square cover, at the box's 150 px; then at twice that.
    assert!(COVER_SLOTS * bmp(150, 150) <= 100 * 1024);
    assert!(COVER_SLOTS * bmp(300, 300) <= 400 * 1024);
}
