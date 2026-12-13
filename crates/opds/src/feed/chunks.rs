//! The list's rows on the card: [`CHUNK`] rows to a pair of files, and
//! the one chunk in memory, the window, written back when it changed and
//! another is wanted; the chunk it held before is kept while unchanged.
//!
//! A chunk is its rows' file, in little-endian 32-bit words:
//!
//! | Words | What |
//! |---|---|
//! | 0 | the check: FNV-1a over [`FORMAT`], the chunk's number, the list's URL, every byte after it and the text |
//! | 1 | how many rows |
//! | 2 | the byte length of their text |
//! | then | the rows, 4 words each: kind, access, group and page (bits 0, 8, 16 and 24), and bit 11 set once the card was looked at for the row; the offset; the title and detail, each start and end << 16 |
//!
//! and their text's, its bytes: written from the window as it is, never
//! copied to be written.
//!
//! A chunk that is missing, cut, damaged or another list's fails the check:
//! its rows are not shown.

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;

use super::{AUTHORS_MAX, CHUNK, Feed, NONE, Row, RowKind, Span, TITLE_MAX, Window};
use crate::utf8;
use crate::vocabulary::Access;

/// Where a list keeps its chunks, and the URLs of the pages after its
/// first: files beside the first page's, on a board.
pub trait RowStore {
    /// Writes the file `key` whole; whether it did.
    fn write(&self, key: u16, bytes: &[u8]) -> bool;
    /// Reads the file `key` from `offset` into `out`: how many bytes.
    fn read_at(&self, key: u16, offset: u32, out: &mut [u8]) -> Option<usize>;
}

/// The key of page `page`'s URL (chunk `n`'s rows are key `n`).
pub(super) const fn base_key(page: u8) -> u16 {
    0x100 | page as u16
}

/// The key of chunk `chunk`'s text.
const fn text_key(chunk: u16) -> u16 {
    0x200 | chunk
}

/// A [`RowStore`] in memory: for a host, and tests.
#[derive(Default)]
pub struct Memory(RefCell<Vec<(u16, Vec<u8>)>>);

impl RowStore for Memory {
    fn write(&self, key: u16, bytes: &[u8]) -> bool {
        let mut files = self.0.borrow_mut();
        files.retain(|(kept, _)| *kept != key);
        files.push((key, bytes.to_vec()));
        true
    }

    fn read_at(&self, key: u16, offset: u32, out: &mut [u8]) -> Option<usize> {
        let files = self.0.borrow();
        let (_, file) = files.iter().find(|(kept, _)| *kept == key)?;
        let rest = file.get(usize::try_from(offset).ok()?..).unwrap_or(&[]);
        let length = rest.len().min(out.len());
        out[..length].copy_from_slice(&rest[..length]);
        Some(length)
    }
}

/// Words of a row.
const ROW: usize = 4;
/// The check's start: FNV-1a's, changed with each format of the file.
const FORMAT: u32 = 0x811c_9dc5 ^ 5;

const KINDS: [RowKind; 4] = [
    RowKind::Heading,
    RowKind::Navigation,
    RowKind::Other,
    RowKind::Publication,
];
const ACCESS: [Access; 8] = [
    Access::None,
    Access::NotHere,
    Access::Buy,
    Access::Borrow,
    Access::Download,
    Access::Downloaded,
    Access::None,
    Access::None,
];

impl Feed {
    /// Puts chunk `chunk` in the window, writing back the one there when it
    /// changed; a chunk past the last row starts empty. False when one
    /// cannot be written or read. The reading is out of line: see
    /// [`super::read_href`].
    ///
    /// The chunk the window held is kept before it when it is as it is on
    /// the card, and is the window again, not read again, when asked for
    /// next: a frame walks the rows in sight more than once, and they often
    /// straddle two chunks. One that changed is written back and let go of,
    /// so a page being read, which fills its chunks one after another,
    /// holds one at a time.
    #[inline(never)]
    pub(super) fn window_at(&self, chunk: usize) -> bool {
        let mut slot = self.window.borrow_mut();
        let holds = |held: Option<&Window>| held.is_some_and(|kept| kept.chunk == chunk);
        if holds(slot.as_deref()) {
            return true;
        }
        // Only a window as it is on the card is kept: one that changed is
        // written back first, below.
        let clean = slot.as_deref().filter(|window| !window.dirty);
        if holds(clean.and_then(|window| window.before.as_deref())) {
            if let Some(mut window) = slot.take()
                && let Some(mut before) = window.before.take()
            {
                before.before = Some(window);
                *slot = Some(before);
            }
            return true;
        }
        drop(slot);
        self.read_into_window(chunk)
    }

    /// [`Feed::window_at`] when neither the window nor the chunk before it
    /// holds `chunk`.
    #[inline(never)]
    fn read_into_window(&self, chunk: usize) -> bool {
        let mut slot = self.window.borrow_mut();
        let Some(store) = self.store.as_deref() else {
            return false;
        };
        let mut window = slot.take().unwrap_or_default();
        if window.dirty && !write(store, &self.base, &window) {
            *slot = Some(window);
            return false;
        }
        if window.dirty || window.chunk == NONE {
            *window = Window::default();
        } else {
            // Kept before the next, in place of the one it kept, which goes
            // before another is read.
            window.before = None;
            let kept = window;
            window = Box::default();
            window.before = Some(kept);
        }
        let window = slot.insert(window);
        if chunk * CHUNK < self.count {
            return read(store, &self.base, chunk, window);
        }
        window.chunk = chunk;
        true
    }

