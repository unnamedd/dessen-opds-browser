//! OPDS Browser: browse OPDS 2 catalogs, see a book's details and download
//! it to the card.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

extern crate alloc;

mod components;
mod screens;

use alloc::boxed::Box;

use opds_browser::session::Session;
use xpui::{App, LoadingView};

// Heap and stack for the VM: the larger of the release and test builds'
// peaks (the `inspect` feature runs in the same heap and stack) plus at
// least the 10 % `dsn check` asks. The worst walks (2026-12-17, rv32im,
// `dsn test --peaks`): `caps` for the heap, 8,864 B; `caps` for the
// stack, 2,924 B, at More Info; a cover drawn from the card through
// dessen's bounded cache stays under it (NOTES.md, "Covers in a bounded
// cache").
xpui_dessen::heap!(10416);
xpui_dessen::stack!(3456);

fn app() -> App {
    // One session for the app's whole run, shared by every screen: leaked
    // rather than counted, so no screen carries a count or its drop. Made
    // before the splash, so it sits under it in the heap rather than in the
    // hole the splash leaves. The app's name on the panel first (XPUI's
    // splash), while Home reads the saved servers from the card.
    let session = Box::leak(Box::new(Session::new()));
    App::splash(LoadingView::new("OPDS Browser"), move || {
        screens::Home::new(session)
    })
}

xpui_dessen::main!(app);
