//! What the screens say, checked.

use super::*;

#[test]
fn every_error_has_a_title_and_a_sentence() {
    let errors = [
        Error::NotOpds,
        Error::Malformed,
        Error::NeedsSignIn,
        Error::WrongSignIn,
        Error::Refused,
        Error::SignInUnsupported,
        Error::NotFound,
        Error::Network,
        Error::TooLarge,
        Error::Storage,
        Error::BadUrl,
        Error::Unavailable,
        Error::NotABook,
        Error::BadAnswer,
        Error::Cancelled,
    ];
    for error in errors {
        let said = problem(error);
        assert!(
            !said.title.is_empty() && said.title.len() <= 36,
            "{error:?}"
        );
        assert!(said.reason.ends_with('.'), "{error:?}: a sentence");
    }
    assert!(problem(Error::Network).retry);
    assert!(problem(Error::Unavailable).retry);
    assert!(
        !problem(Error::NotOpds).retry,
        "trying again changes nothing"
    );
    assert!(!problem(Error::NeedsSignIn).retry);
    assert_eq!(problem(Error::NotOpds).title, "Not an OPDS Catalog");
}

#[test]
fn a_row_is_marked_by_what_can_be_done_with_it() {
    assert_eq!(mark(Access::Download), Some("Free"));
    assert_eq!(mark(Access::Downloaded), Some("Downloaded"));
    assert_eq!(mark(Access::NotHere), Some("Not Here"));
    assert_eq!(mark(Access::None), None);
    assert_ne!(access_line(Access::None), access_line(Access::NotHere));
    assert_eq!(access_line(Access::Buy), None);
}

#[test]
fn facts_leave_out_what_is_not_given() {
    let publication = Publication {
        publisher: String::from("Gallimard"),
        published: String::from("1864-01-01"),
        language: String::from("fr, en, xx"),
        series: String::from("Voyages"),
        series_position: String::from("2"),
        pages: Some(320),
        ..Publication::default()
    };
    let facts = facts(&publication, Offer::default());
    let shown: Vec<(&str, &str)> = facts
        .iter()
        .map(|fact| (fact.label, fact.value.as_str()))
        .collect();
    assert_eq!(
        shown,
        [
            ("Series", "Voyages, 2"),
            ("Publisher", "Gallimard"),
            ("Year", "1864"),
            ("Language", "French, English, xx"),
            ("Pages", "320"),
        ]
    );
    assert_eq!(super::facts(&Publication::default(), Offer::default()), []);
    let offer = Offer {
        price: String::from("6.99 EUR"),
        counts: [Some(0), Some(2), Some(4), None],
        ..Offer::default()
    };
    let lent: Vec<_> = super::facts(&Publication::default(), offer)
        .into_iter()
        .map(|fact| (fact.label, fact.value))
        .collect();
    assert_eq!(
        lent,
        [
            ("Price", String::from("6.99 EUR")),
            ("Copies", String::from("0 of 2")),
            ("Holds", String::from("4"))
        ]
    );
    let unnumbered = Publication {
        series: String::from("Voyages"),
        ..Publication::default()
    };
    assert_eq!(
        super::facts(&unnumbered, Offer::default())[0].value,
        "Voyages"
    );
    let position_alone = Publication {
        series_position: String::from("2"),
        ..Publication::default()
    };
    assert_eq!(super::facts(&position_alone, Offer::default()), []);
}

#[test]
fn a_book_s_facts_come_from_metadata_dev() {
    let answer =
        include_bytes!("../../../../tests/fixtures/net/api.metadata.dev/books/9780441013593");
    let mut window = [0; 64];
    let book =
        crate::metadata::read(&mut crate::json::Reader::new(&answer[..], &mut window)).unwrap();
    let shown: Vec<(&str, String)> = book_facts(&book)
        .into_iter()
        .map(|fact| (fact.label, fact.value))
        .collect();
    let expected = [
        ("Series", "Dune, 4"),
        ("Year", "2005"),
        ("Language", "English"),
        ("ISBN", "9780441013593"),
        ("Pages", "436"),
        ("Genres", "Science Fiction, Classics, Dystopian"),
    ];
    let expected: Vec<(&str, String)> = expected
        .iter()
        .map(|&(label, value)| (label, String::from(value)))
        .collect();
    assert_eq!(shown, expected, "no publisher: the answer has null");
    assert_eq!(book_facts(&Book::default()), []);
}

#[test]
fn languages_by_name_and_numbers_by_digit() {
    assert_eq!(language("fr"), "French");
    assert_eq!(language("FR-ca"), "French");
    assert_eq!(language("en_GB"), "English");
    assert_eq!(language("tlh"), "tlh");
    assert_eq!(languages(" fr ,,en-GB , "), "French, English");
    assert_eq!(number(0), "0");
    assert_eq!(number(1864), "1864");
    assert_eq!(number(u32::MAX), "4294967295");
    assert_eq!(
        names(&[String::from("Ann"), String::from("Ben")]),
        "Ann, Ben"
    );
    assert_eq!(names(&[]), "");
}

#[test]
fn opening_says_what_opens_in_one_short_line() {
    assert_eq!(opening("Standard Ebooks"), "Opening Standard Ebooks");
    assert_eq!(opening(""), "Opening");
    let long = opening("The Complete Works of Project Gutenberg, Volume Two");
    assert!(long.len() <= POPUP_MAX, "{long}");
    assert!(long.starts_with("Opening The Complete"), "{long}");
    assert!(long.ends_with('\u{2026}'), "{long}");
    // Cut on a character, never inside one.
    let accented = opening("Éditions Électroniques du Québec à Montréal");
    assert!(
        accented.len() <= POPUP_MAX && accented.ends_with('\u{2026}'),
        "{accented}"
    );
}

#[test]
fn downloading_says_which_book_in_one_short_line() {
    assert_eq!(downloading("Moby-Dick"), "Downloading Moby-Dick");
    assert_eq!(downloading(""), "Downloading");
    let long = downloading("Twenty Thousand Leagues Under the Seas");
    assert!(long.len() <= POPUP_MAX, "{long}");
    assert!(long.starts_with("Downloading Twenty"), "{long}");
    assert!(long.ends_with('\u{2026}'), "{long}");
}
