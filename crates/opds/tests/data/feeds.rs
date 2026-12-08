//! Feed pages indexed: the OPDS test catalog's three feeds and its 404, and
//! the hand-made feeds for what it lacks (pages, search, sign-in, errors).

use crate::common::{WINDOW, feed, fixture};
use opds::{Access, Error, RowKind};

const HOME: &str = "https://test.opds.io/2.0/home.json";
const NAVIGATION: &str = "https://test.opds.io/2.0/navigation.json";
const PUBLICATIONS: &str = "https://test.opds.io/2.0/publications.json";

#[test]
fn navigation_feed_with_every_kind_of_href() {
    let feed = feed(
        &fixture("test.opds.io/2.0/navigation.json"),
        NAVIGATION,
        WINDOW,
    )
    .unwrap();
    assert_eq!(feed.title, "OPDS 2.0 Test Navigation");
    assert_eq!(feed.rows.len(), 5);
    assert!(
        feed.rows
            .iter()
            .all(|row| row.kind == RowKind::Navigation && row.group == 0)
    );
    let titles: Vec<_> = feed.rows.iter().map(|row| feed.title_of(row)).collect();
    assert_eq!(
        titles,
        [
            "Best Selling (Absolute URI)",
            "New Releases (Relative URI)",
            "Staff Picks (Also Relative)",
            "Categories (404)",
            "Explore (Navigation Feed)",
        ]
    );
    let hrefs: Vec<_> = feed
        .rows
        .iter()
        .map(|row| feed.href_of(row).unwrap())
        .collect();
    assert_eq!(
        hrefs,
        [
            "https://test.opds.io/2.0/home.json",
            "https://test.opds.io/2.0/home.json",
            "https://test.opds.io/2.0/home.json",
            "https://test.opds.io/2.0/404.json",
            "https://test.opds.io/2.0/navigation.json",
        ]
    );
    assert!(!feed.more && !feed.can_search() && feed.next().is_none());
}

#[test]
fn home_feed_with_groups() {
    let feed = feed(&fixture("test.opds.io/2.0/home.json"), HOME, WINDOW).unwrap();
    assert_eq!(feed.title, "OPDS 2.0 Test Catalog");
    let rows: Vec<_> = feed
        .rows
        .iter()
        .map(|row| (row.kind, row.group, feed.title_of(row)))
        .collect();
    let navigation = |title| (RowKind::Navigation, 0, title);
    let heading = |group, title| (RowKind::Heading, group, title);
    let book = |group, title| (RowKind::Publication, group, title);
    assert_eq!(
        rows,
        [
            navigation("Explore (Navigation Feed)"),
            navigation("French Books (Publications Feed)"),
            navigation("Third Link"),
            navigation("Fourth Link"),
            navigation("Fifth Link"),
            navigation("Sixth Link"),
            navigation("Seventh Link"),
            navigation("Eight Link"),
            heading(1, "French Classics"),
            book(1, "Voyage au centre de la Terre"),
            book(1, "Le Rouge et le Noir"),
            book(1, "Le Myst\u{e8}re de la chambre jaune"),
            book(1, "Madame Bovary"),
            book(1, "Du c\u{f4}t\u{e9} de chez Swann"),
            heading(2, "More Navigation"),
            (RowKind::Navigation, 2, "French Books"),
            (RowKind::Navigation, 2, "English Books"),
            heading(3, "English Classics"),
            book(3, "Moby-Dick"),
            book(3, "Romeo and Juliet"),
            book(3, "Jane Eyre"),
            book(0, "Moby-Dick"),
            book(0, "Le Myst\u{e8}re de la chambre jaune"),
        ]
    );
    // "See all" is the group's self link; the others have none.
    assert_eq!(feed.href_of(&feed.rows[8]).as_deref(), Some(PUBLICATIONS));
    assert_eq!(feed.href_of(&feed.rows[14]), None);
    assert_eq!(feed.href_of(&feed.rows[17]), None);
    assert!(feed.links_to(&feed.rows[8]) && feed.links_to(&feed.rows[0]));
    assert!(!feed.links_to(&feed.rows[14]) && !feed.links_to(&feed.rows[9]));
    let moby = &feed.rows[21];
    assert_eq!(feed.authors_of(moby), "Herman Melville");
    assert_eq!(moby.access, Access::Download);
}

