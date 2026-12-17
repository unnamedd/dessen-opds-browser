//! A publication: its cover, authors and facts, its subjects, its
//! description, and More Info, its Sample, and the one next step its link
//! names: Download, Borrow (or Place Hold), Buy; Read once it is on the
//! card.

use alloc::borrow::Cow;
use alloc::string::String;
use alloc::vec::Vec;

use opds::words::{self, Fact};
use opds::{Access, Error, Publication, http, publication::Offer, text};
use opds_browser::net;
use opds_browser::session::{Document, Page, Session};
use xpui::SwipeDir;
use xpui::prelude::*;
use xpui::{
    Alignment, Badge, BadgeState, ButtonStyle, Font, NavigationScreen, PagedView, Paging, TagList,
    join, present,
};

use super::Msg;
use super::more_info::MoreInfo;
use crate::components::{Cover, Facts};

/// The most bytes of the description shown in one piece: a piece always
/// fits one page, on the smallest screen.
pub const PIECE_MAX: usize = 320;
/// The most bytes of the description shown at all.
pub const SUMMARY_MAX: usize = 1536;

/// Where the book is.
enum Copy {
    /// Not on the card.
    None,
    /// On the card, at this path.
    Saved(String),
    /// The download failed.
    Failed(Error),
}

/// One publication, on a screen of its own.
pub struct Book {
    session: &'static Session,
    /// The document it was read from: its links are read again from there.
    document: Document,
    /// The screen holds a page of the catalog (a publication document
    /// opened as a page): leaving it leaves the page.
    owns_page: bool,
    publication: Publication,
    authors: String,
    facts: Vec<Fact>,
    /// The description, in pieces that fit a page.
    pieces: Vec<String>,
    copy: Copy,
    /// What the button that acts on its link says: Download, Borrow, Place
    /// Hold, Buy.
    action: &'static str,
    /// The cover's picture on the card, as the board draws it: only its
    /// path. Until it is fetched (while `publication.cover` still says
    /// where it is), and when it cannot be had, the placeholder shows.
    picture: Option<net::File>,
    paging: Paging,
}

/// Shows the publication at `offset` of page `number` of `page`, or says
/// why it cannot be read. Out of line, so the publication and the book are never in the
/// frames of the feed screen and [`feed::open`](super::feed::open), which
/// read feeds through deeper calls. Its own frame stays small: reading the
/// publication, looking its cover up and making the book are each a call of
/// their own, and the publication read is handed on whole, never moved.
#[inline(never)]
pub fn show(
    session: &'static Session,
    page: &mut Page,
    (number, offset): (u8, u32),
    owns_page: bool,
) -> Result<(), Error> {
    let mut read = read(session, page, (number, offset));
    let picture = match &mut read {
        Ok((publication, document)) => kept_cover(publication, document),
        Err(_) => None,
    };
    present_book(session, read, owns_page, picture)
}

/// The publication and its document ([`Session::publication`]). Out of
/// line, as reading it takes a deep frame: gone before the cover is looked
/// up.
#[inline(never)]
fn read(
    session: &'static Session,
    page: &mut Page,
    (number, offset): (u8, u32),
) -> Result<(Publication, Document), Error> {
    session.publication(page, number, offset)
}

/// The cover of `publication` as an earlier visit converted it, when the
/// card keeps it: drawn from the first paint, without the network, and the
/// publication has no cover left to fetch. Out of line, so the cache's
/// paths and index are never on the stack under the book's frame.
#[inline(never)]
fn kept_cover(publication: &mut Publication, document: &Document) -> Option<net::File> {
    let address = document.link(publication.cover)?;
    let file = net::kept_cover(&address, Cover::size().height)?;
    publication.cover = 0;
    Some(file)
}

/// The book's screen made and shown, for the publication `read`. Out of
/// line, as the book is large.
#[inline(never)]
fn present_book(
    session: &'static Session,
    read: Result<(Publication, Document), Error>,
    owns_page: bool,
    picture: Option<net::File>,
) -> Result<(), Error> {
    let (publication, document) = read?;
    let offer = publication
        .acquisition()
        .map_or_else(Offer::default, |link| link.offer(&document.file));
    present(Book::new(
        session,
        document,
        publication,
        offer,
        owns_page,
        picture,
    ));
    Ok(())
}

