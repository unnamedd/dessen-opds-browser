//! Where a downloaded book goes, and whether what came is a book.
//!
//! The firmware's own OPDS browser (crosspoint-reader,
//! `OpdsBookBrowserActivity::downloadDestination`) saves to the folder in its
//! "OPDS download folder" setting, the card's root by default, as
//! `Author - Title.epub` (`opdsBookFilename`, its default format), with the
//! name made safe by `StringUtils::sanitizeFilename`. An app cannot read
//! that setting, so books go where the firmware's default puts them, named
//! the same way.
//!
//! A download never replaces a file: when the name is taken by a book, it
//! is that book ([`Target::Already`]); by anything else, the next free
//! `Name (2).epub` is used. The device stages a fetch in `<dest>.part` and
//! renames it only when complete, so a file under a book's name is whole.

use alloc::string::String;

use crate::Error;

/// The folder books are saved in ("" is the card's root).
pub const FOLDER: &str = "";
/// The longest name before the extension, as the firmware cuts it.
pub const NAME_MAX: usize = 100;

/// `Author - Title.epub` (or `Title.epub` without an author), made safe as
/// the firmware does: `/ \ : * ? " < > |` become `_`, ASCII control
/// characters go, leading spaces and dots go, trailing ones too, at most
/// [`NAME_MAX`] bytes cut at a character boundary, and "book" when nothing
/// is left.
pub fn file_name(author: &str, title: &str) -> String {
    let mut name = String::new();
    let separator = if author.is_empty() { "" } else { " - " };
    'parts: for part in [author, separator, title] {
        let bytes = part.as_bytes();
        let mut at = 0;
        while let Some(&byte) = bytes.get(at) {
            let length = match byte {
                0xF0.. => 4,
                0xE0.. => 3,
                0xC0.. => 2,
                _ => 1,
            };
            let safe = match byte {
                b' ' | b'.' if name.is_empty() => "",
                b'/' | b'\\' | b':' | b'*' | b'?' | b'"' | b'<' | b'>' | b'|' => "_",
                0..0x20 | 0x7F => "",
                _ => part.get(at..at + length).unwrap_or(""),
            };
            if name.len() + safe.len() > NAME_MAX {
                break 'parts;
            }
            name.push_str(safe);
            at += length;
        }
    }
    let kept = name
        .bytes()
        .rposition(|byte| byte != b' ' && byte != b'.')
        .map_or(0, |last| last + 1);
    name.truncate(kept);
    if name.is_empty() {
        name.push_str("book");
    }
    name.push_str(".epub");
    name
}

/// The most names tried for one book: `Name.epub`, `Name (2).epub` up to
/// `Name (9).epub`.
pub const COPIES_MAX: u8 = 9;

/// What is on the card at a path.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Existing {
    Nothing,
    /// An EPUB: an earlier download of the book.
    Book,
    /// A file that is not an EPUB.
    Other,
}

impl Existing {
    /// What a file is from its first bytes; None when there is no file.
    pub fn of(head: Option<&[u8]>) -> Existing {
        match head {
            None => Existing::Nothing,
            Some(head) if is_epub(head) => Existing::Book,
            Some(_) => Existing::Other,
        }
    }
}

/// Where a download goes.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Target {
    /// A free path: fetch the book there.
    Fetch(String),
    /// The book is on the card already, there: offer to open it.
    Already(String),
}

/// Where to download a book: the first of its names that is free, or the
/// one that holds it already. `existing` says what is at a path.
/// [`Error::Storage`] when every name is taken by other files.
pub fn target(
    author: &str,
    title: &str,
    existing: &mut dyn FnMut(&str) -> Existing,
) -> Result<Target, Error> {
    let name = file_name(author, title);
    let stem = name.strip_suffix(".epub").unwrap_or(&name);
    for copy in 1..=COPIES_MAX {
        let mut path = String::from(FOLDER);
        path.push('/');
        path.push_str(stem);
        if copy > 1 {
            path.push_str(" (");
            path.push(char::from(b'0' + copy));
            path.push(')');
        }
        path.push_str(".epub");
        match existing(&path) {
            Existing::Nothing => return Ok(Target::Fetch(path)),
            Existing::Book => return Ok(Target::Already(path)),
            Existing::Other => {}
        }
    }
    Err(Error::Storage)
}

/// Whether a file that starts with `head` is an EPUB (a ZIP container), as
/// the firmware checks before it keeps a download.
pub fn is_epub(head: &[u8]) -> bool {
    head.starts_with(b"PK\x03\x04")
}