#[test]
fn publications_feed_with_every_edge_case() {
    let document = fixture("test.opds.io/2.0/publications.json");
    let feed = feed(&document, PUBLICATIONS, WINDOW).unwrap();
    assert_eq!(feed.title, "OPDS 2.0 Test Publications");
    assert_eq!(feed.items, Some(14));
    assert_eq!(feed.rows.len(), 14);
    let row = |index: usize| {
        let row = &feed.rows[index];
        (feed.title_of(row), feed.authors_of(row), row.access)
    };
    let download = Access::Download;
    assert_eq!(
        row(0),
        ("Voyage au centre de la Terre", "Jules Verne", download)
    );
    assert_eq!(
        row(1),
        ("Title in multiple languages", "Jules Verne", download),
        "a language map"
    );
    assert_eq!(
        row(2),
        ("Multiple Authors", "Jules Verne, Second Author", download)
    );
    assert_eq!(row(3), ("Author Using an Object", "Jules Verne", download));
    assert_eq!(
        row(4),
        (
            "Multiple Authors Using Objects",
            "Jules Verne, Second Author",
            download
        )
    );
    assert_eq!(
        row(5),
        ("All Contributors", "Jules Verne", download),
        "only authors"
    );
    assert_eq!(row(10), ("Buy", "Jules Verne", Access::NotHere));
    assert_eq!(
        row(11),
        ("Sample", "Jules Verne", Access::None),
        "a sample is not the book"
    );
    assert_eq!(row(12), ("Subscribe", "Jules Verne", Access::NotHere));
    assert_eq!(row(13), ("Borrow", "Jules Verne", Access::NotHere));
    for row in &feed.rows {
        let at = usize::try_from(row.offset).unwrap();
        assert_eq!(document[at], b'{', "a publication's offset is its object");
    }
}

#[test]
fn a_language_map_follows_the_locale() {
    let document = fixture("test.opds.io/2.0/publications.json");
    let mut window = [0; 256];
    let mut reader = opds::json::Reader::new(document.as_slice(), &mut window);
    let feed = opds::Feed::read(&mut reader, PUBLICATIONS, "fr").unwrap();
    assert_eq!(feed.title_of(&feed.rows[1]), "Titre en plusieurs langues");
}

#[test]
fn a_404_page_is_not_a_feed() {
    let page = fixture("test.opds.io/2.0/404.json");
    assert_eq!(fixture("test.opds.io/2.0/404.json.status"), b"404\n");
    assert_eq!(
        feed(&page, "https://test.opds.io/2.0/404.json", WINDOW).err(),
        Some(Error::NotOpds)
    );
    let error = fixture("opds.example/error.json");
    assert_eq!(
        feed(&error, "https://opds.example/error.json", WINDOW).err(),
        Some(Error::NotOpds)
    );
    let atom = fixture("opds.example/atom.xml");
    assert_eq!(
        feed(&atom, "https://opds.example/atom.xml", WINDOW).err(),
        Some(Error::NotOpds)
    );
    assert_eq!(
        feed(b"{\"a\": 1}", HOME, WINDOW).err(),
        Some(Error::NotOpds),
        "JSON, not OPDS"
    );
    assert_eq!(feed(b"[]", HOME, WINDOW).err(), Some(Error::NotOpds));
    assert_eq!(feed(b"", HOME, WINDOW).err(), Some(Error::NotOpds));
}

#[test]
fn pages_follow_next_and_previous() {
    let first = feed(
        &fixture("opds.example/paged/1.json"),
        "https://opds.example/paged/1.json",
        WINDOW,
    )
    .unwrap();
    assert_eq!(
        first.next().as_deref(),
        Some("https://opds.example/paged/2.json"),
        "after the publications"
    );
    assert_eq!(first.previous(), None);
    assert!(first.has_next() && !first.has_previous());
    assert_eq!(
        first.first().as_deref(),
        Some("https://opds.example/paged/1.json")
    );
    assert_eq!(
        first.last().as_deref(),
        Some("https://opds.example/paged/2.json")
    );
    assert_eq!(first.rows.len(), 2, "facets are read past, not offered");
    assert_eq!(first.authors_of(&first.rows[1]), "Ben Author, Cy Author");
    assert_eq!(
        first.rows[1].access,
        Access::NotHere,
        "a PDF the reader cannot open"
    );
    let second = feed(
        &fixture("opds.example/paged/2.json"),
        "https://opds.example/paged/2.json",
        WINDOW,
    )
    .unwrap();
    assert_eq!(
        second.previous().as_deref(),
        Some("https://opds.example/paged/1.json"),
        "rel prev"
    );
    assert_eq!(second.next(), None);
    assert!(second.has_previous() && !second.has_next());
    assert_eq!(second.rows[0].access, Access::NotHere, "a loan");
}

