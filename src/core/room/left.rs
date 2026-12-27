//! Whether a room that is not over was left: its agents ended with their
//! terminal or the Mac, and nobody is there to drop them or to close it.

use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

use super::store::{AGENTS, SEATS, SETUP};

/// Far longer than a turn may take, and than a person leaves an agent waiting.
const PATIENCE: Duration = Duration::from_secs(24 * 60 * 60);

/// When something last moved in the room at `dir`, in seconds of the epoch,
/// where that is so long ago that nobody is at it. Opening it, starting its
/// agents and taking a seat count as well as a message, said at `last_at`.
pub(super) fn since(dir: &Path, last_at: Option<u64>, now: SystemTime) -> Option<u64> {
    let said = last_at.map(|at| SystemTime::UNIX_EPOCH + Duration::from_secs(at));
    let written = |path: &Path| fs::symlink_metadata(path).ok()?.modified().ok();
    let within = [SEATS, AGENTS].into_iter().flat_map(|name| {
        let entries = fs::read_dir(dir.join(name)).into_iter().flatten();
        entries.flatten().map(|entry| entry.path())
    });
    let files = within.chain([dir.join(SETUP)]);
    let moved = files.filter_map(|path| written(&path)).chain(said).max()?;
    let left = now.duration_since(moved).is_ok_and(|age| age > PATIENCE);
    let at = moved.duration_since(SystemTime::UNIX_EPOCH).ok()?;
    left.then_some(at.as_secs())
}

#[cfg(test)]
mod tests {
    use super::super::list::{List, Phase, RoomSummary, setup};
    use super::super::store::{LOG, Room, Rooms};
    use super::*;

    const DAY: u64 = 24 * 60 * 60;

    fn ago(secs: u64) -> SystemTime {
        SystemTime::now() - Duration::from_secs(secs)
    }

    fn dated(path: &Path, at: SystemTime) {
        let file = fs::File::options().write(true).open(path).unwrap();
        file.set_modified(at).unwrap();
    }

    /// A room opened so many seconds ago, and what it is in the list.
    struct World(tempfile::TempDir);

    impl World {
        fn rooms(&self) -> Rooms {
            Rooms::at(self.0.path().into())
        }

        fn opened(secs: u64) -> (Self, Room) {
            let world = Self(tempfile::tempdir().unwrap());
            let room = world.rooms().open_new("r", setup()).unwrap();
            dated(&room.dir.join(SETUP), ago(secs));
            (world, room)
        }

        fn row(&self) -> RoomSummary {
            let mut list = List::default();
            list.scan(&self.rooms(), None, None).unwrap().rows.remove(0)
        }
    }

    fn said(room: &Room, secs: u64, kinds: &[(&str, &str)]) {
        let at = ago(secs).duration_since(SystemTime::UNIX_EPOCH).unwrap();
        let line = |(n, (from, kind)): (usize, &(&str, &str))| {
            serde_json::json!({
                "id": n + 1, "at": at.as_secs(), "from": from, "kind": kind, "text": "x",
                "stance": "agree",
            })
            .to_string()
                + "\n"
        };
        let lines: String = kinds.iter().enumerate().map(line).collect();
        fs::write(room.dir.join(LOG), lines).unwrap();
    }

    #[test]
    fn a_room_is_left_once_nothing_moved_in_it_for_a_day() {
        for (secs, phase) in [
            (60, Phase::Open),
            (DAY - 60, Phase::Open),
            (DAY + 60, Phase::Closed),
        ] {
            let (world, _) = World::opened(secs);
            let row = world.row();
            assert_eq!(row.phase(), phase, "{secs}");
            let details = row.details.unwrap();
            let is_left = phase == Phase::Closed;
            assert_eq!(details.left.is_some(), is_left, "{secs}");
            assert_eq!(details.status() == "left unfinished", is_left, "{secs}");
            assert_eq!(details.moved_at().is_some(), is_left, "nobody spoke");
        }
    }

    #[test]
    fn a_message_an_agent_started_and_a_seat_taken_count() {
        let (world, room) = World::opened(9 * DAY);
        said(&room, 2 * DAY, &[("a", "say")]);
        let row = world.row();
        let at = row.details.as_ref().unwrap().last_at;
        assert_eq!(
            (row.phase(), row.details.unwrap().left),
            (Phase::Closed, at)
        );
        said(&room, 60, &[("a", "say")]);
        assert_eq!(world.row().phase(), Phase::Open);

        for name in [AGENTS, SEATS] {
            let (world, room) = World::opened(9 * DAY);
            fs::create_dir_all(room.dir.join(name)).unwrap();
            let file = room.dir.join(name).join("a");
            fs::write(&file, "").unwrap();
            assert_eq!(world.row().phase(), Phase::Open, "{name}");
            dated(&file, ago(2 * DAY));
            assert_eq!(world.row().phase(), Phase::Closed, "{name}");
        }
    }

    #[test]
    fn a_summary_never_written_is_left_and_a_finished_room_is_not() {
        let agreed = [("a", "say"), ("b", "say")];
        let (world, room) = World::opened(9 * DAY);
        said(&room, 60, &agreed);
        assert_eq!(world.row().phase(), Phase::Awaiting);
        said(&room, 2 * DAY, &agreed);
        assert_eq!(world.row().details.unwrap().status(), "left unfinished");
        let whole = [agreed[0], agreed[1], ("a", "summary")];
        said(&room, 2 * DAY, &whole);
        let details = world.row().details.unwrap();
        assert_eq!(
            (details.left, details.status()),
            (None, "everyone agreed".into())
        );
    }

    /// One list is asked again and again while the dashboard is open.
    #[test]
    fn a_room_not_read_again_is_still_told_to_be_left() {
        let (world, room) = World::opened(60);
        let mut list = List::default();
        let mut phase = || list.scan(&world.rooms(), None, None).unwrap().rows[0].phase();
        assert_eq!(phase(), Phase::Open);
        dated(&room.dir.join(SETUP), ago(2 * DAY));
        assert_eq!(phase(), Phase::Closed);
    }
}
