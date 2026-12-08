//! The app's screens. They share one message type: the runtime is built
//! once per message type, so one enum for every screen keeps the image
//! small, and each screen's `update` reads the messages it sends.

mod catalogs;
mod feed;
mod more_info;
mod publication;

pub use catalogs::Catalogs;

use xpui::SwipeDir;

/// The page a swipe turns to, on a screen that shows pages: a swipe to the
/// left shows the next one, as a book does.
fn turn(direction: SwipeDir) -> Option<Msg> {
    match direction {
        SwipeDir::Left => Some(Msg::Next),
        SwipeDir::Right => Some(Msg::Previous),
        _ => None,
    }
}

/// What a control of any screen sends.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Msg {
    // Catalogs.
    /// Open the catalog at this index.
    OpenCatalog(usize),
    /// Ask for a catalog's address and add it.
    AddCatalog,
    /// Ask which catalog to remove.
    RemoveCatalog,
    /// This catalog was picked to be removed: ask if sure.
    Remove(usize),
    /// The answer to "Remove it?": 0 Remove, 1 Keep.
    Answer(usize),
    /// A dialog was dismissed.
    Dismiss,
    // A feed page.
    /// The row at this index of the page was chosen.
    Open(usize),
    /// The feed's next page.
    Next,
    /// The feed's previous page.
    Previous,
    /// Ask for words and search the feed.
    Search,
    /// Try again what failed.
    Retry,
    // A publication.
    /// Download the publication.
    Download,
    /// Open the downloaded book in the reader.
    Read,
    /// Look the publication up on metadata.dev.
    MoreInfo,
}
