//! A book's cover: fetched once, converted by the board into a 1-bit BMP as
//! tall as the cover's box, kept in dessen's bounded cache of covers
//! (`files::Cache`: at most [`COVER_SLOTS`] files, the least recently shown
//! one's reused) and drawn from the card from then on
//! (`library::draw_image`), so its pixels are never in the app's heap.

use opds::publication::{COVER_SLOTS, cover_key};
use opds::{Error, Publication};
use xpui_dessen::{files, system};

use super::request::request;
use super::{File, SignIn, cache_file, connected};

/// The converted covers: `cache-covers-<n>` beside `cache-covers.index`,
/// in the app's folder.
fn covers() -> files::Cache<'static> {
    files::Cache::new("covers", COVER_SLOTS)
}

/// The cover at `address`, converted `height` pixels tall on an earlier
/// visit, so a book opened again draws it without the network.
pub fn kept_cover(address: &str, height: i32) -> Option<File> {
    // Borrowed, not moved out: one path on the frame, not two.
    let kept = covers().get(&cover_key(address, height));
    kept.as_deref().map(|path| File {
        path: path.to_vec(),
    })
}

/// Fetches the cover of `publication` at `address` and has the board
/// convert it, `height` pixels tall, into the cache of covers: where it is.
/// Wi-Fi is joined first, then "Loading Cover" shows, with no Cancel: the
/// fetch blocks until it ends, and Back or Home stops it
/// ([`Error::Cancelled`], nothing kept). The picture fetched is named by
/// its type (`cover.png`, `cover.jpg`), as the board picks its decoder by
/// the name, and deleted once converted; one the board cannot read is
/// [`Error::BadAnswer`], and nothing is kept.
pub fn fetch_cover(
    publication: &Publication,
    address: &str,
    height: i32,
    sign_in: Option<&SignIn>,
) -> Result<File, Error> {
    let name: &[u8] = if publication.cover_png {
        b"cover.png"
    } else {
        b"cover.jpg"
    };
    let fetched = cache_file(name)?;
    let _loading = connected("Loading Cover")?;
    request(address, &fetched.path, sign_in, "")?;
    let converted = convert(&fetched, cover_key(address, height), height);
    system::dsn_fs_delete(&fetched.path);
    converted
}

/// Converts `fetched` into the slot the cache gives `key`; on a failure the
/// key goes, with what the board left there. Its path is on a frame of its
/// own, as [`kept_cover`]'s.
#[inline(never)]
fn convert(fetched: &File, key: [u8; 4], height: i32) -> Result<File, Error> {
    let covers = covers();
    let put = covers.put(&key);
    let Ok(into) = &put else {
        return Err(Error::Storage);
    };
    if system::dsn_image_convert(&fetched.path, into, height) < 0 {
        covers.remove(&key);
        return Err(Error::BadAnswer);
    }
    Ok(File {
        path: into.to_vec(),
    })
}
