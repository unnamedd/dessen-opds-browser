//! What the screens say: an error's title and reason, a publication's
//! state mark, its facts as label and value. Plain text, decided here and
//! tested on the host; the screens only show it.

use alloc::string::String;
use alloc::vec::Vec;

use crate::metadata::{Book, Field};
use crate::{Access, Error, Publication};

/// What a screen shows when something could not be shown.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Problem {
    /// Title Case: "Could Not Load".
    pub title: &'static str,
    /// One sentence: why, and what helps.
    pub reason: &'static str,
    /// Whether trying again can help (a Retry button).
    pub retry: bool,
}

/// What to say about `error`.
pub fn problem(error: Error) -> Problem {
    let (title, reason, retry) = match error {
        Error::NotOpds => (
            "Not an OPDS Catalog",
            "This address answers with something other than an OPDS 2 catalog.",
            false,
        ),
        Error::Malformed => (
            "Could Not Read",
            "The catalog sent a page that breaks off or is not valid.",
            true,
        ),
        Error::NeedsSignIn => (
            "Needs Sign-In",
            "This catalog asks to sign in, which this app cannot do yet.",
            false,
        ),
        Error::NotFound => (
            "Not Found",
            "metadata.dev knows nothing more about this book.",
            false,
        ),
        Error::Network => (
            "Could Not Load",
            "The server did not answer. Check the Wi-Fi and try again.",
            true,
        ),
        Error::TooLarge => (
            "Too Large",
            "The answer is larger than the reader can take.",
            false,
        ),
        Error::Storage => (
            "Card Error",
            "The SD card could not be read or written.",
            true,
        ),
        Error::BadUrl => (
            "Not a Web Address",
            "Only http and https addresses can be opened.",
            false,
        ),
        Error::Unavailable => (
            "No Wi-Fi",
            "Join a Wi-Fi network in the reader's settings, then try again.",
            true,
        ),
        Error::NotABook => (
            "Not a Book",
            "The download was not an EPUB, so it was not kept.",
            true,
        ),
        Error::BadAnswer => (
            "Could Not Read",
            "metadata.dev answered with something this app cannot read.",
            true,
        ),
    };
    Problem {
        title,
        reason,
        retry,
    }
}

/// The mark on what this app cannot open or get: a publication that is
/// sold or lent, a link to something that is not an OPDS 2 feed.
pub const NOT_HERE: &str = "Not Here";

/// The word on a publication's row for what can be done with it: None
/// when there is nothing to get.
pub fn mark(access: Access) -> Option<&'static str> {
    match access {
        Access::Download => Some("Free"),
        Access::NotHere => Some(NOT_HERE),
        Access::None => None,
    }
}

/// The line under a publication's actions, for what can be done with it.
pub fn access_line(access: Access) -> &'static str {
    match access {
        Access::Download => "Download it to the card to read it.",
        Access::NotHere => "It is sold or lent, which this app cannot do yet.",
        Access::None => "This catalog offers no download for it.",
    }
}

/// One fact about a book: "Publisher", "Gallimard".
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Fact {
    pub label: &'static str,
    pub value: String,
}

/// Names joined as a line: "Ann Author, Ben Author".
pub fn names(names: &[String]) -> String {
    let mut line = String::new();
    for name in names {
        if !line.is_empty() {
            line.push_str(", ");
        }
        line.push_str(name);
    }
    line
}

/// What a publication's details say, in the order shown; a fact it does
/// not give is left out.
pub fn facts(publication: &Publication) -> Vec<Fact> {
    let mut facts = Vec::new();
    let series = series(&publication.series, &publication.series_position);
    push(&mut facts, "Series", series);
    push(
        &mut facts,
        "Publisher",
        String::from(publication.publisher.as_str()),
    );
    push(&mut facts, "Year", String::from(publication.year()));
    push(&mut facts, "Language", languages(&publication.language));
    push(
        &mut facts,
        "Pages",
        publication.pages.map_or_else(String::new, number),
    );
    facts
}

