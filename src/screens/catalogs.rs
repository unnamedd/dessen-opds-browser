//! The root screen: the saved catalogs, Add Catalog and Remove.

use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

use opds::catalogs::{self, List};
use opds::{Error, url, words};
use opds_browser::net;
use opds_browser::session::Session;
use xpui::prelude::*;
use xpui::{
    ButtonStyle, ContentUnavailable, List as Rows, ListRow, Modal, NavigationScreen, Scrim,
    ScrollView, join,
};

use super::{Msg, feed};

/// Which question the screen is asking.
enum Asking {
    Nothing,
    /// Which catalog to remove.
    Which,
    /// Whether to remove this one: its index, and the question.
    Sure(usize, String),
}

/// The saved catalogs; one opens a catalog's first page.
pub struct Catalogs {
    session: Rc<Session>,
    list: List,
    /// "2 catalogs", for the bar.
    count: String,
    asking: Asking,
    /// What the last change did, when it did not do what was asked.
    notice: Option<&'static str>,
}

impl Catalogs {
    /// The screen over the catalogs saved on the card.
    pub fn new(session: Rc<Session>) -> Catalogs {
        let list = net::load_catalogs();
        Catalogs {
            session,
            count: count(&list),
            list,
            asking: Asking::Nothing,
            notice: None,
        }
    }

    fn content(&self) -> impl Element<Msg> + use<'_> {
        if self.list.catalogs.is_empty() {
            let add = PushButton::new("Add Catalog", Msg::AddCatalog).style(ButtonStyle::Prominent);
            let empty = ContentUnavailable::new(
                "No Catalogs",
                "Add a catalog by its web address to browse it.",
            );
            return Either::First(empty.action(add));
        }
        let rows = self
            .list
            .catalogs
            .iter()
            .enumerate()
            .map(|(index, catalog)| {
                ListRow::new(catalog.title.as_str())
                    .subtitle(url::host(&catalog.url))
                    .on_tap(Msg::OpenCatalog(index))
            });
        Either::Second(ScrollView::new(Rows::new().extend(rows)))
    }

    /// Add Catalog and Remove, in the bar while there are catalogs (the
    /// empty screen offers Add Catalog itself).
    fn actions<'a>(&self) -> impl Iterator<Item = PushButton<'a, Msg>> + use<'a> {
        let shown = !self.list.catalogs.is_empty();
        [
            ("Add Catalog", Msg::AddCatalog),
            ("Remove", Msg::RemoveCatalog),
        ]
        .into_iter()
        .filter(move |_| shown)
        .map(|(title, message)| PushButton::new(title, message))
    }

    fn dialog(&self) -> Option<Modal<Msg>> {
        let dialog = match &self.asking {
            Asking::Nothing => return None,
            Asking::Which => {
                let titles = self
                    .list
                    .catalogs
                    .iter()
                    .map(|catalog| catalog.title.as_str());
                Modal::picker("Remove Which Catalog?", titles).on_select(Msg::Remove)
            }
            Asking::Sure(_, question) => Modal::confirm(question.as_str(), ["Remove", "Keep"])
                .selected(1)
                .on_select(Msg::Answer),
        };
        Some(dialog.on_dismiss(Msg::Dismiss).scrim(Scrim::Dim))
    }

    /// The line under the list: what went wrong last, else what to do;
    /// none on the empty screen, which says it itself.
    fn line(&self) -> Option<&'static str> {
        match self.notice {
            Some(notice) => Some(notice),
            None if self.list.catalogs.is_empty() => None,
            None if self.list.damaged => {
                Some("The saved list is damaged: this is the built-in one.")
            }
            None => Some("Choose a catalog to browse it."),
        }
    }

    fn add(&mut self) {
        let Some(typed) = net::ask("Catalog Address") else {
            return;
        };
        self.notice = match catalogs::from_input(&typed) {
            Err(error) => Some(words::problem(error).reason),
            Ok(catalog) => {
                if catalogs::add(&mut self.list.catalogs, catalog) {
                    self.save()
                } else {
                    Some("The list is full: remove a catalog first.")
                }
            }
        };
    }

    fn remove(&mut self, index: usize) {
        if catalogs::remove(&mut self.list.catalogs, index) {
            self.notice = self.save();
        }
    }

    /// Saves the list; what to say when it could not be saved.
    fn save(&mut self) -> Option<&'static str> {
        self.count = count(&self.list);
        match net::save_catalogs(&self.list) {
            Ok(()) => None,
            Err(Error::Malformed) => Some("The saved list is damaged, so changes are not kept."),
            Err(error) => Some(words::problem(error).reason),
        }
    }
}

/// "1 catalog", "2 catalogs".
fn count(list: &List) -> String {
    match list.catalogs.len() {
        1 => String::from("1 catalog"),
        many => join!(many, " catalogs"),
    }
}

impl Screen for Catalogs {
    type Message = Msg;

    fn title(&self) -> Option<&'static str> {
        Some("Catalogs")
    }

    fn body(&self) -> impl Element<Msg> {
        let screen = NavigationScreen::new(self.content())
            .detail(self.count.as_str())
            .toolbar(self.actions())
            .cover(self.dialog());
        match self.line() {
            Some(line) => screen.hint(line),
            None => screen,
        }
    }

    fn update(&mut self, message: Msg) {
        match message {
            Msg::OpenCatalog(index) => {
                if let Some(catalog) = self.list.catalogs.get(index) {
                    feed::open(&self.session, &catalog.title, &catalog.url);
                }
            }
            Msg::AddCatalog => self.add(),
            Msg::RemoveCatalog => self.asking = Asking::Which,
            Msg::Remove(index) => {
                self.asking = match self.list.catalogs.get(index) {
                    Some(catalog) => {
                        Asking::Sure(index, join!("Remove ", catalog.title.as_str(), "?"))
                    }
                    None => Asking::Nothing,
                };
            }
            Msg::Answer(answer) => {
                if let (0, Asking::Sure(index, _)) = (answer, &self.asking) {
                    let index = *index;
                    self.remove(index);
                }
                self.asking = Asking::Nothing;
            }
            Msg::Dismiss => self.asking = Asking::Nothing,
            _ => {}
        }
    }

    /// A catalog's pages cover the list: let go of it while the reader
    /// browses (up to 5.5 KB), unless a change could not be saved and the
    /// list on the card is not the one shown.
    fn on_cover(&mut self) {
        if self.notice.is_none() {
            self.list.catalogs = Vec::new();
        }
    }

    /// Shows again: read the list again, when it was let go.
    fn on_uncover(&mut self) {
        if self.notice.is_none() {
            self.list = net::load_catalogs();
        }
    }
}
