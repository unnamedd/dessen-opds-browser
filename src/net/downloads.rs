//! Downloading a book: where it goes on the card, and the download, which
//! blocks the app while it runs, under the app's own popup: Back and Home
//! stop it.

use alloc::string::String;

use opds::download::{self, Existing, Target};
use opds::{Error, url};
use xpui_dessen::system;

use super::SignIn;
use super::request::request;

/// Where a publication by `author` titled `title` is on the card already,
/// if a download put it there: nothing is fetched.
pub fn downloaded(author: &str, title: &str) -> Option<String> {
    match download::target(author, title, &mut existing).ok()? {
        Target::Already(path) => Some(path),
        Target::Fetch(_) => None,
    }
}

/// What is at `path` on the card, by its first bytes.
fn existing(path: &str) -> Existing {
    let mut head = [0; 4];
    let read = system::dsn_fs_read_at(path.as_bytes(), 0, &mut head);
    let read = usize::try_from(read)
        .ok()
        .map(|count| &head[..count.min(head.len())]);
    Existing::of(read)
}

/// Ends the app and opens the book at `path` in the reader.
pub fn open_book(path: &str) {
    system::dsn_open_book(path.as_bytes());
}

/// Downloads the book at `address`, by `author` titled `title`, to where
/// the firmware's own catalog puts books, never over a file that is there:
/// its path once it is on the card (at once when a download put it there
/// before). Wi-Fi is joined first, then `message` shows in a popup, with
/// no Cancel: the download blocks until it ends, and Back or Home stops it
/// ([`Error::Cancelled`], nothing kept).
pub fn download(
    address: &str,
    (author, title): (&str, &str),
    sign_in: Option<&SignIn>,
    message: &str,
) -> Result<String, Error> {
    let path = match download::target(author, title, &mut existing)? {
        Target::Already(path) => return Ok(path),
        Target::Fetch(path) => path,
    };
    if !url::is_web(address) || address.len() > 1024 {
        return Err(Error::BadUrl);
    }
    let _downloading = super::connected(message)?;
    request(address, path.as_bytes(), sign_in, "")?;
    finish(path)
}

/// The book a download saved at `path`, once it is known to be one: what
/// is not an EPUB (a web page) is deleted, since the app has just made it.
fn finish(path: String) -> Result<String, Error> {
    let mut head = [0; 4];
    let read = system::dsn_fs_read_at(path.as_bytes(), 0, &mut head);
    if read != 4 || !download::is_epub(&head) {
        system::dsn_fs_delete(path.as_bytes());
        return Err(Error::NotABook);
    }
    Ok(path)
}
