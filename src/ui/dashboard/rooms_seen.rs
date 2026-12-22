//! What the dashboard has received from the room watcher.
use crate::core::room::list::{RoomSummary, Snapshot, Transcript};

#[derive(Default)]
pub struct RoomsSeen {
    pub rows: Option<Vec<RoomSummary>>,
    open: Option<String>,
    pub transcript: Option<Transcript>,
    /// Why the rooms could not be read at the last look.
    pub unreadable: Option<String>,
}

impl RoomsSeen {
    pub fn select(&mut self, name: Option<String>) {
        if self.open != name {
            self.open = name;
            self.transcript = None;
        }
    }

    pub fn request(&self) -> (Option<&str>, Option<u64>) {
        (
            self.open.as_deref(),
            self.transcript.as_ref().map(|t| t.mark),
        )
    }

    pub fn receive(&mut self, snapshot: Snapshot) -> bool {
        self.unreadable = None;
        let mut changed = self.rows.as_ref() != Some(&snapshot.rows);
        let selected = snapshot
            .rows
            .iter()
            .any(|row| Some(&row.name) == self.open.as_ref() && row.details.is_ok());
        if !selected {
            changed |= self.transcript.take().is_some();
        } else if let Some(log) = snapshot.transcript
            && Some(&log.name) == self.open.as_ref()
        {
            self.transcript = Some(log);
            changed = true;
        }
        self.rows = Some(snapshot.rows);
        changed
    }

    /// The rooms could not be read: what was known of them is shown no more.
    pub fn fail(&mut self, why: String) -> bool {
        let changed = self.unreadable.as_ref() != Some(&why);
        self.rows = None;
        self.transcript = None;
        self.unreadable = Some(why);
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::room::{
        list::{List, setup},
        store::Rooms,
    };

    #[test]
    fn only_the_selected_transcript_survives() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = Rooms::at(dir.path().into());
        rooms.open_new("one", setup()).unwrap();
        rooms.open_new("two", setup()).unwrap();
        let mut seen = RoomsSeen::default();
        assert!(seen.rows.is_none());
        let mut list = List::default();
        seen.select(Some("two".into()));
        assert!(seen.receive(list.scan(&rooms, Some("one"), None).unwrap()));
        assert_eq!(seen.request(), (Some("two"), None));
        assert!(seen.receive(list.scan(&rooms, Some("two"), None).unwrap()));
        assert_eq!(seen.request(), (Some("two"), Some(0)));
        assert!(!seen.receive(list.scan(&rooms, Some("two"), Some(0)).unwrap()));
        seen.select(Some("one".into()));
        assert!(seen.transcript.is_none());
        assert!(seen.receive(list.scan(&rooms, Some("one"), None).unwrap()));
        assert!(seen.receive(Snapshot::default()));
        assert!(seen.transcript.is_none());
    }

    #[test]
    fn a_failed_look_is_told_until_the_next_good_one() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = Rooms::at(dir.path().into());
        rooms.open_new("one", setup()).unwrap();
        let mut seen = RoomsSeen::default();
        seen.select(Some("one".into()));
        let mut list = List::default();
        let mut look = |mark| list.scan(&rooms, Some("one"), mark).unwrap();
        seen.receive(look(None));
        assert!(seen.fail("why".into()));
        assert!(!seen.fail("why".into()), "nothing new to draw");
        assert!(seen.fail("else".into()));
        assert_eq!((&seen.rows, seen.request()), (&None, (Some("one"), None)));
        assert!(seen.receive(look(None)));
        assert_eq!((&seen.unreadable, seen.request().1), (&None, Some(0)));
    }
}
