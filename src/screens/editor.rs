//! Add Server and Edit Server, pushed: a server's name, address, user name
//! and password, each typed with the firmware's keyboard and saved as soon
//! as it is typed; there is no Save. A new server is saved once it has an
//! address: Back before then, with fields typed, asks before it drops them.
//! A server is deleted from the list's options, not here.

use alloc::string::String;
use core::mem;

use opds::catalogs::{self, ACCOUNT_MAX, Catalog};
use opds::{Error, url, words};
use opds_browser::net;
use xpui::prelude::*;
use xpui::{Key, List, ListRow, Modal, NavigationScreen, Scrim, join};

use super::Msg;

/// The fields, in order: each one's name, which is also the keyboard's
/// prompt.
const FIELDS: [&str; 4] = ["Server Name", "Server URL", "Username", "Password"];
/// What an empty field's row says, as CrossPoint's settings do.
const NOT_SET: &str = "Not Set";
/// Where each field is in [`FIELDS`] and in [`Editor::fields`].
const ADDRESS: usize = 1;
const USERNAME: usize = 2;
const PASSWORD: usize = 3;
/// A password, as its row shows it (as CrossPoint's does): never its
/// letters, nor how many.
const MASK: &str = "******";

/// A server (an OPDS catalog) being added or changed: each field is saved
/// as it is typed.
pub struct Editor {
    /// Where the server is in the saved list: None until a new one has an
    /// address, and is saved.
    index: Option<usize>,
    /// Opened on a saved server: Edit Server, else Add Server.
    existing: bool,
    /// What each field holds, as [`FIELDS`] orders them; the address as it
    /// is saved, checked and made whole as it is typed.
    fields: [String; 4],
    /// What the last step did, when it did not do what was asked.
    notice: Option<&'static str>,
    /// "Discard This Server?" is up.
    asking: bool,
}

impl Editor {
    /// Add Server: nothing typed yet.
    pub fn add() -> Editor {
        Editor {
            index: None,
            existing: false,
            fields: Default::default(),
            notice: None,
            asking: false,
        }
    }

    /// Edit Server, for `catalog`, at `index` in the saved list.
    pub fn edit(index: usize, catalog: &Catalog) -> Editor {
        let Catalog {
            title,
            url,
            username,
            password,
        } = catalog.clone();
        Editor {
            index: Some(index),
            existing: true,
            fields: [title, url, username, password],
            notice: None,
            asking: false,
        }
    }