    /// Writes the window back when it changed: at the end of a page.
    pub(super) fn flush(&self) -> bool {
        let mut slot = self.window.borrow_mut();
        let (Some(store), Some(window)) = (self.store.as_deref(), slot.as_deref_mut()) else {
            return slot.is_none();
        };
        let written = !window.dirty || write(store, &self.base, window);
        window.dirty &= !written;
        written
    }
}

fn write(store: &dyn RowStore, base: &str, window: &Window) -> bool {
    let rows = window.rows.len();
    let text = window.text.as_bytes();
    let mut file = Vec::with_capacity(4 * (3 + ROW * rows));
    file.resize(4, 0);
    for word in [count(rows), count(text.len())]
        .into_iter()
        .chain(window.rows.iter().flat_map(Row::words))
    {
        file.extend_from_slice(&word.to_le_bytes());
    }
    let check = fnv(fnv(start(base, window.chunk), &file[4..]), text);
    file[..4].copy_from_slice(&check.to_le_bytes());
    let key = u16::try_from(window.chunk).unwrap_or(u16::MAX);
    store.write(text_key(key), text) && store.write(key, &file)
}

/// Reads chunk `chunk` into `window` (empty): false when it fails. The
/// rows go through the heap, not the stack: a lazy list reads a chunk deep
/// in a frame's layout.
fn read(store: &dyn RowStore, base: &str, chunk: usize, window: &mut Window) -> bool {
    let Ok(key) = u16::try_from(chunk) else {
        return false;
    };
    let mut header = [0; 12];
    let whole =
        |offset: usize, out: &mut [u8]| store.read_at(key, count(offset), out) == Some(out.len());
    if !whole(0, &mut header) {
        return false;
    }
    let words = header.as_chunks::<4>().0;
    let [stored, rows, text] = [words[0], words[1], words[2]].map(u32::from_le_bytes);
    let (rows, text) = ((rows as usize).min(CHUNK) * 4 * ROW, text as usize);
    let mut bytes = alloc::vec![0; rows];
    if text > TEXT_MAX || !whole(header.len(), &mut bytes) {
        return false;
    }
    let check = fnv(fnv(start(base, chunk), &header[4..]), &bytes);
    let mut read = String::with_capacity(text);
    if read_text(store, text_key(key), text, &mut read, check) != Some((stored, text)) {
        return false;
    }
    let first = u16::try_from(chunk * CHUNK).unwrap_or(u16::MAX);
    window.rows = bytes
        .as_chunks::<4>()
        .0
        .as_chunks::<ROW>()
        .0
        .iter()
        .zip(first..)
        .map(|(row, index)| Row {
            index,
            ..Row::of(row.map(u32::from_le_bytes))
        })
        .collect();
    window.text = read;
    window.chunk = chunk;
    true
}

/// The most text a chunk holds: a title and authors a row.
const TEXT_MAX: usize = CHUNK * (TITLE_MAX + AUTHORS_MAX);

/// Reads the file `key`, at most `most` bytes, onto `out` as text, in
/// pieces through the stack: how many bytes it read, and their FNV-1a
/// hash from `hash`. None when it cannot be read.
pub(super) fn read_text(
    store: &dyn RowStore,
    key: u16,
    most: usize,
    out: &mut String,
    mut hash: u32,
) -> Option<(u32, usize)> {
    let mut piece = [0; 128];
    let (mut carried, mut at) = (0, 0);
    loop {
        let room = (most - at).min(piece.len() - carried);
        let length = store.read_at(key, count(at), &mut piece[carried..carried + room])?;
        hash = fnv(hash, &piece[carried..carried + length]);
        at += length;
        let filled = carried + length;
        let used = utf8::push(out, &piece[..filled]);
        piece.copy_within(used..filled, 0);
        carried = filled - used;
        if length < room || room == 0 {
            return Some((hash, at));
        }
    }
}

/// The check's start for chunk `chunk` of the list at `base`.
fn start(base: &str, chunk: usize) -> u32 {
    fnv(fnv(FORMAT, &count(chunk).to_le_bytes()), base.as_bytes())
}

impl Row {
    fn words(&self) -> [u32; ROW] {
        [
            self.kind as u32
                | (self.access as u32) << 8
                | u32::from(self.looked) << 11
                | u32::from(self.group) << 16
                | u32::from(self.page) << 24,
            self.offset,
            self.title.word(),
            self.detail.word(),
        ]
    }

    fn of(words: [u32; ROW]) -> Row {
        let [kind, access, group, page] = words[0].to_le_bytes();
        Row {
            kind: KINDS[usize::from(kind & 3)],
            access: ACCESS[usize::from(access & 7)],
            looked: access & 8 != 0,
            group,
            page,
            index: 0,
            offset: words[1],
            title: Span::of(words[2]),
            detail: Span::of(words[3]),
        }
    }
}

impl Span {
    fn word(self) -> u32 {
        u32::from(self.start) | u32::from(self.end) << 16
    }

    fn of(word: u32) -> Span {
        let [start, start_high, end, end_high] = word.to_le_bytes();
        Span {
            start: u16::from_le_bytes([start, start_high]),
            end: u16::from_le_bytes([end, end_high]),
        }
    }
}

impl Default for Window {
    fn default() -> Window {
        Window {
            chunk: NONE,
            dirty: false,
            rows: Vec::new(),
            text: String::new(),
            before: None,
        }
    }
}

/// A length as a word (a list's lengths are far below 4 GB).
pub(super) fn count(length: usize) -> u32 {
    u32::try_from(length).unwrap_or(u32::MAX)
}

pub(super) fn fnv(hash: u32, bytes: &[u8]) -> u32 {
    bytes.iter().fold(hash, |hash, &byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    })
}
