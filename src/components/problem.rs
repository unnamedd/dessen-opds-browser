use opds::Error;
use opds::words;
use xpui::prelude::*;
use xpui::{ButtonStyle, ContentUnavailable};

use crate::screens::Msg;

/// Why something could not be shown, and the next step: Retry when trying
/// again can help, or Edit Server when the server wants a user name and
/// password (on a catalog's page).
pub struct Problem {
    pub error: Error,
    /// The page is a catalog's, whose server can be edited.
    pub catalog: bool,
}

impl View<Msg> for Problem {
    fn body(self) -> impl View<Msg> {
        let said = words::problem(self.error);
        let shown = ContentUnavailable::new(said.title, said.reason);
        let action = if self.catalog && signs_in(self.error) {
            Some(("Edit Server", Msg::SignIn))
        } else {
            said.retry.then_some(("Retry", Msg::Retry))
        };
        match action {
            Some((title, message)) => {
                shown.action(Button::new(title, message).style(ButtonStyle::Prominent))
            }
            None => shown,
        }
    }
}

/// Whether `error` is put right by the server's user name and password.
pub fn signs_in(error: Error) -> bool {
    matches!(error, Error::NeedsSignIn | Error::WrongSignIn)
}
