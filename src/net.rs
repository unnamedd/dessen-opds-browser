//! The data layer's one door to the device: Wi-Fi, fetching into the app's
//! folder, reading those files a window at a time, downloading a book,
//! looking a book up on metadata.dev, and the saved catalog list. It only
//! carries out what `opds` decides (which file, which lookup, what an error
//! code means): that is all tested on the host.
//!
//! Every document is fetched to a file with `dsn_http_request_to_sd` (it
//! follows redirects, keeps nothing in app memory, and keeps the answer's
//! head, so a failure says why; a feed asks for OPDS 2 with an `Accept`
//! line, as Calibre needs) and read back through a
//! [`WINDOW`]-byte window; a book is downloaded to where the firmware's
//! catalog keeps books, the same way. Feed pages go to the files [`Pages`] picks,
//! so Back reads a file instead of the network; a list's next pages and its
//! rows go beside its first page's ([`page_file`], [`CardRows`]);
//! `metadata.json` holds the last lookup.
//!
//! [`Fetched`] is the seam for the planned "fetch v2" call (status, final URL
//! after redirects, content type): today only what the request reports is
//! filled, the rest is `None`.

use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering};

use opds::catalogs::Catalog;
use opds::feed::RowStore;
use opds::json::{Reader, Source};
use opds::metadata::{self, Book};
use opds::pages::{Pages, Step};
use opds::{Error, Feed, Publication, code, download, http, url, utf8};
use xpui::{Popup, ShownPopup};
use xpui_dessen::system;

mod downloads;
mod request;
mod saved;

pub use downloads::{Download, Progress, Started, downloaded, open_book, start};
pub use saved::{load_catalogs, save_catalogs};

use request::request;

// opds keeps dessen's error codes; they must stay the same numbers.
const _: () = assert!(
    code::INVALID == system::DSN_ERR_INVALID
        && code::IO == system::DSN_ERR_IO
        && code::TOO_BIG == system::DSN_ERR_TOO_BIG
        && code::UNAVAILABLE == system::DSN_ERR_UNAVAILABLE
        && code::DENIED == system::DSN_ERR_DENIED
        && code::CANCELLED == system::DSN_ERR_CANCELLED
);

/// The bytes read from the card at a time (on the stack while parsing).
pub const WINDOW: usize = 512;

/// A file on the card, read a window at a time. Its path is bytes, as the
/// firmware gives the app's folders.
pub struct File {
    pub path: Vec<u8>,
}

impl Source for &File {
    fn read_at(&mut self, offset: u32, out: &mut [u8]) -> Option<usize> {
        usize::try_from(system::dsn_fs_read_at(&self.path, offset, out)).ok()
    }
}

/// A fetched document: where it is and what is known of the answer.
pub struct Fetched {
    pub file: File,
    /// The URL asked for.
    pub requested: String,
    /// The `Accept` line it was asked with (`http::FEED_ACCEPT`,
    /// `http::PUB_ACCEPT`, or none): asked again the same way.
    pub accept: &'static str,
    /// The HTTP status; `None` today (a non-2xx answer is an error).
    pub status: Option<u16>,
    /// The URL after redirects; `None` today.
    pub final_url: Option<String>,
    /// The answer's `Content-Type`; `None` today.
    pub content_type: Option<String>,
}

impl Fetched {
    /// What relative links in the document resolve against: the final URL
    /// when known, else the one asked for.
    pub fn base(&self) -> &str {
        self.final_url.as_deref().unwrap_or(&self.requested)
    }

    /// A reader at `offset` in the document.
    pub fn reader<'window>(
        &self,
        window: &'window mut [u8],
        offset: u32,
    ) -> Reader<'window, &File> {
        Reader::at(&self.file, window, offset)
    }
}

/// Wi-Fi was joined in this run: [`connect`] then says nothing, as the
/// board answers at once. Atomic only to be a plain `static`.
static JOINED: AtomicBool = AtomicBool::new(false);

/// Joins Wi-Fi (at once when already joined), saying "Connecting to Wi-Fi"
/// over the screen the first time, until it has joined.
pub fn connect() -> Result<(), Error> {
    let joined = JOINED.load(Ordering::Relaxed);
    let popup = (!joined).then(|| Popup::new("Connecting to Wi-Fi").show());
    let answer = system::dsn_wifi_connect();
    drop(popup);
    match answer {
        0.. => {
            JOINED.store(true, Ordering::Relaxed);
            Ok(())
        }
        failure => Err(Error::from_fetch(failure)),
    }
}

