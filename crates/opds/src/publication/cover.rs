//! A publication's cover (OPDS 2 `images`): of the images listed, where the
//! href is of the one to fetch, read as the feed is read and kept as an
//! offset, like a link's.

use alloc::string::String;

use super::Publication;
use crate::feed::read_href;
use crate::json::{Key, Reader, Source};
use crate::vocabulary::MediaType;

/// The height of the box a cover fills on a 480 x 800 screen: the image
/// fetched is the shortest at least this tall, else the tallest. The board
/// converts it to the box's height on any screen, up or down.
pub const COVER_HEIGHT: u32 = 120;

/// The covers the card keeps converted, at most: the board's cache of them
/// reuses the least recently shown one's file past this. A cover is a 1-bit
/// BMP as tall as the cover's box (150 px in the screen tests, at 480 x 800
/// and at 1,448 x 1,072 alike), about 2.4 KB for a 2:3 cover and at most
/// 3.1 KB for a square one, so the cache holds at most about 100 KB.
pub const COVER_SLOTS: usize = 32;
// The most a dessen cache has.
const _: () = assert!(COVER_SLOTS <= 64);

/// What names the cover at `address`, converted `height` pixels tall, in
/// the cache of covers: FNV-1a over the address and the height, so the same
/// image converted for another height is another cover.
pub fn cover_key(address: &str, height: i32) -> [u8; 4] {
    address
        .bytes()
        .chain(height.to_le_bytes())
        .fold(0x811c_9dc5_u32, |hash, byte| {
            (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
        })
        .to_le_bytes()
}

/// The image members read, by name.
const IMAGE: [&str; 3] = ["href", "type", "height"];

impl Publication {
    /// Where its cover is, read from `document` (the one it was read
    /// from) and resolved against `base`, that document's URL.
    pub fn cover(&self, document: impl Source, base: &str) -> Option<String> {
        read_href(document, self.cover, base)
    }
}

/// Reads the `images` array `reader` is at: where the cover's href is, or
/// 0 when no image is one the board decodes (JPEG and PNG), and whether
/// its type says PNG.
pub(super) fn read<S: Source>(reader: &mut Reader<S>) -> (u32, bool) {
    let mut kept: Option<(u32, u32, bool)> = None;
    if !reader.array() {
        return (0, false);
    }
    while reader.next_item() {
        let Some((at, height, png)) = image(reader) else {
            continue;
        };
        let better = kept.is_none_or(|(_, before, _)| {
            if before >= COVER_HEIGHT {
                (COVER_HEIGHT..before).contains(&height)
            } else {
                height > before
            }
        });
        if better {
            kept = Some((at, height, png));
        }
    }
    kept.map_or((0, false), |(at, _, png)| (at, png))
}

/// One image object: where its href is, its height (0 when not given) and
/// whether its type says PNG; `None` without an href, or of a type the
/// board does not decode.
fn image<S: Source>(reader: &mut Reader<S>) -> Option<(u32, u32, bool)> {
    if !reader.object() {
        return None;
    }
    let mut key = Key::new();
    let mut media = MediaType::new();
    let (mut at, mut height) = (0, 0);
    while reader.next_key(&mut key) {
        match key.find(&IMAGE) {
            Some(0) => {
                at = reader.offset();
                reader.skip();
            }
            Some(1) => {
                reader.short(&mut media);
            }
            Some(2) => height = reader.integer().unwrap_or(0),
            _ => reader.skip(),
        }
    }
    let kind = media.head();
    let png = kind.eq_ignore_ascii_case(b"image/png");
    let decoded = png || kind.is_empty() || kind.eq_ignore_ascii_case(b"image/jpeg");
    (at != 0 && decoded).then_some((at, height, png))
}