/// What metadata.dev says about a book, in the order shown.
pub fn book_facts(book: &Book) -> Vec<Fact> {
    let mut facts = Vec::new();
    let series = series(book.get(Field::Series), book.get(Field::SeriesPosition));
    push(&mut facts, "Series", series);
    push(
        &mut facts,
        "Publisher",
        String::from(book.get(Field::Publisher)),
    );
    let year = book.year.map_or_else(String::new, number);
    push(&mut facts, "Year", year);
    push(&mut facts, "Language", languages(book.get(Field::Language)));
    push(&mut facts, "ISBN", String::from(book.get(Field::Isbn)));
    push(
        &mut facts,
        "Pages",
        book.pages.map_or_else(String::new, number),
    );
    push(&mut facts, "Genres", names(&book.genres));
    facts
}

fn push(facts: &mut Vec<Fact>, label: &'static str, value: String) {
    if !value.is_empty() {
        facts.push(Fact { label, value });
    }
}

/// "Dune, 1"; the name alone without a position; "" without a name.
fn series(name: &str, position: &str) -> String {
    let mut line = String::from(name);
    if !name.is_empty() && !position.is_empty() {
        line.push_str(", ");
        line.push_str(position);
    }
    line
}

/// Predicates rather than `char` patterns: a pattern links core's searcher
/// (memchr and UTF-8 encoding), about 500 bytes more.
fn is_comma(character: char) -> bool {
    character == ','
}

fn is_subtag_separator(character: char) -> bool {
    matches!(character, '-' | '_')
}

/// Language codes ("fr, en") as names ("French, English"); a code this
/// table does not know stays as written.
fn languages(codes: &str) -> String {
    let mut line = String::new();
    for code in codes
        .split(is_comma)
        .map(str::trim_ascii)
        .filter(|code| !code.is_empty())
    {
        if !line.is_empty() {
            line.push_str(", ");
        }
        line.push_str(language(code));
    }
    line
}

/// The English name of a language code ("fr", "fre", "fr-CA").
pub fn language(code: &str) -> &str {
    const NAMES: [(&str, &str); 12] = [
        ("en", "English"),
        ("fr", "French"),
        ("de", "German"),
        ("es", "Spanish"),
        ("it", "Italian"),
        ("pt", "Portuguese"),
        ("nl", "Dutch"),
        ("ru", "Russian"),
        ("ja", "Japanese"),
        ("zh", "Chinese"),
        ("la", "Latin"),
        ("el", "Greek"),
    ];
    let primary = code.split(is_subtag_separator).next().unwrap_or(code);
    NAMES
        .iter()
        .find(|(known, _)| primary.eq_ignore_ascii_case(known))
        .map_or(code, |&(_, name)| name)
}

/// A number in decimal, without the formatting machinery.
pub fn number(value: u32) -> String {
    let mut digits = [0u8; 10];
    let mut at = digits.len();
    let mut rest = value;
    loop {
        at -= 1;
        digits[at] = b'0' + u8::try_from(rest % 10).unwrap_or(0);
        rest /= 10;
        if rest == 0 {
            break;
        }
    }
    digits[at..]
        .iter()
        .map(|&digit| char::from(digit))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_error_has_a_title_and_a_sentence() {
        let errors = [
            Error::NotOpds,
            Error::Malformed,
            Error::NeedsSignIn,
            Error::NotFound,
            Error::Network,
            Error::TooLarge,
            Error::Storage,
            Error::BadUrl,
            Error::Unavailable,
            Error::NotABook,
            Error::BadAnswer,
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
        assert_eq!(mark(Access::NotHere), Some("Not Here"));
        assert_eq!(mark(Access::None), None);
        assert_ne!(access_line(Access::Download), access_line(Access::NotHere));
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
        let facts = facts(&publication);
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
        assert_eq!(super::facts(&Publication::default()), []);
        let unnumbered = Publication {
            series: String::from("Voyages"),
            ..Publication::default()
        };
        assert_eq!(super::facts(&unnumbered)[0].value, "Voyages");
        let position_alone = Publication {
            series_position: String::from("2"),
            ..Publication::default()
        };
        assert_eq!(super::facts(&position_alone), []);
    }

    #[test]
    fn a_book_s_facts_come_from_metadata_dev() {
        let answer =
            include_bytes!("../../../tests/fixtures/net/api.metadata.dev/books/9780441013593");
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
}