/// Joins Wi-Fi, then shows `message` over the screen for the work that
/// follows: "Connecting to Wi-Fi" and the message are never up at once.
/// Keep what it answers until the work is done.
pub fn connected(message: &str) -> Result<ShownPopup<'_>, Error> {
    connect()?;
    Ok(Popup::new(message).show())
}

/// The device's language ("en"), for language maps: letters only.
pub fn locale() -> String {
    let mut code = [0; 16];
    let length = usize::try_from(system::dsn_locale(&mut code)).unwrap_or(0);
    code.iter()
        .take(length)
        .take_while(|byte| byte.is_ascii_alphabetic())
        .map(|&byte| char::from(byte))
        .collect()
}

/// `name` in the app's settings folder (`/.config/<app>`): what it keeps.
pub fn config_file(name: &[u8]) -> Result<File, Error> {
    folder_file(system::DSN_FOLDER_CONFIG, name)
}

/// `name` in the app's cache (`/.config/<app>/cache`): what can be fetched
/// again (pages, their indexes, the cover, a book's metadata).
pub fn cache_file(name: &[u8]) -> Result<File, Error> {
    folder_file(system::DSN_FOLDER_CACHE, name)
}

/// `name` in one of the app's own folders, which the reader makes.
fn folder_file(kind: i32, name: &[u8]) -> Result<File, Error> {
    let mut folder = [0; 256];
    let length = usize::try_from(system::dsn_fs_folder(kind, b"", &mut folder))
        .map_err(|_| Error::Storage)?;
    let mut path = folder.get(..length).ok_or(Error::Storage)?.to_vec();
    if path.last() != Some(&b'/') {
        path.push(b'/');
    }
    path.extend_from_slice(name);
    Ok(File { path })
}

/// Fetches the cover image at `address` into the app's cache, over the one
/// fetched before: one cover is kept, the book on screen's. `None` on any
/// failure: a cover is never more than a picture. Wi-Fi is joined first,
/// by [`connected`].
pub fn cover(address: &str, sign_in: Option<&SignIn>) -> Option<File> {
    let file = cache_file(b"cover").ok()?;
    request(address, &file.path, sign_in, "").ok()?;
    let mut head = [0; 4];
    let read = usize::try_from(system::dsn_fs_read_at(&file.path, 0, &mut head)).ok()?;
    download::is_picture(&head[..read.min(head.len())]).then_some(file)
}

/// A catalog's sign-in: the `Authorization` line its saved user name and
/// password make, for requests to its own origin only.
pub struct SignIn {
    /// The catalog's address: a request goes signed only to its origin.
    catalog: String,
    /// `Authorization: Basic ...`.
    line: String,
}

impl SignIn {
    /// The sign-in of `catalog`; none without a user name (a password alone
    /// signs in as nobody).
    pub fn of(catalog: &Catalog) -> Option<SignIn> {
        (!catalog.username.is_empty()).then(|| SignIn {
            catalog: catalog.url.clone(),
            line: http::authorization(&catalog.username, &catalog.password),
        })
    }
}

/// Fetches `address` into `file` on the card.
fn fetch_to(
    address: &str,
    file: File,
    sign_in: Option<&SignIn>,
    accept: &'static str,
) -> Result<Fetched, Error> {
    if !url::is_web(address) || address.len() > 1024 {
        return Err(Error::BadUrl);
    }
    request(address, &file.path, sign_in, accept)?;
    Ok(Fetched {
        file,
        requested: String::from(address),
        accept,
        status: None,
        final_url: None,
        content_type: None,
    })
}

