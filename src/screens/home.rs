//! The root screen: the saved servers. A row opens its catalog, and a long
//! press on it shows its options (Open, Edit, Delete); the bar's "+" adds
//! one, and with none saved, Add Server is offered in the middle of the
//! screen instead.

use alloc::string::String;
use alloc::vec::Vec;
use core::mem;

use opds::catalogs::List;
use opds::{http, url};
use opds_browser::net;
use opds_browser::session::Session;
use xpui::prelude::*;
use xpui::{
    BarButton, ButtonStyle, CONTROL_SPACING, ContentUnavailable, LazyVStack, Modal,
    NavigationScreen, Scrim, ScrollView, present,
};
use xpui_chrome::glyph;

use super::editor::{self, Editor};
use super::{Msg, feed};
use crate::components::ServerRow;

/// The saved catalogs: one opens its first page.
pub struct Home {
    session: &'static Session,
    list: List,
    /// The dialog up, if any, and the question it asks when it is the
    /// one before a delete.
    asking: Asking,
    question: String,
}

/// A dialog of the list, about the server at its index.
#[derive(Clone, Copy)]
enum Asking {
    None,
    /// Its options: Open, Edit, Delete.
    Options(u16),
    /// "Delete it?"
    Delete(u16),
}

/// A server's options, in the order [`Home::chose`] reads them.
const OPTIONS: [&str; 3] = ["Open", "Edit", "Delete"];

impl Home {
    /// The screen over the catalogs saved on the card.
    pub fn new(session: &'static Session) -> Home {
        Home {
            session,
            list: net::load_catalogs(),
            asking: Asking::None,
            question: String::new(),
        }
    }

    fn content(&self) -> impl View<Msg> + use<'_> {
        let catalogs = &self.list.catalogs;
        if catalogs.is_empty() {
            let add = Button::new("Add Server", Msg::AddCatalog).style(ButtonStyle::Prominent);
            let empty = ContentUnavailable::new(
                "No Servers",
                "Add a server by its web address to browse it.",
            );
            return Either::First(empty.action(add));
        }
        // Built only while in sight: the list holds the rows on screen.
        let rows = ForEach::new(0..catalogs.len(), move |index| {
            let catalog = &catalogs[index];
            ServerRow {
                title: &catalog.title,
                host: url::host(&catalog.url),
                index,
            }
        });
        Either::Second(ScrollView::new(LazyVStack::new(CONTROL_SPACING, rows)))
    }

    /// Add Server, in the bar while there are servers (with none, the
    /// screen offers it itself).
    fn actions(&self) -> [BarButton<'static, Msg>; 1] {
        let shown = !self.list.catalogs.is_empty();
        [BarButton::new(glyph::add, "Add Server", Msg::AddCatalog).shown(shown)]
    }

    /// The line under the list: what to do; none when there is no list,
    /// as the empty screen says it itself.
    fn line(&self) -> Option<&'static str> {
        if self.list.catalogs.is_empty() {
            None
        } else if self.list.damaged {
            Some("The saved list is damaged: this is the built-in one.")
        } else {
            // A finger or Confirm, held on a server.
            Some("Hold a server for its options.")
        }
    }

    /// The name of the server at `index`, as its row shows it.
    fn title(&self, index: u16) -> &str {
        self.list
            .catalogs
            .get(usize::from(index))
            .map_or("", |catalog| catalog.title.as_str())
    }

    /// The dialog up, over the list: a server's options, titled with its
    /// name, or "Delete it?".
    fn dialog(&self) -> Option<Modal<'_, Msg>> {
        match self.asking {
            Asking::None => None,
            Asking::Options(index) => Some(
                Modal::new(self.title(index), OPTIONS)
                    .on_select(Msg::Answer)
                    .on_dismiss(Msg::Dismiss)
                    .scrim(Scrim::Dim),
            ),
            Asking::Delete(_) => Some(editor::deleting(&self.question)),
        }
    }

    /// The choice made in the dialog up.
    fn chose(&mut self, choice: usize) {
        self.question = String::new();
        match mem::replace(&mut self.asking, Asking::None) {
            Asking::Options(index) => match choice {
                0 => self.open(usize::from(index)),
                1 => {
                    if let Some(catalog) = self.list.catalogs.get(usize::from(index)) {
                        present(Editor::edit(usize::from(index), catalog));
                    }
                }
                _ => {
                    self.question = editor::question(self.title(index));
                    self.asking = Asking::Delete(index);
                }
            },
            // A failure leaves the list as it is on the card, which is
            // read again.
            Asking::Delete(index) if choice == 0 => {
                let _ = editor::delete(usize::from(index));
                self.list = net::load_catalogs();
            }
            _ => {}
        }
    }

    /// Opens the catalog at `index`, signed in as it says, after letting go
    /// of the list (up to
    /// 7.5 KB at the caps), so its first page is read into the room the
    /// list held. The list is read again when the screen shows again.
    #[inline(never)]
    fn open(&mut self, index: usize) {
        let Some(catalog) = self.list.catalogs.get_mut(index) else {
            return;
        };
        self.session.browse(index, catalog);
        let title = mem::take(&mut catalog.title);
        let address = mem::take(&mut catalog.url);
        self.list.catalogs = Vec::new();
        // Stopped (Back while the server is silent), nothing covers the
        // list: it is read again, as when a screen over it goes.
        if !feed::open(self.session, &title, (&address, http::FEED_ACCEPT)) {
            self.list = net::load_catalogs();
        }
    }
}

impl Screen for Home {
    type Message = Msg;

    fn title(&self) -> Option<&'static str> {
        Some("Servers")
    }

    fn body(&self) -> impl View<Msg> {
        let screen = NavigationScreen::new(self.content())
            .toolbar(self.actions())
            .cover(self.dialog());
        match self.line() {
            Some(line) => screen.hint(line),
            None => screen,
        }
    }

    fn update(&mut self, message: Msg) {
        match message {
            Msg::OpenCatalog(index) => self.open(index),
            Msg::AddCatalog => {
                present(Editor::add());
            }
            Msg::ServerOptions(index) => {
                self.asking = u16::try_from(index).map_or(Asking::None, Asking::Options);
            }
            Msg::Answer(choice) => self.chose(choice),
            Msg::Dismiss => {
                self.asking = Asking::None;
                self.question = String::new();
            }
            _ => {}
        }
    }

    /// A catalog's pages, or Add or Edit Server, cover the list: let go of
    /// it while they are open ([`Home::open`] let go of it already).
    fn on_cover(&mut self) {
        self.list.catalogs = Vec::new();
    }

    /// Shows again: read the list again, as Add or Edit Server may have
    /// saved it.
    fn on_uncover(&mut self) {
        self.list = net::load_catalogs();
    }
}
