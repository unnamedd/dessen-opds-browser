//! The saved catalogs: a JSON file in the app's folder,
//! `[{"title": "...", "url": "...", "username": "...", "password_obf": "..."}, ...]`,
//! read with the same parser as a feed. The sign-in pair is written only
//! when it is set, so a list without one reads as the two-member entries
//! saved before it existed. Without the file the app offers the built-in
//! list.
//!
//! The password is hidden with the reader's key ([`hidden`]: obfuscation,
//! not encryption), never written as typed; without a key it is not
//! written at all. A `"password"` saved as typed, before it was hidden, is
//! still read, and [`List::plain`] asks for the list to be saved again.
//!
//! A file that cannot be read as a list is kept as it is: the app shows the
//! built-in list and saves nothing over the user's catalogs
//! ([`List::file`]). Bounded: [`CATALOGS_MAX`] catalogs of [`URL_MAX`],
//! [`TITLE_MAX`] and twice [`ACCOUNT_MAX`] bytes, about 7.5 KB of heap at
//! most.

use alloc::string::String;
use alloc::vec::Vec;

use crate::Error;
use crate::json::{Key, Kind, Reader, Source};
use crate::{text, url};

pub mod hidden;

pub use hidden::DeviceKey;

/// The most catalogs kept.
pub const CATALOGS_MAX: usize = 16;
/// The longest catalog title kept, in bytes.
pub const TITLE_MAX: usize = 64;
/// The longest catalog URL, in bytes: a longer one is refused, not cut.
pub const URL_MAX: usize = 256;
/// The longest user name or password kept, in bytes.
pub const ACCOUNT_MAX: usize = 64;

/// What the app offers before anything is added.
pub const BUILT_IN: &[(&str, &str)] =
    &[("OPDS Test Catalog", "https://test.opds.io/2.0/home.json")];

#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Catalog {
    pub title: String,
    pub url: String,
    /// The user name to sign in with; empty when none is set.
    pub username: String,
    /// The password to sign in with, as typed (in memory; the file hides
    /// it); empty when none is set.
    pub password: String,
}

/// The built-in list.
pub fn built_in() -> Vec<Catalog> {
    BUILT_IN
        .iter()
        .map(|&(title, address)| Catalog {
            title: String::from(title),
            url: String::from(address),
            ..Catalog::default()
        })
        .collect()
}

/// The catalog list the app shows, and whether it may be saved.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct List {
    pub catalogs: Vec<Catalog>,
    /// The saved file could not be read as a list: it is kept, and nothing
    /// is saved over it.
    pub damaged: bool,
    /// The file kept a password as typed: save the list to hide it.
    pub plain: bool,
}

impl List {
    /// The list from the saved file: the built-in list when there is none
    /// (or it cannot be read from the card), and when it is damaged. A
    /// password hidden with another key than `key` reads as none.
    pub fn load<S: Source>(reader: &mut Reader<S>, key: Option<&DeviceKey>) -> List {
        // No file (the card answers an error, read as nothing) or an empty
        // one: nothing to keep.
        let missing = reader.at_end();
        match read(reader, key) {
            Some((catalogs, plain)) => List {
                catalogs,
                damaged: false,
                plain,
            },
            None => List {
                catalogs: built_in(),
                damaged: !missing,
                plain: false,
            },
        }
    }

    /// The file to save, its passwords hidden with `key`; None when the
    /// saved one is damaged (keep it).
    pub fn file(&self, key: Option<&DeviceKey>) -> Option<String> {
        (!self.damaged).then(|| write(&self.catalogs, key))
    }
}

/// The catalogs in a saved file, and whether one kept its password as
/// typed; None when it is not one (missing, or broken). An entry without a
/// web URL, or with a URL longer than [`URL_MAX`], is skipped, and so is any
/// past [`CATALOGS_MAX`]; one without a title is titled with its host. A
/// hidden password `key` cannot reveal reads as none.
pub fn read<S: Source>(
    reader: &mut Reader<S>,
    key: Option<&DeviceKey>,
) -> Option<(Vec<Catalog>, bool)> {
    if reader.kind() != Kind::Array {
        reader.skip();
        return None;
    }
    reader.array();
    let mut catalogs = Vec::with_capacity(CATALOGS_MAX);
    let (mut name, mut plain) = (Key::new(), false);
    while reader.next_item() {
        let mut catalog = Catalog::default();
        let mut whole = false;
        if reader.object() {
            while reader.next_key(&mut name) {
                let members = ["title", "url", "username", "password", "password_obf"];
                let (text, most) = match name.find(&members) {
                    Some(0) => (&mut catalog.title, TITLE_MAX),
                    Some(1) => {
                        whole = reader.text(&mut catalog.url, URL_MAX);
                        continue;
                    }
                    Some(2) => (&mut catalog.username, ACCOUNT_MAX),
                    Some(3) => {
                        plain = true;
                        (&mut catalog.password, ACCOUNT_MAX)
                    }
                    Some(_) => {
                        // The hidden check and password, in hex.
                        catalog.password.clear();
                        reader.text(&mut catalog.password, 2 * (ACCOUNT_MAX + 4));
                        let revealed =
                            key.and_then(|key| hidden::reveal(&catalog.password, key, ACCOUNT_MAX));
                        catalog.password = revealed.unwrap_or_default();
                        continue;
                    }
                    None => {
                        reader.skip();
                        continue;
                    }
                };
                reader.text(text, most);
            }
        }
        if whole && url::is_web(&catalog.url) && catalogs.len() < CATALOGS_MAX {
            if catalog.title.is_empty() {
                catalog.title.push_str(url::host(&catalog.url));
            }
            catalogs.push(catalog);
        }
    }
    (!reader.failed()).then_some((catalogs, plain))
}