    /// The four fields, each a row with its name on the left and what it
    /// holds on the right, as CrossPoint's settings, that asks for its
    /// text.
    fn content(&self) -> List<'_, Msg> {
        let rows = FIELDS.iter().enumerate().map(|(field, &name)| {
            ListRow::new(name)
                .value(self.shown(field))
                .on_tap(Msg::Type(field))
        });
        List::new().extend(rows)
    }

    /// What the row of `field` says: what it holds, a password masked, or
    /// Not Set.
    ///
    /// The address shows as its host, as the list does: the theme gives a
    /// value all the room it asks for, so a whole URL would cut the row's
    /// name to "…".
    fn shown(&self, field: usize) -> &str {
        match self.fields[field].as_str() {
            "" => NOT_SET,
            _ if field == PASSWORD => MASK,
            address if field == ADDRESS => url::host(address),
            text => text,
        }
    }

    /// The line under the fields: what went wrong last, else what to do.
    fn line(&self) -> &'static str {
        match self.notice {
            Some(notice) => notice,
            None if self.fields[ADDRESS].is_empty() => "Type its Server URL to save the server.",
            None => "Saved as typed: choose a field to change it.",
        }
    }

    /// Asks for `field`'s text with the firmware's keyboard, which starts
    /// from its value (the password's never: the keyboard would show it),
    /// and saves it. Typing nothing empties the field, but for the address,
    /// which a server cannot be without. What cannot be saved is not kept.
    fn type_field(&mut self, field: usize) {
        let Some(&name) = FIELDS.get(field) else {
            return;
        };
        let initial = if field == PASSWORD {
            ""
        } else {
            self.fields[field].as_str()
        };
        let Some(typed) = net::ask(name, initial) else {
            return;
        };
        let typed = match field {
            ADDRESS if typed.is_empty() => return,
            ADDRESS => match catalogs::from_input(&typed) {
                Ok(catalog) => catalog.url,
                Err(error) => {
                    self.notice = Some(words::problem(error).reason);
                    return;
                }
            },
            USERNAME | PASSWORD if typed.len() > ACCOUNT_MAX => {
                self.notice = Some("That is too long: at most 64 characters.");
                return;
            }
            _ => typed,
        };
        let before = mem::replace(&mut self.fields[field], typed);
        self.notice = self.save().err();
        if self.notice.is_some() {
            self.fields[field] = before;
        }
    }

    /// Saves the server into the list on the card, once it has an address:
    /// a new one is added, and from then on changed in its place. Else why
    /// it could not be.
    fn save(&mut self) -> Result<(), &'static str> {
        if self.fields[ADDRESS].is_empty() {
            return Ok(());
        }
        let [name, address, username, password] = &self.fields;
        let mut catalog = catalogs::from_fields(name, address).map_err(reason)?;
        catalog.username.clone_from(username);
        catalog.password.clone_from(password);
        let mut list = net::load_catalogs();
        let index = catalogs::put(&mut list.catalogs, self.index, catalog)
            .ok_or("The list is full: delete a server first.")?;
        net::save_catalogs(&list).map_err(reason)?;
        self.index = Some(index);
        Ok(())
    }
}

/// Deletes the server at `index` from the list on the card; else why it
/// could not be.
pub fn delete(index: usize) -> Result<(), &'static str> {
    let mut list = net::load_catalogs();
    if catalogs::remove(&mut list.catalogs, index) {
        net::save_catalogs(&list).map_err(reason)?;
    }
    Ok(())
}

/// "Delete Paged Catalog?", the question before the server `title` is
/// deleted: made once, as the list's options ask it, not on every frame.
pub fn question(title: &str) -> String {
    join!("Delete ", title, "?")
}

/// The [`question`], Delete or Keep, Keep selected.
pub fn deleting(question: &str) -> Modal<'_, Msg> {
    Modal::confirm(question, ["Delete", "Keep"])
        .selected(1)
        .on_select(Msg::Answer)
        .on_dismiss(Msg::Dismiss)
        .scrim(Scrim::Dim)
}

/// Why the list could not be changed.
fn reason(error: Error) -> &'static str {
    match error {
        Error::Malformed => "The saved list is damaged, so changes are not kept.",
        error => words::problem(error).reason,
    }
}

impl Screen for Editor {
    type Message = Msg;

    fn title(&self) -> Option<&'static str> {
        Some(if self.existing {
            "Edit Server"
        } else {
            "Add Server"
        })
    }

    fn body(&self) -> impl View<Msg> {
        let discard = self.asking.then(|| {
            Modal::confirm("Discard This Server?", ["Discard", "Keep Editing"])
                .selected(1)
                .on_select(Msg::Answer)
                .on_dismiss(Msg::Dismiss)
                .scrim(Scrim::Dim)
        });
        NavigationScreen::new(self.content())
            .hint(self.line())
            .cover(discard)
    }

    /// Back, the key or the bar's arrow, on a new server with fields typed
    /// and no address, which is all that is not saved yet: ask first.
    fn on_key(&self, key: Key) -> Option<Msg> {
        let unsaved = self.index.is_none() && self.fields.iter().any(|field| !field.is_empty());
        (key == Key::Back && unsaved && !self.asking).then_some(Msg::Leave)
    }

    fn update(&mut self, message: Msg) {
        match message {
            Msg::Type(field) => self.type_field(field),
            Msg::Leave => self.asking = true,
            Msg::Answer(0) => xpui::dismiss(),
            Msg::Answer(_) | Msg::Dismiss => self.asking = false,
            _ => {}
        }
    }
}
