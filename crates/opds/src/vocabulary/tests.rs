//! The vocabulary, checked.

use super::*;

fn first_translation(json: &str, locale: &str) -> String {
    let mut window = [0; 5];
    let mut reader = Reader::new(json.as_bytes(), &mut window);
    let mut out = String::from("> ");
    localized(&mut reader, &mut out, 64, locale);
    assert!(!reader.failed());
    out
}

#[test]
fn language_maps() {
    let map = r#"{"en": "Title", "fr": "Titre", "pt-BR": "Título"}"#;
    assert_eq!(first_translation(map, ""), "> Title");
    assert_eq!(first_translation(map, "fr"), "> Titre");
    assert_eq!(first_translation(map, "pt"), "> T\u{ed}tulo");
    assert_eq!(first_translation(map, "de"), "> Title");
    assert_eq!(first_translation(r#""Plain""#, "fr"), "> Plain");
    assert_eq!(first_translation(r#"{"en": 5, "fr": "Cinq"}"#, ""), "> 5");
    assert_eq!(
        first_translation(r#"{"en": null, "fr": "Cinq"}"#, ""),
        "> Cinq"
    );
}

#[test]
fn relation_names() {
    assert_eq!(relation::of(b"open-access"), relation::OPEN_ACCESS);
    assert_eq!(relation::of(b"http://opds-spec.org/acquisition/self"), 0);
    assert_eq!(relation::of(b"http://opds-spec.org/acquisitions"), 0);
    assert_eq!(
        relation::of(b"http://opds-spec.org/acquisition/open-access"),
        relation::OPEN_ACCESS
    );
    assert_eq!(
        relation::of(b"http://opds-spec.org/acquisition"),
        relation::ACQUISITION
    );
    assert_eq!(
        relation::of(b"http://opds-spec.org/acquisition/sample"),
        relation::SAMPLE
    );
    assert_eq!(relation::of(b"http://opds-spec.org/acquisition/other"), 0);
    assert_eq!(relation::of(b"prev"), relation::PREVIOUS);
    assert_eq!(relation::of(b"alternate"), 0);
}

#[test]
fn link_access() {
    let read = |json: &str| {
        let mut window = [0; 7];
        let mut reader = Reader::new(json.as_bytes(), &mut window);
        let mut link = Link::default();
        let wanted = Wanted {
            href: true,
            title: 0,
        };
        read_link(&mut reader, &mut link, wanted, "");
        assert!(!reader.failed());
        link
    };
    let epub = r#""type": "application/epub+zip", "href": "b.epub""#;
    let open = read(&alloc::format!(
        r#"{{"rel": "http://opds-spec.org/acquisition/open-access", {epub}}}"#
    ));
    assert_eq!(open.access(), Access::Download);
    assert_eq!(open.href, "b.epub");
    let generic = read(&alloc::format!(
        r#"{{"rel": "http://opds-spec.org/acquisition", {epub}}}"#
    ));
    assert_eq!(generic.access(), Access::Download);
    let buy = read(&alloc::format!(
        r#"{{"rel": "http://opds-spec.org/acquisition/buy", {epub}}}"#
    ));
    assert_eq!(buy.access(), Access::Buy, "bought, as the link says");
    let borrow = read(r#"{"rel": "borrow", "href": "l", "type": "text/html"}"#);
    assert_eq!(
        borrow.access(),
        Access::Borrow,
        "in any form: tried, then checked"
    );
    let document =
        read(r#"{"rel": "open-access", "href": "p", "type": "application/opds-publication+json"}"#);
    assert_eq!(document.access(), Access::Download, "opened as a document");
    let sample = read(&alloc::format!(
        r#"{{"rel": ["http://opds-spec.org/acquisition/sample", "preview"], {epub}}}"#
    ));
    assert_eq!(sample.access(), Access::None);
    let indirect = read(
        r#"{"rel": "acquisition", "type": "application/vnd.readium.lcp.license.v1.0+json", "href": "l",
            "properties": {"indirectAcquisition": [{"type": "application/epub+zip"}]}}"#,
    );
    assert!(indirect.indirect);
    assert_eq!(indirect.access(), Access::NotHere);
    let pdf = read(r#"{"rel": "open-access", "type": "application/pdf", "href": "b.pdf"}"#);
    assert_eq!(
        pdf.access(),
        Access::NotHere,
        "the reader cannot open a PDF"
    );
    let image = read(r#"{"href": "c.jpg", "type": "image/jpeg"}"#);
    assert_eq!(image.access(), Access::None);
    assert!(is_epub(b"application/epub+zip; charset=utf-8"));
}

#[test]
fn names_in_every_shape() {
    let collect = |json: &str| {
        let mut window = [0; 3];
        let mut reader = Reader::new(json.as_bytes(), &mut window);
        let mut all = alloc::vec::Vec::new();
        names(&mut reader, "", 64, &mut |name, _| {
            all.push(String::from(name));
        });
        assert!(!reader.failed());
        all
    };
    assert_eq!(collect(r#""Jules Verne""#), ["Jules Verne"]);
    assert_eq!(
        collect(r#"["Jules Verne", "Second Author"]"#),
        ["Jules Verne", "Second Author"]
    );
    assert_eq!(
        collect(r#"{"name": "Jules Verne", "sortAs": "Verne, Jules", "links": [{"href": "x"}]}"#),
        ["Jules Verne"]
    );
    assert_eq!(
        collect(r#"[{"name": "A"}, {"name": {"en": "B"}}, 7, " ", null]"#),
        ["A", "B"]
    );
    assert_eq!(collect("null"), alloc::vec::Vec::<String>::new());
}