#[test]
fn search_expands_the_template_then_resolves_it() {
    let first = feed(
        &fixture("opds.example/paged/1.json"),
        "https://opds.example/paged/1.json",
        WINDOW,
    )
    .unwrap();
    assert!(first.can_search());
    let address = first.search(" verne ").unwrap();
    assert_eq!(address, "https://opds.example/search?query=verne");
    // The fixture for that URL, named as dsn's net= layout names it.
    let results = feed(
        &fixture("opds.example/search%3Fquery=verne"),
        &address,
        WINDOW,
    )
    .unwrap();
    assert_eq!(results.title, "Search: verne");
    assert_eq!(
        results.title_of(&results.rows[0]),
        "Voyage au centre de la Terre"
    );
    assert_eq!(
        first.search("Jules Verne & co").unwrap(),
        "https://opds.example/search?query=Jules%20Verne%20%26%20co"
    );
}

#[test]
fn a_publication_document_and_a_sign_in() {
    let dune = feed(
        &fixture("opds.example/dune.json"),
        "https://opds.example/dune.json",
        WINDOW,
    )
    .unwrap();
    assert!(dune.publication);
    assert!(dune.rows.is_empty());
    let auth = feed(
        &fixture("opds.example/auth.json"),
        "https://opds.example/auth.json",
        WINDOW,
    );
    assert_eq!(auth.err(), Some(Error::NeedsSignIn));
}

#[test]
fn a_cut_download_is_malformed() {
    let broken = fixture("opds.example/broken.json");
    assert_eq!(
        feed(&broken, "https://opds.example/broken.json", WINDOW).err(),
        Some(Error::Malformed)
    );
}

#[test]
fn an_empty_feed_is_a_feed() {
    let empty = feed(
        br#"{"metadata": {"title": "Nothing"}, "links": [], "publications": []}"#,
        HOME,
        WINDOW,
    )
    .unwrap();
    assert!(empty.rows.is_empty());
    assert!(!empty.publication && !empty.more);
}

#[test]
fn a_member_of_the_wrong_shape_is_skipped_once() {
    // Each odd value must be skipped alone, not with the member after it.
    let document = br#"{"metadata": "odd", "links": {"odd": 1}, "groups": [7, {"metadata": [1], "links": "x", "publications": [
        {"metadata": {"title": "Kept", "belongsTo": "odd", "author": "A"}, "links": 3}]}]}"#;
    let feed = feed(document, HOME, WINDOW).unwrap();
    let rows: Vec<_> = feed
        .rows
        .iter()
        .map(|row| (row.kind, feed.title_of(row), feed.authors_of(row)))
        .collect();
    assert_eq!(
        rows,
        [
            (RowKind::Heading, "", ""),
            (RowKind::Publication, "Kept", "A")
        ]
    );
    let details = crate::common::publication(
        br#"{"metadata": {"belongsTo": "odd", "title": "T", "subject": {"odd": 1}, "language": 5, "description": "D"}, "images": {}, "links": [1, "x", {"rel": "acquisition", "href": "a.epub", "type": "application/epub+zip"}]}"#,
        0,
        HOME,
        WINDOW,
    )
    .unwrap();
    assert_eq!(
        (details.title.as_str(), details.description.as_str()),
        ("T", "D")
    );
    assert_eq!(details.acquisitions.len(), 1);
}

#[test]
fn an_opds_1_link_is_not_a_feed_here_however_long_its_type() {
    let document = br#"{"metadata": {"title": "T"}, "navigation": [
        {"href": "a.xml", "title": "Atom", "type": "application/atom+xml;profile=opds-catalog;kind=navigation"},
        {"href": "b.xml", "title": "Short", "type": "application/atom+xml"},
        {"href": "c.json", "title": "Long JSON", "type": "application/opds+json; charset=utf-8; profile=something-long"},
        {"href": "d", "title": "Untyped"}]}"#;
    let feed = feed(document, HOME, WINDOW).unwrap();
    let kinds: Vec<_> = feed.rows.iter().map(|row| row.kind).collect();
    assert_eq!(
        kinds,
        [
            RowKind::Other,
            RowKind::Other,
            RowKind::Navigation,
            RowKind::Navigation
        ]
    );
}

