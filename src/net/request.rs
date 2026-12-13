//! How a request leaves the app: its text, signed only on its catalog's
//! origin, and why it failed, from the head the board kept.

use alloc::string::String;

use opds::{Error, http, url};
use xpui::join;
use xpui_dessen::system;

use super::SignIn;

/// The one place a request leaves the app: `address` fetched into the
/// file at `path` on the card, with the `accept` line (an `Accept:` header,
/// or none). Every request goes through `dsn_http_request_to_sd`, which
/// keeps the answer's head: a failure says why from its status. Signed as
/// [`text`] signs it.
pub(super) fn request(
    address: &str,
    path: &[u8],
    sign_in: Option<&SignIn>,
    accept: &str,
) -> Result<(), Error> {
    let (text, signed) = text(address, sign_in, accept);
    match system::dsn_http_request_to_sd(text.as_bytes(), &[], path) {
        0.. => Ok(()),
        failure => Err(failed(failure, signed)),
    }
}

/// A GET of `address` with the `accept` line (or none), and whether it
/// went signed: with `sign_in` only when `address` is on its catalog's
/// origin, never to another host (metadata.dev, a cover's server).
pub(super) fn text(address: &str, sign_in: Option<&SignIn>, accept: &str) -> (String, bool) {
    let sign_in = sign_in.filter(|sign_in| url::same_origin(&sign_in.catalog, address));
    let signature = sign_in.map_or("", |sign_in| sign_in.line.as_str());
    let mut text = join!("GET ", address, "\r\n");
    for line in [accept, signature] {
        if !line.is_empty() {
            text.push_str(line);
            text.push_str("\r\n");
        }
    }
    (text, sign_in.is_some())
}

/// Why the last request failed, from its code and the answer's status:
/// the head's first line is all it reads (a longer one is not written at
/// all). Out of line: the buffer stays off the frames of the screens'
/// calls.
#[inline(never)]
pub(super) fn failed(failure: i32, sent: bool) -> Error {
    let mut head = [0; 8];
    let length = usize::try_from(system::dsn_http_response_head(&mut head)).unwrap_or(0);
    http::failed(head.get(..length).unwrap_or(&[]), failure, sent)
}
