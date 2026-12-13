use xpui::prelude::*;
use xpui::{Font, InputMask};

use crate::screens::Msg;

/// A saved server in the list: its name and host. A tap, or Confirm, opens
/// it; a long press, or Confirm held, shows its options (Open, Edit,
/// Delete), as CrossPoint's file list does. One stop for the keys.
pub struct ServerRow<'a> {
    pub title: &'a str,
    pub host: &'a str,
    /// Its place in the saved list.
    pub index: usize,
}

impl View<Msg> for ServerRow<'_> {
    fn body(self) -> impl View<Msg> {
        let words = vstack![2;
            Text::new(self.title).line_limit(1),
            Text::new(self.host).font(Font::ui_small()),
        ];
        // The long press is its own region round the row, which answers
        // nothing else: no tap, and no stop for the keys. Confirm held on
        // the row reaches it too.
        hstack![0; words, Spacer::new()]
            .padding(4)
            .on_tap(Msg::OpenCatalog(self.index))
            .focus_ring()
            .on_long_press(Msg::ServerOptions(self.index))
            .accepting(InputMask::LONG_PRESS)
    }
}
