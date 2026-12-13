//! Names given as a string, an object or an array (contributors,
//! publishers, subjects), and where an object's first link is.

use alloc::string::String;

use super::{HREF, LINK, localized};
use crate::json::{Key, Kind, Reader, Source};

/// The members of a name's object read: its name and its links.
const NAMED: [&str; 2] = ["name", "links"];

/// Where the href of the first link that has one is in the document, in a
/// list of links; 0 when none has. Apart, so a name with no links never
/// has its key on the stack.
#[inline(never)]
fn first_href<S: Source>(reader: &mut Reader<S>) -> u32 {
    let mut at = 0;
    if reader.array() {
        while reader.next_item() {
            if at != 0 {
                reader.skip();
            } else if reader.object() {
                let mut key = Key::new();
                while reader.next_key(&mut key) {
                    if at == 0 && key.find(&LINK) == Some(HREF) && reader.kind() == Kind::String {
                        at = reader.offset();
                    }
                    reader.skip();
                }
            }
        }
    }
    at
}

/// Calls `each` with every name of a value that is a string, an object
/// with a `name` (a language map or a string), or an array of either: how
/// contributors, publishers and subjects are given. With each name, where
/// the href of an object's first link is in the document, or 0.
pub fn names<S: Source>(
    reader: &mut Reader<S>,
    locale: &str,
    max: usize,
    each: &mut dyn FnMut(&str, u32),
) {
    let array = reader.kind() == Kind::Array;
    if array {
        reader.array();
    }
    let mut name = String::new();
    while !array || reader.next_item() {
        name.clear();
        let mut link = 0;
        if reader.kind() == Kind::Object && reader.object() {
            let mut key = Key::new();
            while reader.next_key(&mut key) {
                match key.find(&NAMED) {
                    Some(0) => {
                        localized(reader, &mut name, max, locale);
                    }
                    Some(1) if link == 0 => link = first_href(reader),
                    _ => reader.skip(),
                }
            }
        } else if reader.kind() == Kind::String {
            reader.text(&mut name, max);
        } else {
            reader.skip();
        }
        let trimmed = name.trim_ascii();
        if !trimmed.is_empty() {
            each(trimmed, link);
        }
        if !array {
            break;
        }
    }
}
