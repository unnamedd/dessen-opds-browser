//! What the screens say: an error's title and reason, a publication's
//! state mark, its facts as label and value. Plain text, decided here and
//! tested on the host; the screens only show it.

use alloc::string::String;
use alloc::vec::Vec;

use crate::metadata::{Book, Field};
use crate::publication::Offer;
use crate::{Access, Error, Publication, text, utf8};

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
            "This server needs a username and password.",
            false,
        ),
        Error::WrongSignIn => ("Could Not Sign In", "Wrong username or password.", false),
        Error::Refused => ("Access Refused", "This server refused access.", false),
        Error::SignInUnsupported => (
            "Sign-In Not Supported",
            "This server asks for a sign-in method the app can't use.",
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
        // Said only of a page that must be read again to show anything.
        Error::Cancelled => ("Stopped", "Loading was stopped before it ended.", true),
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
        Access::Downloaded => Some("Downloaded"),
        Access::Borrow => Some("Borrow"),
        Access::Buy => Some("Buy"),
        Access::NotHere => Some(NOT_HERE),
        Access::None => None,
    }
}

/// The line under a publication's actions when it cannot be had here:
/// None when its button acts on it.
pub fn access_line(access: Access) -> Option<&'static str> {
    match access {
        Access::NotHere => Some("It comes in a form this reader cannot open."),
        Access::None => Some("This catalog offers no download for it."),
        _ => None,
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

/// What a publication's details say, in the order shown, after what its
/// link's `offer` says (a price; a loan's copies, "2 of 5", and holds);
/// a fact it does not give is left out.
pub fn facts(publication: &Publication, offer: Offer) -> Vec<Fact> {
    let mut facts = Vec::new();
    let count = |at: usize| offer.counts[at].map_or_else(String::new, number);
    let mut copies = count(0);
    if let Some(total) = offer.counts[1].filter(|_| !copies.is_empty()) {
        copies.push_str(" of ");
        copies.push_str(&number(total));
    }
    let (holds, place) = (count(2), count(3));
    push(&mut facts, "Price", offer.price);
    push(&mut facts, "Copies", copies);
    push(&mut facts, "Holds", holds);
    push(&mut facts, "Your Place", place);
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

/// Language codes ("fr, en") as names ("French, English"); a code this
/// table does not know stays as written.
fn languages(codes: &str) -> String {
    let mut line = String::new();
    for code in utf8::split(codes, b',')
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
    let primary = code
        .bytes()
        .position(|byte| byte == b'-' || byte == b'_')
        .and_then(|end| code.get(..end))
        .unwrap_or(code);
    NAMES
        .iter()
        .find(|(known, _)| primary.eq_ignore_ascii_case(known))
        .map_or(code, |&(_, name)| name)
}

/// The most a popup's one line says, in bytes: about 36 characters, the
/// screen standards' longest one-line label.
pub const POPUP_MAX: usize = 36;

/// What the popup says while `title` opens: "Opening" and the title, cut
/// with "…" to [`POPUP_MAX`]; "Opening" alone when there is no title.
pub fn opening(title: &str) -> String {
    doing("Opening", title)
}

/// What the popup says while the book `title` downloads, as [`opening`]
/// says it: "Downloading" and the title, cut to [`POPUP_MAX`].
pub fn downloading(title: &str) -> String {
    doing("Downloading", title)
}

/// `verb` and `title` in one short line, cut with "…" to [`POPUP_MAX`];
/// `verb` alone when there is no title.
fn doing(verb: &str, title: &str) -> String {
    let mut message = String::from(verb);
    if !title.is_empty() {
        message.push(' ');
        message.push_str(title);
    }
    text::shorten(&mut message, POPUP_MAX);
    message
}

/// A number in decimal, without the formatting machinery: the digits
/// before the last, then the last.
pub fn number(value: u32) -> String {
    let mut digits = if value >= 10 {
        number(value / 10)
    } else {
        String::new()
    };
    digits.push(char::from(b'0' + u8::try_from(value % 10).unwrap_or(0)));
    digits
}

#[cfg(test)]
mod tests;
