//! The data layer's one door to the device: Wi-Fi, fetching into the app's
//! folder, reading those files a window at a time, downloading a book,
//! looking a book up on metadata.dev, and the saved catalog list. It only
//! carries out what `opds` decides (which file, which lookup, what an error
//! code means): that is all tested on the host.
//!
//! Every document is fetched to a file with `dsn_fetch_to_sd` (it follows
//! redirects and keeps nothing in app memory) and read back through a
//! [`WINDOW`]-byte window. Feed pages go to the files [`Pages`] picks, so
//! Back reads a file instead of the network; `metadata.json` holds the last
//! lookup.
//!
//! [`Fetched`] is the seam for the planned "fetch v2" call (status, final URL
//! after redirects, content type, request headers): today only what
//! `dsn_fetch_to_sd` reports is filled, the rest is `None`.

use alloc::string::String;
use alloc::vec::Vec;

use opds::catalogs::{self, List};
use opds::download::{self, Existing, Target};
use opds::json::{Reader, Source};
use opds::metadata::{self, Book};
use opds::pages::{Back, Pages, Step};
use opds::{Error, Feed, Publication, code, url};

// opds keeps dessen's error codes; they must stay the same numbers.
const _: () = assert!(
    code::INVALID == dessen::DSN_ERR_INVALID
        && code::IO == dessen::DSN_ERR_IO
        && code::TOO_BIG == dessen::DSN_ERR_TOO_BIG
        && code::UNAVAILABLE == dessen::DSN_ERR_UNAVAILABLE
        && code::DENIED == dessen::DSN_ERR_DENIED
);

/// The bytes read from the card at a time (on the stack while parsing).
pub const WINDOW: usize = 512;

/// A file on the card, read a window at a time. Its path is bytes, as the
/// firmware gives the app's folder.
pub struct File {
    pub path: Vec<u8>,
}

impl Source for &File {
    fn read_at(&mut self, offset: u32, out: &mut [u8]) -> Option<usize> {
        usize::try_from(dessen::dsn_fs_read_at(&self.path, offset, out)).ok()
    }
}

