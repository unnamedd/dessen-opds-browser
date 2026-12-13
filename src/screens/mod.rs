//! The app's screens. They share one message type: the runtime is built
//! once per message type, so one enum for every screen keeps the image
//! small, and each screen's `update` reads the messages it sends.

mod editor;
mod feed;
mod home;
mod more_info;
mod publication;

pub use home::Home;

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
    // The saved servers.
    /// Open the catalog at this index.
    OpenCatalog(usize),
    /// Open Add Server.
    AddCatalog,
    /// Show the options of the catalog at this index: Open, Edit, Delete.
    ServerOptions(usize),
    // Add Server and Edit Server.
    /// Type the field at this index (`editor::FIELDS`).
    Type(usize),
    /// The choice made in a dialog: a server's options, or "Delete it?"
    /// (0 Delete, 1 Keep).
    Answer(usize),
    /// A dialog was dismissed.
    Dismiss,
    /// Back on Add Server with fields typed and no address: ask before
    /// they are lost.
    Leave,
    // A feed page.
    /// The row at this index of the page was chosen.
    Open(usize),
    /// The list neared its end: read its next page onto it.
    More,
    /// The next page of a paged screen (a publication, More Info).
    Next,
    /// The previous page of a paged screen.
    Previous,
    /// Try again what failed.
    Retry,
    /// Open Edit Server for the catalog browsed, to sign in.
    SignIn,
    // A publication.
    /// Act on the publication's link: download, borrow, buy.
    Download,
    /// Download the publication's sample and read it.
    Sample,
    /// Open the downloaded book in the reader.
    Read,
    /// Look the publication up on metadata.dev.
    MoreInfo,
    /// Fetch the publication's cover and show it.
    Cover,
    /// Open the feed of the publication's subject at this index.
    Subject(usize),
    /// The download moved or ended: show how it stands.
    Progress,
    /// Back while it downloads: stop it and leave, in the one press.
    LeaveDownload,
}
