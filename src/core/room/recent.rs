//! The rooms by when something was last said in them, told without reading one.

use std::cmp::Reverse;
use std::fs;
use std::path::Path;
use std::time::SystemTime;

use anyhow::Result;

use super::store::{LOG, Rooms, SETUP};

/// The names of the rooms, the one last spoken in or opened first, and by name
/// where that is the same.
pub fn newest_first(rooms: &Rooms) -> Result<Vec<String>> {
    let mut names = rooms.names()?;
    names.sort_by_cached_key(|name| Reverse(moved(&rooms.dir().join(name))));
    Ok(names)
}

fn moved(room: &Path) -> Option<SystemTime> {
    let written = |name| fs::symlink_metadata(room.join(name)).ok()?.modified().ok();
    [LOG, SETUP].into_iter().filter_map(written).max()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::super::list::setup;
    use super::*;

    fn dated(path: &Path, secs: u64) {
        let file = fs::File::options().append(true).create(true).open(path);
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(secs);
        file.unwrap().set_modified(at).unwrap();
    }

    #[test]
    fn the_one_last_spoken_in_or_opened_is_first() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = Rooms::at(dir.path().join("rooms"));
        assert!(newest_first(&rooms).unwrap().is_empty(), "no folder yet");
        for (name, opened, spoken) in [
            ("a-old", 10, Some(20)),
            ("b-same", 30, None),
            ("c-same", 30, None),
            ("d-spoken", 5, Some(50)),
            ("e-opened", 40, None),
        ] {
            let room = rooms.open_new(name, setup()).unwrap();
            dated(&room.dir.join(SETUP), opened);
            let _ = fs::remove_file(room.dir.join(LOG));
            if let Some(at) = spoken {
                dated(&room.dir.join(LOG), at);
            }
        }
        fs::create_dir(rooms.dir().join("bare")).unwrap();
        let expected = ["d-spoken", "e-opened", "b-same", "c-same", "a-old", "bare"];
        assert_eq!(newest_first(&rooms).unwrap(), expected);
    }

    #[test]
    fn a_folder_that_cannot_be_listed_is_told() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("rooms"), "").unwrap();
        assert!(newest_first(&Rooms::at(dir.path().join("rooms"))).is_err());
    }
}
