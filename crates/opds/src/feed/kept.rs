//! A covered list's own memory, kept on the card beside its rows
//! ([`Feed::keep`]) and read back when its screen shows again
//! ([`Feed::load`]): a screen under another holds no list at all, however
//! deep the reader goes.
//!
//! The file, in little-endian 32-bit words, then bytes:
//!
//! | Words | What |
//! |---|---|
//! | 0 | the check: FNV-1a over [`FORMAT`], the list's URL and every byte after it |
//! | 1 | 1 rows were left out, 2 a publication; the pages << 8, the groups << 16 |
//! | 2, 3 | how many rows; where the last page's `next` is |
//! | 4, 5 | how many parts; the title's byte length |
//! | then | the parts, 2 words each |
//! | then | the title, as bytes |

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

use super::chunks::{count, fnv};
use super::{Feed, KeptPart, PARTS_MAX, RowStore, TITLE_MAX};
use crate::utf8;

/// The file's key.
const KEPT: u16 = 0x300;
/// The check's start, changed with each format of the file.
const FORMAT: u32 = 0x811c_9dc5 ^ 6;

impl Feed {
    /// Keeps the list on the card, its rows written back: then it may be
    /// let go of, and read back with [`Feed::load`]. False when it cannot.
    pub fn keep(&mut self) -> bool {
        let Some(store) = self.store.as_deref().filter(|_| self.flush()) else {
            return false;
        };
        let flags = u32::from(self.more)
            | u32::from(self.publication) << 1
            | u32::from(self.pages) << 8
            | u32::from(self.groups) << 16;
        let header = [flags, count(self.count), self.next, count(self.parts.len())];
        let words = header
            .into_iter()
            .chain([count(self.title.len())])
            .chain(self.parts.iter().copied().flat_map(KeptPart::words));
        let mut file = alloc::vec![0; 4];
        for word in words {
            file.extend_from_slice(&word.to_le_bytes());
        }
        file.extend_from_slice(self.title.as_bytes());
        let check = fnv(fnv(FORMAT, self.base.as_bytes()), &file[4..]);
        file[..4].copy_from_slice(&check.to_le_bytes());
        store.write(KEPT, &file)
    }

    /// The list at `base` as [`Feed::keep`] kept it in `store`; None when
    /// the file is missing, damaged or another list's.
    pub fn load(base: &str, store: Box<dyn RowStore>) -> Option<Feed> {
        let mut header = [0; 24];
        let length = store.read_at(KEPT, 0, &mut header)?;
        let word = |at: usize| u32::from_le_bytes(header.as_chunks::<4>().0[at]);
        let (parts, title) = (word(4) as usize, word(5) as usize);
        if length < header.len() || parts > PARTS_MAX || title > TITLE_MAX {
            return None;
        }
        let mut rest = alloc::vec![0; parts * 8 + title];
        if store.read_at(KEPT, 24, &mut rest)? != rest.len()
            || fnv(fnv(fnv(FORMAT, base.as_bytes()), &header[4..]), &rest) != word(0)
        {
            return None;
        }
        let mut title = String::new();
        utf8::push(&mut title, &rest[parts * 8..]);
        let [flags, pages, groups, _] = word(1).to_le_bytes();
        let parts: Vec<KeptPart> = rest[..parts * 8]
            .as_chunks::<4>()
            .0
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&[span, sort]| KeptPart::of([u32::from_le_bytes(span), u32::from_le_bytes(sort)]))
            .collect();
        Some(Feed {
            base: String::from(base),
            title,
            more: flags & 1 != 0,
            publication: flags & 2 != 0,
            count: word(2) as usize,
            pages,
            groups,
            next: word(3),
            parts,
            store: Some(store),
            ..Feed::default()
        })
    }
}