impl Book {
    /// The screen for `publication`, read from `document`, a page on
    /// screen, with its cover as an earlier visit converted it
    /// ([`kept_cover`]); looks on the card for a copy a download already
    /// made.
    pub fn new(
        session: &'static Session,
        document: Document,
        mut publication: Publication,
        offer: Offer,
        owns_page: bool,
        picture: Option<net::File>,
    ) -> Book {
        let summary = publication.summary(SUMMARY_MAX);
        // Shown in pieces from here on: the description goes before they
        // are cut.
        publication.description = String::new();
        let pieces = text::pieces(&summary, PIECE_MAX);
        drop(summary);
        let action = offer.action(publication.access());
        let facts = words::facts(&publication, offer);
        let copy = match publication.acquisition() {
            Some(_) => net::downloaded(publication.author(), &publication.title)
                .map_or(Copy::None, Copy::Saved),
            None => Copy::None,
        };
        Book {
            session,
            document,
            owns_page,
            authors: words::names(&publication.authors),
            facts,
            publication,
            pieces,
            copy,
            action,
            picture,
            paging: Paging::new(),
        }
    }

    /// What the copy's state means, in a sentence, if anything.
    fn said(&self) -> Option<Cow<'static, str>> {
        let said = match &self.copy {
            Copy::Saved(path) => join!("On the card as ", path.trim_start_matches('/')).into(),
            Copy::Failed(error) => words::problem(*error).reason.into(),
            Copy::None => words::access_line(self.publication.access())?.into(),
        };
        Some(said)
    }

    /// The cover beside the authors, the copy's state and the facts.
    fn header(&self) -> impl View<Msg> + use<'_> {
        let authors = (!self.authors.is_empty())
            .then(|| Text::new(self.authors.as_str()).bold().line_limit(2));
        let said = self
            .said()
            .map(|said| Text::new(said).font(Font::ui_small()).line_limit(3));
        let about = vstack![8;
            authors,
            self.mark(),
            said,
            Facts { facts: &self.facts },
        ];
        let cover = Cover {
            picture: self.picture.as_ref().map(|file| file.path.as_slice()),
        };
        hstack![16; cover, about.flexible()].align(Alignment::Start)
    }

    /// The subjects, under the header, if it has any: an item of the pages
    /// of their own, so they go to the next page when they do not fit. One
    /// that links to a feed is a control.
    fn tags(&self) -> Option<impl View<Msg> + use<'_>> {
        let publication = &self.publication;
        let subjects = publication.subjects();
        subjects.clone().next()?;
        let tags = TagList::new(subjects)
            .on_tag_tap(|index| publication.subject_link(index).map(|_| Msg::Subject(index)));
        Some(tags)
    }

    /// The copy's state, on a badge: solid once it is on the card, grey
    /// when it cannot be had here or the download failed.
    fn mark(&self) -> Option<Badge<'_>> {
        let (word, state) = match &self.copy {
            Copy::Saved(_) => ("Downloaded", BadgeState::Done),
            Copy::Failed(error) => (words::problem(*error).title, BadgeState::Wrong),
            Copy::None if self.publication.access() == Access::NotHere => {
                (words::NOT_HERE, BadgeState::Wrong)
            }
            Copy::None => return None,
        };
        Some(Badge::new(word).state(state))
    }

    /// More Info, Sample when it has one, and the one next step: Read once
    /// the book is on the card, else what its link names.
    fn actions(&self) -> impl View<Msg> + use<> {
        let next = match &self.copy {
            Copy::Saved(_) => Some(("Read", Msg::Read)),
            _ if self.publication.acquisition().is_some() => Some((self.action, Msg::Download)),
            _ => None,
        };
        let sample = self
            .publication
            .sample()
            .map(|_| Button::new("Sample", Msg::Sample));
        // The screen opens on the next step, not on More Info.
        let next = next.map(|(title, message)| {
            Button::new(title, message)
                .style(ButtonStyle::Prominent)
                .default_focus()
        });
        HStack::controls()
            .push(Button::new("More Info", Msg::MoreInfo))
            .push(sample)
            .push(next)
    }

    /// The cover the card does not keep ([`kept_cover`]): fetched and
    /// converted under the app's "Loading Cover" popup, over the
    /// placeholder. Back or Home stops the fetch, and the Back then leaves
    /// the screen, as it does (the host hands it on); on a failure, or that
    /// stop, the placeholder stays meanwhile.
    /// Once it is fetched, or not, the publication has no cover left to
    /// fetch.
    #[inline(never)]
    fn cover(&mut self) {
        let at = core::mem::take(&mut self.publication.cover);
        let height = Cover::size().height;
        let Some(address) = self.document.link(at) else {
            return;
        };
        let publication = &self.publication;
        let fetched = self
            .session
            .signed(|sign_in| net::fetch_cover(publication, &address, height, sign_in));
        if let Ok(file) = fetched {
            self.picture = Some(file);
        }
    }

    /// Acts on the link its button names, as a download, signed in on the
    /// catalog's own server ([`Book::fetch`]). A link to a publication
    /// document opens it, as a page.
    fn download(&mut self) {
        let Some(link) = self.publication.acquisition() else {
            return;
        };
        let Some(address) = self.document.link(link.at) else {
            self.copy = Copy::Failed(Error::Storage);
            return;
        };
        if link.document {
            let document = (address.as_str(), http::PUB_ACCEPT);
            super::feed::open(self.session, &self.publication.title, document);
            return;
        }
        let title = self.publication.title.clone();
        self.fetch(&address, &title, false);
    }

    /// Fetches the book at `address` to the card as `title`, under a
    /// popup that says so, while the screen and its buttons stay as they
    /// are (nothing reaches them while it blocks); one already there is
    /// the end at once. `sample`: it opens in the reader once saved. Back
    /// or Home stops it, and the Back then leaves the screen, as it does
    /// (the host hands it on); the screen says nothing of the stop.
    fn fetch(&mut self, address: &str, title: &str, sample: bool) {
        let author = self.publication.author();
        let message = words::downloading(&self.publication.title);
        let saved = self
            .session
            .signed(|sign_in| net::download(address, (author, title), sign_in, &message));
        match saved {
            Ok(path) => self.saved(path, sample),
            Err(error) if !error.is_said() => {}
            // The badge says why.
            Err(error) => self.copy = Copy::Failed(error),
        }
    }

    /// The book is on the card at `path`: the sample opens in the reader.
    fn saved(&mut self, path: String, sample: bool) {
        if sample {
            net::open_book(&path);
        } else {
            self.copy = Copy::Saved(path);
        }
    }

    /// The sample, fetched as a book is (as "<title> (Sample)") and opened
    /// in the reader; a failure shows as a download's does.
    fn sample(&mut self) {
        let address = self
            .publication
            .sample()
            .and_then(|link| self.document.link(link.at));
        let Some(address) = address else {
            return;
        };
        let title = join!(self.publication.title.as_str(), " (Sample)");
        self.fetch(&address, &title, true);
    }
}