/// Whether a file that starts with `head` is a picture a board draws: a
/// JPEG or a PNG. A cover that is not one (an error page, a WebP) shows
/// the placeholder from the first paint.
pub fn is_picture(head: &[u8]) -> bool {
    head.starts_with(b"\xFF\xD8\xFF") || head.starts_with(b"\x89PNG")
}

/// How far a download of `total` bytes is at `received`, in percent, for
/// a popup's bar: never past 100, and 0 with no size given. In 32 bits,
/// past 42 MB as well.
pub fn percent(received: u32, total: u32) -> u32 {
    if total == 0 {
        return 0;
    }
    let share = match received.checked_mul(100) {
        Some(scaled) => scaled / total,
        None => received / (total / 100).max(1),
    };
    share.min(100)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_download_goes_from_none_to_all_in_percent() {
        assert_eq!(percent(0, 0), 0, "no size: no share");
        assert_eq!(percent(40, 100), 40);
        assert_eq!(percent(1, 3), 33);
        assert_eq!(percent(19, 19), 100);
        assert_eq!(percent(20, 19), 100, "never past all of it");
        assert_eq!(percent(150_000_000, 300_000_000), 50, "past 42 MB");
    }

    #[test]
    fn only_a_jpeg_or_a_png_is_a_picture() {
        assert!(is_picture(b"\xFF\xD8\xFF\xE0rest"));
        assert!(is_picture(b"\x89PNG\r\n"));
        assert!(!is_picture(b"<html>"));
        assert!(!is_picture(b"RIFF....WEBP"));
        assert!(!is_picture(b"\xFF\xD8"));
    }

    fn target_on(card: &[(&str, Existing)]) -> Result<Target, Error> {
        target("Jules Verne", "Voyage", &mut |path| {
            card.iter()
                .find(|(known, _)| *known == path)
                .map_or(Existing::Nothing, |&(_, existing)| existing)
        })
    }

    #[test]
    fn a_download_never_replaces_a_file() {
        let first = "/Jules Verne - Voyage.epub";
        let second = "/Jules Verne - Voyage (2).epub";
        assert_eq!(target_on(&[]), Ok(Target::Fetch(first.into())));
        assert_eq!(
            target_on(&[(first, Existing::Book)]),
            Ok(Target::Already(first.into()))
        );
        assert_eq!(
            target_on(&[(first, Existing::Other)]),
            Ok(Target::Fetch(second.into()))
        );
        assert_eq!(
            target_on(&[(first, Existing::Other), (second, Existing::Book)]),
            Ok(Target::Already(second.into()))
        );
        let names: alloc::vec::Vec<String> = (1..=COPIES_MAX)
            .map(|copy| match copy {
                1 => first.into(),
                copy => alloc::format!("/Jules Verne - Voyage ({copy}).epub"),
            })
            .collect();
        let full: alloc::vec::Vec<(&str, Existing)> = names
            .iter()
            .map(|name| (name.as_str(), Existing::Other))
            .collect();
        assert_eq!(target_on(&full), Err(Error::Storage));
        assert_eq!(Existing::of(None), Existing::Nothing);
        assert_eq!(Existing::of(Some(b"PK\x03\x04")), Existing::Book);
        assert_eq!(Existing::of(Some(b"")), Existing::Other, "an empty file");
    }

    #[test]
    fn names_as_the_firmware_makes_them() {
        assert_eq!(
            file_name("Jules Verne", "Voyage au centre de la Terre"),
            "Jules Verne - Voyage au centre de la Terre.epub"
        );
        assert_eq!(file_name("", "Dune"), "Dune.epub");
        assert_eq!(
            file_name("A/B", "What? \"Yes\": <no>|*\\"),
            "A_B - What_ _Yes__ _no____.epub"
        );
        assert_eq!(file_name("", " ..Hidden. "), "Hidden.epub");
        assert_eq!(file_name("", "tab\there\n"), "tabhere.epub");
        assert_eq!(file_name("", "..."), "book.epub");
        assert_eq!(file_name("", ""), "book.epub");
    }

    #[test]
    fn long_names_are_cut_at_a_character() {
        let title = "\u{e9}".repeat(80);
        let name = file_name("", &title);
        assert_eq!(name, alloc::format!("{}.epub", "\u{e9}".repeat(50)));
    }

    #[test]
    fn only_a_zip_is_a_book() {
        assert!(is_epub(b"PK\x03\x04rest"));
        assert!(!is_epub(b"<!DOCTYPE html>"));
        assert!(!is_epub(b"PK"));
    }
}
