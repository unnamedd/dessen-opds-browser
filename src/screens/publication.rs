//! A publication: its cover, authors and facts, its subjects, its
//! description, and More Info, its Sample, and the one next step its link
//! names: Download, Borrow (or Place Hold), Buy; Read once it is on the
//! card.

use alloc::borrow::Cow;
use alloc::string::String;
use alloc::vec::Vec;

use opds::words::{self, Fact};
use opds::{Access, Error, Publication, download, http, publication::Offer, text};
use opds_browser::net::{self, Progress, Started};
use opds_browser::session::{Document, Page, Session};
use xpui::prelude::*;
use xpui::{
    Alignment, Badge, BadgeState, ButtonStyle, Font, NavigationScreen, PagedView, Paging, Popup,
    TagList, join, present,
};
use xpui::{Key, SwipeDir, dismiss};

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

/// A download the screen shows while it runs, in a popup with a bar; Back
/// stops it and leaves, and nothing else on the screen starts anything
/// meanwhile.
struct Downloading {
    download: net::Download,
    /// "Downloading" and the title, cut to a popup's line.
    message: String,
    /// The sample: it opens in the reader once saved.
    sample: bool,
    /// How it stood when last shown.
    shown: Progress,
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
    /// The cover's picture, fetched to the card: only its path, as the
    /// board draws it from there. Until it is fetched (while
    /// `publication.cover` still says where it is), and when it cannot be
    /// had, the placeholder shows.
    picture: Option<net::File>,
    paging: Paging,
    downloading: Option<Downloading>,
}

/// Shows the publication at `offset` of page `number` of `page`, or says
/// why it cannot be read. Out of line, so the publication and the book are never in the
/// frames of the feed screen and [`feed::open`](super::feed::open), which
/// read feeds through deeper calls.
#[inline(never)]
pub fn show(
    session: &'static Session,
    page: &mut Page,
    (number, offset): (u8, u32),
    owns_page: bool,
) -> Result<(), Error> {
    let (publication, document) = session.publication(page, number, offset)?;
    let offer = publication
        .acquisition()
        .map_or_else(Offer::default, |link| link.offer(&document.file));
    present(Book::new(session, document, publication, offer, owns_page));
    Ok(())
}