#[test]
fn only_a_templated_opds_search_is_offered() {
    let search = |link: &str| {
        let document =
            format!(r#"{{"metadata": {{"title": "T"}}, "navigation": [], "links": [{link}]}}"#);
        feed(document.as_bytes(), HOME, WINDOW).unwrap().search("q")
    };
    assert_eq!(
        search(r#"{"rel": "search", "href": "/s{?query}", "type": "application/opds+json", "templated": true}"#).as_deref(),
        Some("https://test.opds.io/s?query=q")
    );
    assert_eq!(
        search(
            r#"{"rel": "search", "href": "/s{?query}", "type": "application/opensearchdescription+xml", "templated": true}"#
        ),
        None,
        "an OpenSearch description is XML"
    );
    assert_eq!(
        search(r#"{"rel": "search", "href": "/s", "type": "application/opds+json"}"#),
        None,
        "not a template"
    );
    assert_eq!(
        search(r#"{"rel": "search", "href": "/s{?query}", "type": "application/opds+json"}"#)
            .as_deref(),
        Some("https://test.opds.io/s?query=q"),
        "a template without `templated`"
    );
}

#[test]
fn a_locale_matches_its_language_and_regions_only() {
    let title = |locale: &str| {
        let document =
            br#"{"metadata": {"title": {"eng": "Three letters", "en-GB": "British", "en": "English"}}, "navigation": []}"#;
        let mut window = [0; 16];
        let mut reader = opds::json::Reader::new(document.as_slice(), &mut window);
        opds::Feed::read(&mut reader, HOME, locale).unwrap().title
    };
    assert_eq!(
        title("en"),
        "British",
        "\"en\" is \"en-GB\", the first match"
    );
    assert_eq!(title("eng"), "Three letters");
    assert_eq!(title("e"), "Three letters", "no match: the first");
    assert_eq!(title("EN"), "British", "case does not matter");
}

#[test]
fn parts_put_the_feed_s_own_rows_first_then_each_group() {
    let feed = feed(&fixture("test.opds.io/2.0/home.json"), HOME, WINDOW).unwrap();
    let parts: Vec<_> = feed
        .parts()
        .map(|part| {
            let heading = part.heading.map(|index| feed.title_of(&feed.rows[index]));
            (heading, part.publications, part.rows)
        })
        .collect();
    assert_eq!(
        parts,
        [
            (None, false, 0..8),
            (None, true, 21..23),
            (Some("French Classics"), true, 9..14),
            (Some("More Navigation"), false, 15..17),
            (Some("English Classics"), true, 18..21),
        ]
    );
    let count: usize = parts.iter().map(|(_, _, rows)| rows.len()).sum();
    let headings = parts
        .iter()
        .filter(|(heading, _, _)| heading.is_some())
        .count();
    assert_eq!(count + headings, feed.rows.len(), "every row once");
}

#[test]
fn parts_split_a_group_by_sort_and_keep_an_empty_heading() {
    let feed = feed(
        br#"{"metadata": {"title": "Mixed"}, "groups": [
            {"metadata": {"title": "Empty"}},
            {"metadata": {"title": "Both"},
             "navigation": [{"href": "a.json", "title": "A", "type": "application/opds+json"}],
             "publications": [{"metadata": {"title": "B"}, "links": []}]}
        ]}"#,
        HOME,
        WINDOW,
    )
    .unwrap();
    let parts: Vec<_> = feed
        .parts()
        .map(|part| (part.heading, part.publications, part.rows))
        .collect();
    assert_eq!(
        parts,
        [
            (Some(0), false, 1..1),
            (Some(1), false, 2..3),
            (None, true, 3..4),
        ]
    );
    assert_eq!(
        feed.parts().count(),
        3,
        "an iterator that ends, run again from the start"
    );
    let empty = feed_of_nothing();
    assert_eq!(empty.parts().next(), None);
}

fn feed_of_nothing() -> opds::Feed {
    feed(
        br#"{"metadata": {"title": "Nothing"}, "publications": []}"#,
        HOME,
        WINDOW,
    )
    .unwrap()
}

#[test]
fn a_compacted_feed_keeps_its_rows_in_the_room_they_use() {
    let mut feed = feed(
        &fixture("test.opds.io/2.0/navigation.json"),
        NAVIGATION,
        WINDOW,
    )
    .unwrap();
    let before: Vec<(String, Option<String>)> = feed
        .rows
        .iter()
        .map(|row| (String::from(feed.title_of(row)), feed.href_of(row)))
        .collect();
    assert!(
        feed.rows.capacity() >= opds::feed::ROWS_MAX,
        "read into the fixed room"
    );
    feed.compact();
    assert_eq!(feed.rows.capacity(), feed.rows.len());
    let after: Vec<(String, Option<String>)> = feed
        .rows
        .iter()
        .map(|row| (String::from(feed.title_of(row)), feed.href_of(row)))
        .collect();
    assert_eq!(after, before, "the same rows, titles and links");
}
