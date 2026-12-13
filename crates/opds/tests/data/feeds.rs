//! Feed pages indexed: the OPDS test catalog's three feeds and its 404, and
//! the hand-made feeds for what it lacks (pages, sign-in, errors).

use crate::common::{Rows, WINDOW, feed, fixture, leak, publication};
use opds::feed::read_href;
use opds::json::Reader;
use opds::{Access, Error, RowKind};

const HOME: &str = "https://test.opds.io/2.0/home.json";
const NAVIGATION: &str = "https://test.opds.io/2.0/navigation.json";
const PUBLICATIONS: &str = "https://test.opds.io/2.0/publications.json";

#[test]
fn navigation_feed_with_every_kind_of_href() {
    let document = fixture("test.opds.io/2.0/navigation.json");
    let feed = feed(&document, NAVIGATION, WINDOW).unwrap();
    assert_eq!(feed.title, "OPDS 2.0 Test Navigation");
    assert_eq!(feed.rows_vec().len(), 5);
    assert!(
        feed.rows_vec()
            .iter()
            .all(|row| row.kind == RowKind::Navigation && row.group == 0)
    );
    let titles: Vec<_> = feed
        .rows_vec()
        .iter()
        .map(|row| leak(feed.title_of(row)))
        .collect();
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
        .rows_vec()
        .iter()
        .map(|row| feed.href_of(row, document.as_slice()).unwrap())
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
    assert!(!feed.more && !feed.has_next());
}

#[test]
fn home_feed_with_groups() {
    let document = fixture("test.opds.io/2.0/home.json");
    let feed = feed(&document, HOME, WINDOW).unwrap();
    assert_eq!(feed.title, "OPDS 2.0 Test Catalog");
    let rows: Vec<_> = feed
        .rows_vec()
        .iter()
        .map(|row| (row.kind, row.group, leak(feed.title_of(row))))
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
    let href = |row| feed.href_of(&feed.rows_vec()[row], document.as_slice());
    assert_eq!(href(8).as_deref(), Some(PUBLICATIONS));
    assert_eq!(href(14), None);
    assert_eq!(href(17), None);
    assert!(feed.links_to(&feed.rows_vec()[8]) && feed.links_to(&feed.rows_vec()[0]));
    assert!(!feed.links_to(&feed.rows_vec()[14]) && !feed.links_to(&feed.rows_vec()[9]));
    let moby = &feed.rows_vec()[21];
    assert_eq!(leak(feed.authors_of(moby)), "Herman Melville");
    assert_eq!(moby.access, Access::Download);
}

