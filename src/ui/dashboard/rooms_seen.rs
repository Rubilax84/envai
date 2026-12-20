//! What the dashboard has received from the room watcher.
use crate::core::room::list::{RoomSummary, Snapshot, Transcript};

#[derive(Default)]
pub struct RoomsSeen {
    pub rows: Option<Vec<RoomSummary>>,
    open: Option<String>,
    pub transcript: Option<Transcript>,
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
        assert!(seen.receive(list.scan(&rooms, Some("one"), None)));
        assert_eq!(seen.request(), (Some("two"), None));
        assert!(seen.receive(list.scan(&rooms, Some("two"), None)));
        assert_eq!(seen.request(), (Some("two"), Some(0)));
        assert!(!seen.receive(list.scan(&rooms, Some("two"), Some(0))));
        seen.select(Some("one".into()));
        assert!(seen.transcript.is_none());
        assert!(seen.receive(list.scan(&rooms, Some("one"), None)));
        assert!(seen.receive(Snapshot::default()));
        assert!(seen.transcript.is_none());
    }
}
