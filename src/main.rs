//! OPDS Browser: browse OPDS 2 catalogs, see a book's details and download
//! it to the card.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

extern crate alloc;

mod components;
mod screens;

use alloc::rc::Rc;

use opds_browser::session::Session;
use xpui::App;

// Heap and stack for the VM: the screen tests' test build (the `inspect`
// feature, in the same heap and stack) at its peak plus 10 %, as `dsn check`
// asks. The release build's worst walk is `caps` (every cap at once): heap
// 16,992 B, stack 4,036 B (`dsn test --peaks`; NOTES.md, "Memory").
dessen::heap!(21248);
dessen::stack!(5056);

fn app() -> App {
    App::new(screens::Catalogs::new(Rc::new(Session::new())))
}

xpui_dessen::main!(app);