#[test]
fn publications_feed_with_every_edge_case() {
    let document = fixture("test.opds.io/2.0/publications.json");
    let feed = feed(&document, PUBLICATIONS, WINDOW).unwrap();
    assert_eq!(feed.title, "OPDS 2.0 Test Publications");
    assert_eq!(feed.rows_vec().len(), 14);
    let row = |index: usize| {
        let row = &feed.rows_vec()[index];
        (
            leak(feed.title_of(row)),
            leak(feed.authors_of(row)),
            row.access,
        )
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
    assert_eq!(row(10), ("Buy", "Jules Verne", Access::Buy));
    assert_eq!(
        row(11),
        ("Sample", "Jules Verne", Access::None),
        "a sample is not the book"
    );
    assert_eq!(row(12), ("Subscribe", "Jules Verne", Access::Borrow));
    assert_eq!(row(13), ("Borrow", "Jules Verne", Access::Borrow));
    for row in &feed.rows_vec() {
        let at = usize::try_from(row.offset).unwrap();
        assert_eq!(document[at], b'{', "a publication's offset is its object");
    }
}

#[test]
fn a_language_map_follows_the_locale() {
    let document = fixture("test.opds.io/2.0/publications.json");
    let mut window = [0; 256];
    let mut reader = Reader::new(document.as_slice(), &mut window);
    let feed = opds::Feed::read(&mut reader, PUBLICATIONS, "fr").unwrap();
    assert_eq!(
        leak(feed.title_of(&feed.rows_vec()[1])),
        "Titre en plusieurs langues"
    );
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
fn pages_follow_next_onto_one_list() {
    let first_page = fixture("opds.example/paged/1.json");
    let mut list = feed(&first_page, "https://opds.example/paged/1.json", WINDOW).unwrap();
    let second = list.next(first_page.as_slice());
    assert_eq!(
        second.as_deref(),
        Some("https://opds.example/paged/2.json"),
        "after the publications"
    );
    assert!(list.has_next());
    assert_eq!(list.len(), 2, "facets are read past, not offered");
    assert_eq!(
        leak(list.authors_of(&list.rows_vec()[1])),
        "Ben Author, Cy Author"
    );
    assert_eq!(
        list.rows_vec()[1].access,
        Access::NotHere,
        "a PDF the reader cannot open"
    );
    let second_page = fixture("opds.example/paged/2.json");
    let mut window = vec![0; WINDOW];
    let mut reader = Reader::new(second_page.as_slice(), &mut window);
    list.append(&mut reader, &second.unwrap(), "").unwrap();
    assert_eq!(list.pages(), 2);
    assert_eq!(list.next(second_page.as_slice()), None);
    assert!(!list.has_next());
    let rows = list.rows_vec();
    assert_eq!(rows.len(), 3, "the second page's row after the first's");
    assert_eq!(
        (rows[2].page, rows[2].access),
        (1, Access::Borrow),
        "a loan"
    );
    assert_eq!(list.parts().count(), 1, "one list");
    assert_eq!(
        list.base_of(1).as_deref(),
        Some("https://opds.example/paged/2.json")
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
    assert!(dune.rows_vec().is_empty());
    let auth = feed(
        &fixture("opds.example/auth.json"),
        "https://opds.example/auth.json",
        WINDOW,
    );
    assert_eq!(auth.err(), Some(Error::NeedsSignIn));
}

/// A publication's subjects, by name: a string, an object with a name (a
/// language map or a string), or an array of either. A name past its cap is
/// cut; one past the cap of them all is left out. An object's first link
/// with an href is where it leads.
#[test]
fn a_publications_subjects_are_kept_by_name() {
    let subjects = |subject: &str| {
        let document = format!(r#"{{"metadata": {{"title": "T", "subject": {subject}}}}}"#);
        let book = publication(document.as_bytes(), 0, WINDOW).unwrap();
        book.subjects().map(String::from).collect::<Vec<_>>()
    };
    assert_eq!(subjects(r#""Science Fiction""#), ["Science Fiction"]);
    assert_eq!(
        subjects(
            r#"["Fiction", {"name": "Classics", "code": "C"}, {"name": {"en": "Space"}}, 7, " "]"#
        ),
        ["Fiction", "Classics", "Space"]
    );
    assert_eq!(subjects("{}"), [""; 0]);
    let long = "n".repeat(200);
    let many = subjects(&format!(
        r#"["{long}", "{long}", "{long}", "{long}", "Short"]"#
    ));
    let cut = "n".repeat(opds::publication::SUBJECT_MAX);
    // Two cut names and a newline are 193 bytes: a third would pass 256,
    // and "Short" still fits.
    assert_eq!(many, [cut.as_str(), &cut, "Short"]);
    let seventeen = (0..17)
        .map(|index| format!("\"{index}\""))
        .collect::<Vec<_>>()
        .join(",");
    assert_eq!(subjects(&format!("[{seventeen}]")).len(), 16, "at most 16");

    let document = fixture("opds.example/dune.json");
    let dune = publication(&document, 0, WINDOW).unwrap();
    assert_eq!(dune.subjects().next(), Some("Science Fiction"));
    assert_eq!(dune.subjects().count(), 7);
    let at = dune.subject_link(0).unwrap();
    assert_eq!(
        read_href(document.as_slice(), at, "https://opds.example/dune.json").as_deref(),
        Some("https://opds.example/subjects/science-fiction.json")
    );
    assert_eq!((dune.subject_link(1), dune.subject_link(7)), (None, None));

    // The first link with an href, of a list; a link alone, or an href
    // that is not a string, is none.
    let linked = br#"{"metadata": {"title": "T", "subject": [{"name": "A", "links": [{"rel": "x"}, {"href": "b.json"}, {"href": "c.json"}]}, {"links": [{"href": "d.json"}], "name": "D"}, {"name": "E", "links": [{"href": 5}]}, {"name": "F", "links": {"href": "f.json"}}]}}"#;
    let book = publication(linked, 0, WINDOW).unwrap();
    let hrefs: Vec<_> = (0..4)
        .map(|index| read_href(linked.as_slice(), book.subject_link(index)?, "https://h/"))
        .collect();
    let [second, fourth] = ["https://h/b.json", "https://h/d.json"].map(String::from);
    assert_eq!(hrefs, [Some(second), Some(fourth), None, None]);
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
    assert!(empty.rows_vec().is_empty());
    assert!(!empty.publication && !empty.more);
}

#[test]
fn a_member_of_the_wrong_shape_is_skipped_once() {
    // Each odd value must be skipped alone, not with the member after it.
    let document = br#"{"metadata": "odd", "links": {"odd": 1}, "groups": [7, {"metadata": [1], "links": "x", "publications": [
        {"metadata": {"title": "Kept", "belongsTo": "odd", "author": "A"}, "links": 3}]}]}"#;
    let feed = feed(document, HOME, WINDOW).unwrap();
    let rows: Vec<_> = feed
        .rows_vec()
        .iter()
        .map(|row| {
            (
                row.kind,
                leak(feed.title_of(row)),
                leak(feed.authors_of(row)),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            (RowKind::Heading, "", ""),
            (RowKind::Publication, "Kept", "A")
        ]
    );
    let details = publication(
        br#"{"metadata": {"belongsTo": "odd", "title": "T", "subject": {"odd": 1}, "language": 5, "description": "D"}, "images": {}, "links": [1, "x", {"rel": "acquisition", "href": "a.epub", "type": "application/epub+zip"}]}"#,
        0,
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
    let kinds: Vec<_> = feed.rows_vec().iter().map(|row| row.kind).collect();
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
fn a_locale_matches_its_language_and_regions_only() {
    let title = |locale: &str| {
        let document =
            br#"{"metadata": {"title": {"eng": "Three letters", "en-GB": "British", "en": "English"}}, "navigation": []}"#;
        let mut window = [0; 16];
        let mut reader = Reader::new(document.as_slice(), &mut window);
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
            let heading = part
                .heading
                .map(|index| leak(feed.title_of(&feed.rows_vec()[index])));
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
    assert_eq!(count + headings, feed.rows_vec().len(), "every row once");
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