/// The file for `catalogs`: a sign-in member only when it is set, the
/// password hidden with `key`, and left out without one.
pub fn write(catalogs: &[Catalog], key: Option<&DeviceKey>) -> String {
    let mut out = String::from("[");
    for (index, catalog) in catalogs.iter().enumerate() {
        out.push_str(if index == 0 { "\n" } else { ",\n" });
        let password = match key {
            Some(key) if !catalog.password.is_empty() => hidden::hide(&catalog.password, key),
            _ => String::new(),
        };
        let members = [
            ("{\"title\": ", &catalog.title),
            (", \"url\": ", &catalog.url),
            (", \"username\": ", &catalog.username),
            (", \"password_obf\": ", &password),
        ];
        for (at, (name, value)) in members.into_iter().enumerate() {
            if at < 2 || !value.is_empty() {
                out.push_str(name);
                push_json(&mut out, value);
            }
        }
        out.push('}');
    }
    out.push_str("\n]\n");
    out
}

/// `text` as a JSON string: quotes, backslashes and controls escaped.
fn push_json(out: &mut String, text: &str) {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    out.push('"');
    let mut start = 0;
    for (at, &byte) in text.as_bytes().iter().enumerate() {
        if byte == b'"' || byte == b'\\' || byte < 0x20 {
            // `at` is an ASCII byte, so a character boundary.
            out.push_str(text.get(start..at).unwrap_or(""));
            out.push('\\');
            if byte < 0x20 {
                out.push_str("u00");
                out.push(char::from(DIGITS[usize::from(byte >> 4)]));
                out.push(char::from(DIGITS[usize::from(byte & 15)]));
            } else {
                out.push(char::from(byte));
            }
            start = at + 1;
        }
    }
    out.push_str(text.get(start..).unwrap_or(""));
    out.push('"');
}

/// A catalog for what was typed: `https://` added when there is no scheme,
/// spaces and quotes encoded; titled with its host until its feed names it.
pub fn from_input(typed: &str) -> Result<Catalog, Error> {
    let typed = typed.trim_ascii();
    let address = if url::is_absolute(typed) {
        url::resolve(typed, "")
    } else {
        let mut with_scheme = String::from("https://");
        with_scheme.push_str(typed);
        url::resolve(&with_scheme, "")
    };
    if !url::is_web(&address) || address.len() > URL_MAX {
        return Err(Error::BadUrl);
    }
    Ok(Catalog {
        title: String::from(url::host(&address)),
        url: address,
        ..Catalog::default()
    })
}

/// Adds `catalog` at the end, or in the place of the one with its URL;
/// where it is now. None when the list is full.
pub fn add(catalogs: &mut Vec<Catalog>, catalog: Catalog) -> Option<usize> {
    if let Some(place) = catalogs.iter().position(|known| known.url == catalog.url) {
        catalogs[place] = catalog;
        return Some(place);
    }
    if catalogs.len() >= CATALOGS_MAX {
        return None;
    }
    catalogs.push(catalog);
    Some(catalogs.len() - 1)
}

/// The catalog an editor's fields make: `address` as [`from_input`] reads
/// it, titled `title` (trimmed, cut at [`TITLE_MAX`]), or with its host
/// when that is empty.
pub fn from_fields(title: &str, address: &str) -> Result<Catalog, Error> {
    let mut catalog = from_input(address)?;
    let title = title.trim_ascii();
    if !title.is_empty() {
        catalog.title = String::from(title);
        text::shorten(&mut catalog.title, TITLE_MAX);
    }
    Ok(catalog)
}

/// Puts `catalog` in the place of the one at `index` (an edit), or adds it
/// ([`add`]) when `index` is None; where it is now. Any other catalog with
/// its address goes, so no address is listed twice. None when the list is
/// full, or `index` is past its end.
pub fn put(catalogs: &mut Vec<Catalog>, index: Option<usize>, catalog: Catalog) -> Option<usize> {
    let Some(index) = index else {
        return add(catalogs, catalog);
    };
    if index >= catalogs.len() {
        return None;
    }
    let (mut at, mut place) = (0, index);
    catalogs.retain(|known| {
        let this = at;
        at += 1;
        let kept = this == index || known.url != catalog.url;
        if !kept && this < index {
            place -= 1;
        }
        kept
    });
    let slot = catalogs.get_mut(place)?;
    *slot = catalog;
    Some(place)
}

/// Removes the catalog at `index`; false when there is none.
pub fn remove(catalogs: &mut Vec<Catalog>, index: usize) -> bool {
    let before = catalogs.len();
    let mut at = 0;
    catalogs.retain(|_| {
        at += 1;
        at - 1 != index
    });
    catalogs.len() < before
}

#[cfg(test)]
mod tests;