impl Book {
    /// The screen for `publication`, read from the page on screen; looks
    /// on the card for a copy a download already made.
    pub fn new(
        session: &'static Session,
        document: Document,
        mut publication: Publication,
        offer: Offer,
        owns_page: bool,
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
            picture: None,
            paging: Paging::new(),
            downloading: None,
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
        let (picture, coming) = match &self.picture {
            Some(file) => (Some(file.path.as_slice()), false),
            None => (None, self.publication.cover != 0),
        };
        let cover = Cover { picture, coming };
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

    /// The cover, fetched to the card while the placeholder's ring, the
    /// bar's network sign and "Loading Cover" show; `None`, the
    /// placeholder stays, on any failure.
    fn picture(&self) -> Option<net::File> {
        let address = self.document.link(self.publication.cover)?;
        let _loading = net::connected("Loading Cover").ok()?;
        self.session.signed(|sign_in| net::cover(&address, sign_in))
    }

    /// Acts on the link its button names, as a download: started, signed
    /// in on the catalog's own server, and shown in a popup while the app
    /// runs on ([`Book::moved`]). A link to a publication document opens
    /// it, as a page.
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

    /// Starts fetching the book at `address` to the card as `title`; one
    /// already there is the end at once. `sample`: it opens in the reader
    /// once saved.
    fn fetch(&mut self, address: &str, title: &str, sample: bool) {
        let author = self.publication.author();
        let started = self
            .session
            .signed(|sign_in| net::start(address, author, title, sign_in));
        match started {
            Ok(Started::Coming(download)) => {
                self.downloading = Some(Downloading {
                    download,
                    message: words::downloading(&self.publication.title),
                    sample,
                    shown: Progress::Coming {
                        received: 0,
                        total: 0,
                    },
                });
            }
            Ok(Started::Already(path)) => self.saved(path, sample),
            Err(error) => self.failed(error, sample),
        }
    }

    /// The download moved or ended: the popup shows how far it is, and at
    /// its end the book is on the card (the sample opens), or the badge
    /// says why not; stopped, the book is as it was and nothing is said.
    fn moved(&mut self) {
        let Some(downloading) = &mut self.downloading else {
            return;
        };
        downloading.shown = downloading.download.progress();
        let Progress::Ended(end) = downloading.shown else {
            return;
        };
        let Some(Downloading {
            download, sample, ..
        }) = self.downloading.take()
        else {
            return;
        };
        match download.finish(end) {
            Ok(path) => self.saved(path, sample),
            Err(error) => self.failed(error, sample),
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

    /// A download failed: the badge says why; stopped, the book is as it
    /// was before any download (a sample leaves it as it is).
    fn failed(&mut self, error: Error, sample: bool) {
        if error.is_said() {
            self.copy = Copy::Failed(error);
        } else if !sample {
            self.copy = Copy::None;
        }
    }

    /// Stops the download, if one runs: no file is kept.
    fn stop(&mut self) {
        if let Some(downloading) = self.downloading.take() {
            downloading.download.stop();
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
        // While it downloads: the title and a bar, or "Loading" alone while
        // no size is known. Back stops it and leaves.
        let showing = self
            .downloading
            .as_ref()
            .map(|downloading| match downloading.shown {
                Progress::Coming { received, total } if total > 0 => (
                    downloading.message.as_str(),
                    Some(download::percent(received, total)),
                ),
                _ => ("Loading", None),
            });
        let bar =
            showing.and_then(|(message, percent)| Some(Popup::new(message).progress(percent?)));
        let plain = showing
            .filter(|(_, percent)| percent.is_none())
            .map(|(message, _)| Popup::new(message));
        NavigationScreen::new(pages)
            .title(self.publication.title.as_str())
            .paging(self.paging.clone())
            .footer(self.actions())
            .popup(bar)
            .popup(plain)
    }

    fn update(&mut self, message: Msg) {
        // While a book downloads, the screen stays as it is, but nothing on
        // it starts more: only Back, which stops it and leaves.
        let starts = matches!(
            message,
            Msg::Download | Msg::Sample | Msg::MoreInfo | Msg::Subject(_)
        );
        if starts && self.downloading.is_some() {
            return;
        }
        match message {
            Msg::Cover => {
                self.picture = self.picture();
                self.publication.cover = 0;
            }
            Msg::Download => self.download(),
            Msg::Sample => self.sample(),
            Msg::Progress => self.moved(),
            Msg::LeaveDownload => {
                self.stop();
                dismiss();
            }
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

    /// A download's news, when it moved or ended. Else the placeholder is
    /// on screen, its ring turning: now the cover is fetched, once.
    fn tick(&self) -> Option<Msg> {
        if let Some(downloading) = &self.downloading {
            let news = downloading.download.progress() != downloading.shown;
            return news.then_some(Msg::Progress);
        }
        let wanted = self.picture.is_none() && self.publication.cover != 0;
        wanted.then_some(Msg::Cover)
    }

    fn on_swipe(&self, direction: SwipeDir) -> Option<Msg> {
        super::turn(direction)
    }

    /// Back while it downloads, the key or the bar's arrow: one press
    /// stops the download and leaves, never a first to close the popup.
    fn on_key(&self, key: Key) -> Option<Msg> {
        (key == Key::Back && self.downloading.is_some()).then_some(Msg::LeaveDownload)
    }

    /// Leaving: let go of the publication before the page below is read
    /// again. XPUI calls this as it pops the screen, then drops the screen,
    /// then uncovers the one below.
    fn on_exit(&mut self) {
        self.stop();
        if self.owns_page {
            self.session.leave();
        }
        self.publication = Publication::default();
        self.pieces = Vec::new();
        self.facts = Vec::new();
        self.picture = None;
    }
}