impl Screen for Book {
    type Message = Msg;

    fn body(&self) -> impl View<Msg> {
        let pieces = self
            .pieces
            .iter()
            .map(|piece| Text::new(piece.as_str()).wrap().boxed());
        // Gathered here rather than chained: a chain of three kinds of
        // iterator is several hundred bytes more on the device.
        let mut items = Vec::with_capacity(self.pieces.len() + 2);
        items.push(self.header().boxed());
        items.extend(self.tags().map(Modifiers::boxed));
        items.extend(pieces);
        let pages = PagedView::new(self.paging.clone(), 16, items).turns(Msg::Previous, Msg::Next);
        NavigationScreen::new(pages)
            .title(self.publication.title.as_str())
            .paging(self.paging.clone())
            .footer(self.actions())
    }

    fn update(&mut self, message: Msg) {
        match message {
            Msg::Cover => self.cover(),
            Msg::Download => self.download(),
            Msg::Sample => self.sample(),
            Msg::Read => {
                if let Copy::Saved(path) = &self.copy {
                    net::open_book(path);
                }
            }
            Msg::MoreInfo => {
                if let Some(more) = MoreInfo::look_up(net::lookups(&self.publication)) {
                    present(more);
                }
            }
            Msg::Subject(index) => {
                let name = self.publication.subjects().nth(index);
                let address = self.publication.subject_link(index);
                if let (Some(name), Some(address)) =
                    (name, address.and_then(|at| self.document.link(at)))
                {
                    super::feed::open(self.session, name, (&address, http::FEED_ACCEPT));
                }
            }
            Msg::Next => {
                self.paging.next();
            }
            Msg::Previous => {
                self.paging.previous();
            }
            _ => {}
        }
    }

    /// The screen has shown with the placeholder: now the cover is
    /// fetched, once.
    fn tick(&self) -> Option<Msg> {
        let wanted = self.picture.is_none() && self.publication.cover != 0;
        wanted.then_some(Msg::Cover)
    }

    fn on_swipe(&self, direction: SwipeDir) -> Option<Msg> {
        super::turn(direction)
    }

    /// Leaving: let go of the publication before the page below is read
    /// again. XPUI calls this as it pops the screen, then drops the screen,
    /// then uncovers the one below.
    fn on_exit(&mut self) {
        if self.owns_page {
            self.session.leave();
        }
        self.publication = Publication::default();
        self.pieces = Vec::new();
        self.facts = Vec::new();
        self.picture = None;
    }
}
