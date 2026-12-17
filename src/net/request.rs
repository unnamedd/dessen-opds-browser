//! How a request leaves the app: a GET saved to the card, signed only on
//! its catalog's origin, and why it failed.

use opds::{Error, code, http, url};
use xpui_dessen::http::Request;

use super::SignIn;

/// The one place a request leaves the app: `address` saved into the file
/// at `path` on the card with dessen's [`Request::save_to`], which blocks
/// until it ends (put the popup up first), with the `accept` header (its
/// value, or none). Signed with `sign_in` only when `address` is on its
/// catalog's origin, never to another host (metadata.dev). XPUI's network
/// sign shows in the bar while it runs. Back and Home stop it:
/// [`Error::Cancelled`], and no file is kept.
pub(super) fn request(
    address: &str,
    path: &[u8],
    sign_in: Option<&SignIn>,
    accept: &str,
) -> Result<(), Error> {
    let sign_in = sign_in.filter(|sign_in| url::same_origin(&sign_in.catalog, address));
    let mut request = Request::get(address);
    if !accept.is_empty() {
        request = request.header("Accept", accept);
    }
    if let Some(sign_in) = sign_in {
        request = request.header("Authorization", &sign_in.value);
    }
    xpui::host::set_network_activity(true);
    let saved = request.save_to(path);
    xpui::host::set_network_activity(false);
    saved
        .map(drop)
        .map_err(|error| http::failed(code_of(error), sign_in.is_some()))
}

/// The `DSN_ERR_*` code dessen's `error` stands for, which `opds` reads.
fn code_of(error: xpui_dessen::Error) -> i32 {
    use xpui_dessen::Error as Failed;
    match error {
        Failed::Invalid => code::INVALID,
        Failed::TooBig => code::TOO_BIG,
        Failed::Unavailable => code::UNAVAILABLE,
        Failed::Denied => code::DENIED,
        Failed::Cancelled => code::CANCELLED,
        Failed::Io | Failed::Format | Failed::Other(_) => code::IO,
    }
}
