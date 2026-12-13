//! The OPDS browser's data layer, in plain Rust: no xpui, no dessen, so all
//! of it is tested on the host (`cargo test` in this folder).
//!
//! - [`json`]: a pull parser over a [`json::Source`] (a slice, or a file read
//!   a window at a time), that never recurses and never panics.
//! - [`url`]: resolving hrefs, percent-encoding.
//! - [`feed`]: an OPDS 2.0 feed page as an index of rows, memory-bounded.
//! - [`publication`]: one publication's details, read again from its offset.
//! - [`metadata`]: metadata.dev's request URL and its answer.
//! - [`catalogs`]: the saved catalog list.
//! - [`download`]: where a downloaded book goes, and whether it is one.
//! - [`http`]: signing in to a catalog, and what a refusal means.
//! - [`pages`]: the navigation stack and the cache file of each page.
//! - [`text`]: shaping text for the screen (HTML out, white space, caps).
//! - [`words`]: what the screens say (an error, a state, a book's facts).
//! - [`utf8`]: text and bytes without core's UTF-8 machinery.
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod catalogs;
pub mod download;
pub mod feed;
pub mod http;
pub mod json;
pub mod metadata;
pub mod pages;
pub mod publication;
pub mod text;
pub mod url;
pub mod utf8;
mod vocabulary;
pub mod words;

pub use feed::{Feed, Row, RowKind};
pub use publication::{Acquisition, Publication};
pub use vocabulary::Access;

/// Why something could not be shown or fetched.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    /// The document is not OPDS 2.0: a web page (a 404 page), an OPDS 1
    /// (Atom) feed, or other JSON.
    NotOpds,
    /// The JSON broke off or broke the grammar (a cut download).
    Malformed,
    /// The server asks to sign in first (a 401, or an OPDS authentication
    /// document), and no user name was sent.
    NeedsSignIn,
    /// The server refused the user name and password sent (a 401).
    WrongSignIn,
    /// The server refuses access whoever asks (a 403).
    Refused,
    /// The server answered a signed request with a 400: it wants a sign-in
    /// the app does not make (Digest, a token), not Basic.
    SignInUnsupported,
    /// metadata.dev knows no such book.
    NotFound,
    /// The request failed: no connection, a DNS or TLS error, or an answer
    /// that was not a success (the firmware does not say which status).
    Network,
    /// The answer is larger than the device takes.
    TooLarge,
    /// The card could not be read or written.
    Storage,
    /// Not a URL the app can fetch: not http(s), or too long.
    BadUrl,
    /// The device has no network, or no Wi-Fi network saved.
    Unavailable,
    /// The download is not an EPUB (a server sent a web page instead).
    NotABook,
    /// The answer is not what the service sends (metadata.dev answered
    /// with something that is not a JSON object).
    BadAnswer,
    /// The reader stopped the fetch on the board's own download screen:
    /// nothing to say (see [`Error::is_said`]).
    Cancelled,
}

/// dessen's error codes (`DSN_ERR_*` in dessen's `dessen_abi.h`), as the
/// device calls return them; `src/net.rs` checks they still match.
pub mod code {
    pub const INVALID: i32 = -1;
    pub const IO: i32 = -2;
    pub const TOO_BIG: i32 = -3;
    pub const UNAVAILABLE: i32 = -4;
    pub const DENIED: i32 = -5;
    pub const CANCELLED: i32 = -8;
}

impl Error {
    /// What a failed fetch's code means: too big, no network, a URL the
    /// device refused; anything else (an I/O or transport failure, an
    /// answer that was not a success, a refusal) is a network failure.
    pub fn from_fetch(failure: i32) -> Error {
        match failure {
            code::TOO_BIG => Error::TooLarge,
            code::UNAVAILABLE => Error::Unavailable,
            code::INVALID => Error::BadUrl,
            code::CANCELLED => Error::Cancelled,
            _ => Error::Network,
        }
    }

    /// Whether a screen says anything of it: not when the reader stopped
    /// the fetch, who pressed Back and wants no error page. What was on
    /// screen stays as it was.
    pub fn is_said(self) -> bool {
        self != Error::Cancelled
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_failed_fetch_means() {
        assert_eq!(Error::from_fetch(code::TOO_BIG), Error::TooLarge);
        assert_eq!(Error::from_fetch(code::UNAVAILABLE), Error::Unavailable);
        assert_eq!(Error::from_fetch(code::INVALID), Error::BadUrl);
        assert_eq!(Error::from_fetch(code::IO), Error::Network);
        assert_eq!(Error::from_fetch(code::DENIED), Error::Network);
        assert_eq!(Error::from_fetch(-99), Error::Network);
    }

    /// A fetch the reader stopped is no failure: no screen says anything of
    /// it, where every failure is said.
    #[test]
    fn a_cancelled_fetch_says_nothing() {
        let cancelled = Error::from_fetch(code::CANCELLED);
        assert_eq!(cancelled, Error::Cancelled);
        assert!(!cancelled.is_said());
        for code in [
            code::INVALID,
            code::IO,
            code::TOO_BIG,
            code::UNAVAILABLE,
            code::DENIED,
        ] {
            assert!(Error::from_fetch(code).is_said(), "{code}");
        }
    }
}
