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
/// fits it to the box on any screen, up or down.
pub const COVER_HEIGHT: u32 = 120;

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
/// 0 when no image is one the board decodes (JPEG and PNG).
pub(super) fn read<S: Source>(reader: &mut Reader<S>) -> u32 {
    let mut kept: Option<(u32, u32)> = None;
    if !reader.array() {
        return 0;
    }
    while reader.next_item() {
        let Some((at, height)) = image(reader) else {
            continue;
        };
        let better = kept.is_none_or(|(_, before)| {
            if before >= COVER_HEIGHT {
                (COVER_HEIGHT..before).contains(&height)
            } else {
                height > before
            }
        });
        if better {
            kept = Some((at, height));
        }
    }
    kept.map_or(0, |(at, _)| at)
}

/// One image object: where its href is and its height (0 when not given);
/// `None` without an href, or of a type the board does not decode.
fn image<S: Source>(reader: &mut Reader<S>) -> Option<(u32, u32)> {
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
    let decoded = kind.is_empty()
        || kind.eq_ignore_ascii_case(b"image/jpeg")
        || kind.eq_ignore_ascii_case(b"image/png");
    (at != 0 && decoded).then_some((at, height))
}
