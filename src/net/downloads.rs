//! Downloading a book: where it goes on the card, and the download, which
//! runs while the app runs on (`dsn_download_start`): the screen shows how
//! far it is and stops it when it goes.

use alloc::string::String;

use opds::download::{self, Existing, Target};
use opds::{Error, url};
use xpui_dessen::system;

use super::SignIn;
use super::request::{failed, text};

/// What asking for a download did.
pub enum Started {
    /// It is coming.
    Coming(Download),
    /// Already on the card there; nothing is fetched.
    Already(String),
}

/// A book downloading in the background, to `path`.
pub struct Download {
    path: String,
    /// Whether it went signed: a refusal then means a wrong sign-in.
    signed: bool,
}

/// How a [`Download`] stands, as the board says.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    /// Still coming: the bytes so far, of `total` (0 when the server gave
    /// no size).
    Coming { received: u32, total: u32 },
    /// It ended, with this code: [`Download::finish`] says what it made.
    Ended(i32),
}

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

/// Starts downloading a book to where the firmware's own catalog puts
/// books, never over a file that is there, and returns at once. Wi-Fi is
/// joined first, by [`connect`](super::connect).
pub fn start(
    address: &str,
    author: &str,
    title: &str,
    sign_in: Option<&SignIn>,
) -> Result<Started, Error> {
    let path = match download::target(author, title, &mut existing)? {
        Target::Already(path) => return Ok(Started::Already(path)),
        Target::Fetch(path) => path,
    };
    if !url::is_web(address) || address.len() > 1024 {
        return Err(Error::BadUrl);
    }
    super::connect()?;
    let (request, signed) = text(address, sign_in, "");
    match system::dsn_download_start(request.as_bytes(), &[], path.as_bytes()) {
        0 => Ok(Started::Coming(Download { path, signed })),
        failure => Err(Error::from_fetch(failure)),
    }
}

impl Download {
    /// How it stands: news at each `DSN_EV_DOWNLOAD`, and the same
    /// answer when asked again; an end is kept.
    pub fn progress(&self) -> Progress {
        let mut progress = [0; 8];
        let answer = system::dsn_download_status(&mut progress);
        let received = u32::from_le_bytes([progress[0], progress[1], progress[2], progress[3]]);
        let total = u32::from_le_bytes([progress[4], progress[5], progress[6], progress[7]]);
        match answer {
            system::DSN_PENDING => Progress::Coming { received, total },
            end => Progress::Ended(end),
        }
    }

    /// What it made, once it ended with `end`: the book's path, or why not
    /// ([`Error::Cancelled`] when it was stopped; nothing was kept).
    pub fn finish(self, end: i32) -> Result<String, Error> {
        match end {
            0.. => finish(self.path),
            failure => Err(failed(failure, self.signed)),
        }
    }

    /// Stops it: no file is kept.
    pub fn stop(self) {
        system::dsn_download_cancel();
    }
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
