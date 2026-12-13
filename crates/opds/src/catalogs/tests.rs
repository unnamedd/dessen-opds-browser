//! The saved list: reading, adding, editing in place and removing.

use super::*;

fn named(title: &str, address: &str) -> Catalog {
    Catalog {
        title: String::from(title),
        url: String::from(address),
        ..Catalog::default()
    }
}

/// The desktop runner's `dsn_device_id`, the screen tests' key.
const DESKTOP_ID: &[u8] = b"00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

fn desktop() -> DeviceKey {
    DeviceKey::from_hex(DESKTOP_ID).unwrap()
}

fn parse(text: &str) -> Option<Vec<Catalog>> {
    let mut window = [0; 9];
    read(
        &mut Reader::new(text.as_bytes(), &mut window),
        Some(&desktop()),
    )
    .map(|(read, _)| read)
}

fn write(catalogs: &[Catalog]) -> String {
    super::write(catalogs, Some(&desktop()))
}

#[test]
fn saved_lists_round_trip() {
    let mut catalogs = built_in();
    assert!(add(&mut catalogs, from_input("example.org/opds").unwrap()).is_some());
    assert!(
        add(
            &mut catalogs,
            Catalog {
                title: String::from("Quote \" back \\ tab\t \u{e9}"),
                url: String::from("https://q.test/"),
                ..Catalog::default()
            }
        )
        .is_some()
    );
    let text = write(&catalogs);
    assert_eq!(
        text,
        "[\n{\"title\": \"OPDS Test Catalog\", \"url\": \"https://test.opds.io/2.0/home.json\"},\n\
         {\"title\": \"example.org\", \"url\": \"https://example.org/opds\"},\n\
         {\"title\": \"Quote \\\" back \\\\ tab\\u0009 \u{e9}\", \"url\": \"https://q.test/\"}\n]\n"
    );
    assert_eq!(parse(&text), Some(catalogs));
    assert_eq!(parse(&write(&[])), Some(Vec::new()));
}

