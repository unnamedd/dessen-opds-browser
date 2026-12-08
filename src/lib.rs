//! The app's side of the data layer: [`net`], the one door from the `opds`
//! crate to the device, and [`session`], the catalog being browsed. The
//! screens (in the binary) call them; no xpui here.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod net;
pub mod session;