/// Fetches a feed page (or a publication's document, as `accept` asks)
/// for `step` and indexes it; it becomes the page on screen only when that
/// worked. Wi-Fi is joined first, by [`connected`]; signed with `sign_in`
/// (the open catalog's) on its origin.
pub fn open(
    pages: &mut Pages,
    (step, address, accept): (Step, &str, &'static str),
    locale: &str,
    sign_in: Option<&SignIn>,
) -> Result<(Fetched, Feed), Error> {
    let slot = pages.take(step);
    let fetched = fetch_to(address, cache_file(&slot.name())?, sign_in, accept)?;
    let index = reindex(&fetched, locale)?;
    pages.commit(step, String::from(fetched.base()), slot);
    Ok((fetched, index))
}

/// Indexes a list's first page, fetched before; its rows go beside it.
pub fn reindex(fetched: &Fetched, locale: &str) -> Result<Feed, Error> {
    // On the heap, not the stack: a chunk of rows is written from deep in
    // the parse, and the list keeps its rows on the card, not the heap.
    let mut window = alloc::vec![0; WINDOW];
    let reader = &mut fetched.reader(&mut window, 0);
    Feed::index(reader, fetched.base(), locale, rows(fetched))
}

/// The list whose first page is `fetched`, as [`Feed::keep`] kept it.
pub fn load(fetched: &Fetched) -> Option<Feed> {
    Feed::load(fetched.base(), rows(fetched))
}

fn rows(fetched: &Fetched) -> alloc::boxed::Box<dyn RowStore> {
    alloc::boxed::Box::new(CardRows {
        path: fetched.file.path.clone(),
    })
}

/// Fetches the list's next page beside its first, `fetched`, and reads
/// its rows onto the list. The bar's network sign shows while it loads.
pub fn more(
    fetched: &Fetched,
    feed: &mut Feed,
    locale: &str,
    sign_in: Option<&SignIn>,
) -> Result<(), Error> {
    let last = feed.pages().checked_sub(1).ok_or(Error::NotOpds)?;
    let address = feed.next(&page_file(fetched, last)).ok_or(Error::BadUrl)?;
    connect()?;
    let page = fetch_to(
        &address,
        page_file(fetched, feed.pages()),
        sign_in,
        http::FEED_ACCEPT,
    )?;
    let mut window = alloc::vec![0; WINDOW];
    feed.append(&mut page.reader(&mut window, 0), &address, locale)
}

/// The document of page `page` of the list whose first page is `fetched`:
/// its own file for the first, `feed0a.json.p3` beside it for the fourth.
pub fn page_file(fetched: &Fetched, page: u8) -> File {
    let mut path = fetched.file.path.clone();
    if page > 0 {
        path.extend_from_slice(b".p");
        path.push(hex(page));
    }
    File { path }
}

/// A list's rows on the card, beside its first page: chunk 18 is
/// `feed0a.json.r12` and its text `feed0a.json.t12`, the URL of page 3
/// `feed0a.json.u03`, and the list kept while covered `feed0a.json.h00`.
struct CardRows {
    path: Vec<u8>,
}

impl CardRows {
    fn file(&self, key: u16) -> Vec<u8> {
        let mut path = self.path.clone();
        let [high, low] = key.to_be_bytes();
        let kind = b"ruth"[usize::from(high).min(3)];
        path.extend_from_slice(&[b'.', kind, hex(low >> 4), hex(low)]);
        path
    }
}

impl RowStore for CardRows {
    fn write(&self, key: u16, bytes: &[u8]) -> bool {
        system::dsn_fs_write(&self.file(key), bytes) >= 0
    }

    fn read_at(&self, key: u16, offset: u32, out: &mut [u8]) -> Option<usize> {
        (&File {
            path: self.file(key),
        })
            .read_at(offset, out)
    }
}

fn hex(digit: u8) -> u8 {
    b"0123456789abcdef"[usize::from(digit & 15)]
}

/// A publication's details, from its offset in `document`.
pub fn publication(document: &File, offset: u32, locale: &str) -> Result<Publication, Error> {
    let mut window = [0; WINDOW];
    Publication::read(&mut Reader::at(document, &mut window, offset), locale)
}

/// Asks for a line of text with the firmware's keyboard, under `prompt`,
/// starting from `initial` (empty: an empty keyboard): what was typed,
/// spaces at its ends left out, empty when nothing was; None when the
/// reader cancels.
pub fn ask(prompt: &str, initial: &str) -> Option<String> {
    let mut typed = [0; 512];
    let asked = system::dsn_text_input_with(prompt.as_bytes(), initial.as_bytes(), &mut typed);
    let length = usize::try_from(asked).ok()?;
    let mut text = String::new();
    utf8::push(&mut text, typed.get(..length)?.trim_ascii());
    Some(text)
}

/// The lookups to try for a publication on metadata.dev, in order: give
/// them to [`lookup`].
pub fn lookups(publication: &Publication) -> [Option<String>; 2] {
    let isbn = publication.isbn();
    metadata::lookups(isbn.as_deref(), &publication.title, publication.author())
}

/// What metadata.dev says about a book, trying `lookups` (from
/// [`lookups`]) in turn. Wi-Fi is joined first, by [`connected`].
pub fn lookup(lookups: &[Option<String>; 2]) -> Result<Book, Error> {
    let mut failure = Error::NotFound;
    for address in lookups.iter().flatten() {
        match lookup_at(address) {
            Err(error) if metadata::falls_back(error) => failure = error,
            answer => return answer,
        }
    }
    Err(failure)
}

fn lookup_at(address: &str) -> Result<Book, Error> {
    let fetched = fetch_to(address, cache_file(b"metadata.json")?, None, "")?;
    let mut window = [0; WINDOW];
    metadata::read(&mut fetched.reader(&mut window, 0))
}
