//! A publication's subjects: their names, kept in one string with a newline
//! between two, and where each one's link is.

use alloc::string::String;
use alloc::vec::Vec;

use super::{SUBJECTS_COUNT_MAX, SUBJECTS_MAX};

/// A publication's subjects' names, one at a time: [`super::Publication::subjects`].
///
/// A scan for the newline rather than `str::split`, whose searcher is several
/// times the size on the device.
#[derive(Clone, Debug)]
pub struct Subjects<'a>(pub(super) &'a str);

impl<'a> Iterator for Subjects<'a> {
    type Item = &'a str;

    fn next(&mut self) -> Option<&'a str> {
        if self.0.is_empty() {
            return None;
        }
        let end = self.0.bytes().position(|byte| byte == b'\n');
        let (name, rest) = match end {
            // A newline is one byte, so both sides are on boundaries.
            Some(end) => (self.0.get(..end)?, self.0.get(end + 1..)?),
            None => (self.0, ""),
        };
        self.0 = rest;
        Some(name)
    }
}

/// Keeps `name`, and where its link's href is (`link`, 0 for none), when
/// the caps leave room. A name that would pass a cap is left out, and those
/// after it are still tried.
pub(super) fn keep(subjects: &mut String, links: &mut Vec<u32>, name: &str, link: u32) {
    let separator = usize::from(!subjects.is_empty());
    if subjects.len() + separator + name.len() <= SUBJECTS_MAX && links.len() < SUBJECTS_COUNT_MAX {
        if separator == 1 {
            subjects.push('\n');
        }
        subjects.push_str(name);
        links.push(link);
    }
}
