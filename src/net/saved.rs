//! The saved catalog list in the app's settings folder, its passwords hidden with
//! this reader's key (`dsn_device_id`; [`opds::catalogs::hidden`]:
//! obfuscation, not encryption). A list that still keeps a password as
//! typed is saved again when it is read, so that is hidden too.

use opds::Error;
use opds::catalogs::{self, DeviceKey, List};
use opds::json::Reader;
use xpui_dessen::system;

use super::{WINDOW, config_file};

/// The saved catalogs (the built-in list when none were saved, or when the
/// file is damaged: then [`List::damaged`] says so).
pub fn load_catalogs() -> List {
    let Ok(file) = config_file(b"catalogs.json") else {
        return List {
            catalogs: catalogs::built_in(),
            damaged: false,
            plain: false,
        };
    };
    let mut window = [0; WINDOW];
    let mut list = List::load(&mut Reader::new(&file, &mut window), device_key().as_ref());
    if list.plain && save_catalogs(&list).is_ok() {
        list.plain = false;
    }
    list
}

/// Saves the catalog list; [`Error::Malformed`] when the saved file is
/// damaged (it is kept, not saved over).
pub fn save_catalogs(list: &List) -> Result<(), Error> {
    let text = list.file(device_key().as_ref()).ok_or(Error::Malformed)?;
    let file = config_file(b"catalogs.json")?;
    match system::dsn_fs_write(&file.path, text.as_bytes()) {
        0.. => Ok(()),
        _ => Err(Error::Storage),
    }
}

/// This reader's key for the app; None when the board has none (then no
/// password is saved).
fn device_key() -> Option<DeviceKey> {
    let mut digits = [0; 65];
    let length = usize::try_from(system::dsn_device_id(&mut digits)).ok()?;
    DeviceKey::from_hex(digits.get(..length)?)
}