/// A fetched document: where it is and what is known of the answer.
pub struct Fetched {
    pub file: File,
    /// The URL asked for.
    pub requested: String,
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

/// Joins Wi-Fi (at once when already joined).
pub fn connect() -> Result<(), Error> {
    match dessen::dsn_wifi_connect() {
        0.. => Ok(()),
        failure => Err(Error::from_fetch(failure)),
    }
}

/// The device's language ("en"), for language maps: letters only.
pub fn locale() -> String {
    let mut code = [0; 16];
    let length = usize::try_from(dessen::dsn_locale(&mut code)).unwrap_or(0);
    code.iter()
        .take(length)
        .take_while(|byte| byte.is_ascii_alphabetic())
        .map(|&byte| char::from(byte))
        .collect()
}

/// `name` in the app's folder.
fn app_file(name: &[u8]) -> Result<File, Error> {
    let mut folder = [0; 256];
    let length =
        usize::try_from(dessen::dsn_fs_app_dir(&mut folder)).map_err(|_| Error::Storage)?;
    let mut path = folder.get(..length).ok_or(Error::Storage)?.to_vec();
    if path.last() != Some(&b'/') {
        path.push(b'/');
    }
    path.extend_from_slice(name);
    Ok(File { path })
}

/// Fetches `address` into `file` on the card.
fn fetch_to(address: &str, file: File) -> Result<Fetched, Error> {
    if !url::is_web(address) || address.len() > 1024 {
        return Err(Error::BadUrl);
    }
    let fetched = dessen::dsn_fetch_to_sd(address.as_bytes(), &file.path);
    if fetched < 0 {
        return Err(Error::from_fetch(fetched));
    }
    Ok(Fetched {
        file,
        requested: String::from(address),
        status: None,
        final_url: None,
        content_type: None,
    })
}

/// Fetches a feed page for `step` and indexes it; it becomes the page on
/// screen only when that worked. Joins Wi-Fi first.
pub fn open(
    pages: &mut Pages,
    step: Step,
    address: &str,
    locale: &str,
) -> Result<(Fetched, Feed), Error> {
    connect()?;
    let slot = pages.take(step);
    let fetched = fetch_to(address, app_file(&slot.name())?)?;
    let index = reindex(&fetched, locale)?;
    pages.commit(step, String::from(fetched.base()), slot);
    Ok((fetched, index))
}

/// Back: the page under the one on screen, from its file when it is still
/// there, else fetched again. None when there was nothing under it.
pub fn back(pages: &mut Pages, locale: &str) -> Option<Result<(Fetched, Feed), Error>> {
    let back = pages.back()?;
    let address = String::from(&pages.top()?.url);
    let file = match back {
        Back::Read(slot) => app_file(&slot.name()).ok(),
        Back::Fetch => None,
    };
    let Some(file) = file else {
        return Some(open(pages, Step::Replace, &address, locale));
    };
    let fetched = Fetched {
        file,
        requested: address,
        status: None,
        final_url: None,
        content_type: None,
    };
    Some(match reindex(&fetched, locale) {
        Ok(index) => Ok((fetched, index)),
        // The file is gone or damaged: fetch the page again.
        Err(_) => open(pages, Step::Replace, &fetched.requested, locale),
    })
}

/// Indexes a feed fetched before.
pub fn reindex(fetched: &Fetched, locale: &str) -> Result<Feed, Error> {
    let mut window = [0; WINDOW];
    Feed::read(&mut fetched.reader(&mut window, 0), fetched.base(), locale)
}

/// A publication's details, from its offset in a fetched feed.
pub fn publication(fetched: &Fetched, offset: u32, locale: &str) -> Result<Publication, Error> {
    let mut window = [0; WINDOW];
    Publication::read(
        &mut fetched.reader(&mut window, offset),
        fetched.base(),
        locale,
    )
}

/// What a download did.
pub enum Downloaded {
    /// Saved there.
    Saved(String),
    /// Already on the card there; nothing was fetched.
    Already(String),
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
    let read = dessen::dsn_fs_read_at(path.as_bytes(), 0, &mut head);
    let read = usize::try_from(read)
        .ok()
        .map(|count| &head[..count.min(head.len())]);
    Existing::of(read)
}

/// Ends the app and opens the book at `path` in the reader.
pub fn open_book(path: &str) {
    dessen::dsn_open_book(path.as_bytes());
}

/// Asks for a line of text with the firmware's keyboard, under `prompt`;
/// None when the reader cancels or types nothing.
pub fn ask(prompt: &str) -> Option<String> {
    let mut typed = [0; 512];
    let length = usize::try_from(dessen::dsn_text_input(prompt.as_bytes(), &mut typed)).ok()?;
    let typed = core::str::from_utf8(typed.get(..length)?)
        .ok()?
        .trim_ascii();
    (!typed.is_empty()).then(|| String::from(typed))
}

/// Downloads a book to where the firmware's own catalog puts books, never
/// over a file that is there. A download that is not an EPUB (a web page)
/// is deleted: the app has just created it.
pub fn download(
    acquisition: &opds::Acquisition,
    author: &str,
    title: &str,
) -> Result<Downloaded, Error> {
    connect()?;
    let target = download::target(author, title, &mut existing)?;
    let path = match target {
        Target::Already(path) => return Ok(Downloaded::Already(path)),
        Target::Fetch(path) => path,
    };
    let fetched = fetch_to(
        &acquisition.href,
        File {
            path: path.as_bytes().to_vec(),
        },
    )?;
    let mut head = [0; 4];
    let read = dessen::dsn_fs_read_at(&fetched.file.path, 0, &mut head);
    if read != 4 || !download::is_epub(&head) {
        dessen::dsn_fs_delete(&fetched.file.path);
        return Err(Error::NotABook);
    }
    Ok(Downloaded::Saved(path))
}

/// The lookups to try for a publication on metadata.dev, in order: give
/// them to [`lookup`].
pub fn lookups(publication: &Publication) -> [Option<String>; 2] {
    let isbn = publication.isbn();
    metadata::lookups(isbn.as_deref(), &publication.title, publication.author())
}

/// What metadata.dev says about a book, trying `lookups` (from
/// [`lookups`]) in turn.
pub fn lookup(lookups: &[Option<String>; 2]) -> Result<Book, Error> {
    connect()?;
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
    let fetched = fetch_to(address, app_file(b"metadata.json")?)?;
    let mut window = [0; WINDOW];
    metadata::read(&mut fetched.reader(&mut window, 0))
}

/// The saved catalogs (the built-in list when none were saved, or when the
/// file is damaged: then [`List::damaged`] says so).
pub fn load_catalogs() -> List {
    let Ok(file) = app_file(b"catalogs.json") else {
        return List {
            catalogs: catalogs::built_in(),
            damaged: false,
        };
    };
    let mut window = [0; WINDOW];
    List::load(&mut Reader::new(&file, &mut window))
}

/// Saves the catalog list; [`Error::Malformed`] when the saved file is
/// damaged (it is kept, not saved over).
pub fn save_catalogs(list: &List) -> Result<(), Error> {
    let text = list.file().ok_or(Error::Malformed)?;
    let file = app_file(b"catalogs.json")?;
    match dessen::dsn_fs_write(&file.path, text.as_bytes()) {
        0.. => Ok(()),
        _ => Err(Error::Storage),
    }
}