#[test]
fn bad_entries_are_skipped_and_bad_files_are_none() {
    let text = r#"[{"title": "FTP", "url": "ftp://x/a"}, 7, {"url": "http://ok.test/feed"}, {"title": "B", "url": "https://b.test/", "x": [1]}]"#;
    let catalogs = parse(text).unwrap();
    assert_eq!(catalogs.len(), 2);
    assert_eq!(catalogs[0].title, "ok.test");
    assert_eq!(
        (catalogs[1].title.as_str(), catalogs[1].url.as_str()),
        ("B", "https://b.test/")
    );
    assert_eq!(parse(""), None);
    assert_eq!(parse("{}"), None);
    assert_eq!(parse(r#"[{"url": "https://a.test""#), None);
}

fn load(text: &str) -> List {
    let mut window = [0; 7];
    List::load(
        &mut Reader::new(text.as_bytes(), &mut window),
        Some(&desktop()),
    )
}

#[test]
fn a_damaged_file_is_never_saved_over() {
    let missing = load("");
    assert_eq!(missing.catalogs, built_in());
    assert!(!missing.damaged);
    assert!(missing.file(Some(&desktop())).is_some(), "nothing to keep");
    assert_eq!(
        load(" \n").file(Some(&desktop())).as_deref(),
        Some(write(&built_in()).as_str())
    );
    for damaged in ["[{\"url\": \"https://a.test/\"", "{}", "x", "[1, 2"] {
        let list = load(damaged);
        assert_eq!(list.catalogs, built_in(), "{damaged}");
        assert!(list.damaged, "{damaged}");
        assert_eq!(list.file(Some(&desktop())), None, "{damaged}");
    }
    let saved = load(&write(&[named("A", "https://a.test/")]));
    assert!(!saved.damaged);
    assert_eq!(saved.catalogs.len(), 1);
}

#[test]
fn urls_past_the_cap_are_refused_not_cut() {
    let long = alloc::format!("https://a.test/{}", "p".repeat(URL_MAX));
    let file =
        alloc::format!(r#"[{{"title": "Long", "url": "{long}"}}, {{"url": "https://b.test/"}}]"#);
    let catalogs = parse(&file).unwrap();
    assert_eq!(catalogs.len(), 1);
    assert_eq!(catalogs[0].url, "https://b.test/");
    assert_eq!(from_input(&long), Err(Error::BadUrl));
    let fits = alloc::format!("https://a.test/{}", "p".repeat(URL_MAX - 15));
    assert_eq!(from_input(&fits).unwrap().url.len(), URL_MAX);
}

#[test]
fn removing() {
    let mut catalogs = built_in();
    assert_eq!(add(&mut catalogs, from_input("a.test").unwrap()), Some(1));
    assert!(!remove(&mut catalogs, 2));
    assert!(remove(&mut catalogs, 0));
    assert_eq!(catalogs.len(), 1);
    assert_eq!(catalogs[0].url, "https://a.test");
}

#[test]
fn typed_urls() {
    assert_eq!(
        from_input(" https://a.test/x y ").unwrap().url,
        "https://a.test/x%20y"
    );
    assert_eq!(from_input("a.test").unwrap().url, "https://a.test");
    assert_eq!(from_input("ftp://a.test"), Err(Error::BadUrl));
    assert_eq!(from_input(""), Err(Error::BadUrl));
    assert_eq!(from_input("https://"), Err(Error::BadUrl));
}

#[test]
fn the_list_has_a_cap_and_no_duplicates() {
    let mut catalogs = Vec::new();
    for index in 0..CATALOGS_MAX {
        assert_eq!(
            add(
                &mut catalogs,
                from_input(&alloc::format!("c{index}.test")).unwrap()
            ),
            Some(index)
        );
    }
    assert_eq!(
        add(&mut catalogs, from_input("one-more.test").unwrap()),
        None
    );
    let renamed = named("Renamed", "https://c0.test");
    assert_eq!(add(&mut catalogs, renamed), Some(0));
    assert_eq!(catalogs[0].title, "Renamed");
    assert_eq!(catalogs.len(), CATALOGS_MAX);
}

#[test]
fn edited_fields() {
    let catalog = from_fields("  Shelf  ", "a.test/feed").unwrap();
    assert_eq!(catalog.title, "Shelf");
    assert_eq!(catalog.url, "https://a.test/feed");
    assert_eq!(from_fields(" ", "a.test").unwrap().title, "a.test");
    assert_eq!(from_fields("Shelf", "ftp://a.test"), Err(Error::BadUrl));
    let long = "t".repeat(TITLE_MAX * 2);
    let title = from_fields(&long, "a.test").unwrap().title;
    assert!(
        title.len() <= TITLE_MAX && title.ends_with('\u{2026}'),
        "{title}"
    );
}

#[test]
fn putting_edits_in_place_and_adds_at_the_end() {
    let mut catalogs = alloc::vec![named("A", "https://a.test"), named("B", "https://b.test")];
    assert_eq!(
        put(&mut catalogs, Some(0), named("A2", "https://a2.test")),
        Some(0)
    );
    assert_eq!(
        catalogs,
        [named("A2", "https://a2.test"), named("B", "https://b.test")]
    );
    assert_eq!(
        put(&mut catalogs, None, named("C", "https://c.test")),
        Some(2)
    );
    assert_eq!(catalogs.len(), 3);
    assert_eq!(catalogs[2].title, "C");
    assert_eq!(
        put(&mut catalogs, Some(3), named("D", "https://d.test")),
        None
    );
    assert_eq!(catalogs.len(), 3);
}

#[test]
fn putting_never_lists_an_address_twice() {
    let mut catalogs = alloc::vec![
        named("A", "https://a.test"),
        named("B", "https://b.test"),
        named("C", "https://c.test"),
    ];
    // C takes A's address: A goes, and C keeps its place after B.
    assert_eq!(
        put(&mut catalogs, Some(2), named("C2", "https://a.test")),
        Some(1)
    );
    assert_eq!(
        catalogs,
        [named("B", "https://b.test"), named("C2", "https://a.test")]
    );
    // B takes C2's: C2 goes, and B is where it was.
    assert_eq!(
        put(&mut catalogs, Some(0), named("B2", "https://a.test")),
        Some(0)
    );
    assert_eq!(catalogs, [named("B2", "https://a.test")]);
}

/// A sign-in pair is saved with its catalog, and only when set: a list
/// saved before it existed (two members an entry) still loads.
#[test]
fn sign_in_is_saved_only_when_set() {
    let mut signed = named("Club", "https://club.test/");
    signed.username = String::from("ann");
    signed.password = String::from("p\"w");
    let catalogs = [named("A", "https://a.test/"), signed];
    let text = write(&catalogs);
    let hidden = hidden::hide("p\"w", &desktop());
    assert_eq!(
        text,
        alloc::format!(
            "[\n{{\"title\": \"A\", \"url\": \"https://a.test/\"}},\n\
             {{\"title\": \"Club\", \"url\": \"https://club.test/\", \"username\": \"ann\", \"password_obf\": \"{hidden}\"}}\n]\n"
        )
    );
    assert_eq!(parse(&text).as_deref(), Some(&catalogs[..]));
    let old = r#"[{"title": "Old", "url": "https://old.test/"}]"#;
    assert_eq!(
        parse(old),
        Some(alloc::vec![named("Old", "https://old.test/")])
    );
    let long = alloc::format!(
        r#"[{{"url": "https://l.test/", "password": "{}"}}]"#,
        "p".repeat(ACCOUNT_MAX * 2)
    );
    assert_eq!(parse(&long).unwrap()[0].password.len(), ACCOUNT_MAX);
}

/// Adding the address of a saved catalog puts the new one in its place,
/// its sign-in with it.
#[test]
fn adding_a_known_address_replaces_it() {
    let mut catalogs = alloc::vec![named("A", "https://a.test"), named("B", "https://b.test")];
    let mut again = named("B2", "https://b.test");
    again.username = String::from("bo");
    assert_eq!(add(&mut catalogs, again.clone()), Some(1));
    assert_eq!(catalogs, [named("A", "https://a.test"), again]);
}

/// A password is never saved as typed: hidden with the reader's key, read
/// back with it, and left out when there is no key.
#[test]
fn passwords_are_saved_hidden() {
    let mut signed = named("Club", "https://club.test/");
    signed.username = String::from("ann");
    signed.password = String::from("secret");
    let text = write(core::slice::from_ref(&signed));
    assert!(!text.contains("secret") && text.contains("\"password_obf\": "));
    let list = load(&text);
    assert_eq!(
        (list.catalogs.as_slice(), list.plain),
        (core::slice::from_ref(&signed), false)
    );
    // The format on the card, as the screen tests' fixtures keep it.
    assert_eq!(hidden::hide("secret", &desktop()), "4f41666037300505eded");
    let keyless = super::write(core::slice::from_ref(&signed), None);
    assert!(!keyless.contains("password"), "{keyless}");
    assert_eq!(load(&keyless).catalogs[0].username, "ann");
}

/// A password saved as typed, before it was hidden, still signs in, and the
/// list asks to be saved again; saved, it is hidden.
#[test]
fn a_typed_password_is_read_once_and_hidden() {
    let old = r#"[{"title": "Club", "url": "https://club.test/", "username": "ann", "password": "secret"}]"#;
    let list = load(old);
    assert!(list.plain);
    assert_eq!(list.catalogs[0].password, "secret");
    let saved = list.file(Some(&desktop())).unwrap();
    assert!(
        !saved.contains("secret") && !saved.contains("\"password\""),
        "{saved}"
    );
    let again = load(&saved);
    assert_eq!(
        (again.catalogs[0].password.as_str(), again.plain),
        ("secret", false)
    );
}

/// A card moved to another reader, or a damaged value: no password, the
/// rest of the catalog kept.
#[test]
fn another_reader_reads_no_password() {
    let mut signed = named("Club", "https://club.test/");
    signed.username = String::from("ann");
    signed.password = String::from("secret");
    let text = write(core::slice::from_ref(&signed));
    let other = DeviceKey::from_hex(&[b'7'; 64]).unwrap();
    let mut window = [0; 9];
    let (read, plain) = read(&mut Reader::new(text.as_bytes(), &mut window), Some(&other)).unwrap();
    assert_eq!(
        (read[0].username.as_str(), read[0].password.as_str(), plain),
        ("ann", "", false)
    );
    let mut window = [0; 9];
    let (keyless, _) = super::read(&mut Reader::new(text.as_bytes(), &mut window), None).unwrap();
    assert_eq!(keyless[0].password, "");
    let damaged = r#"[{"url": "https://club.test/", "password_obf": "not hex!"}]"#;
    assert_eq!(parse(damaged).unwrap()[0].password, "");
}
