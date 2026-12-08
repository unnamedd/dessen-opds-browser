use opds::Error;
use opds::words;
use xpui::prelude::*;
use xpui::{ButtonStyle, ContentUnavailable};

use crate::screens::Msg;

/// Why something could not be shown, and Retry when trying again can help.
pub struct Problem {
    pub error: Error,
}

impl View for Problem {
    type Message = Msg;

    fn body(self) -> impl Element<Msg> {
        let said = words::problem(self.error);
        let shown = ContentUnavailable::new(said.title, said.reason);
        if said.retry {
            shown.action(PushButton::new("Retry", Msg::Retry).style(ButtonStyle::Prominent))
        } else {
            shown
        }
    }
}
