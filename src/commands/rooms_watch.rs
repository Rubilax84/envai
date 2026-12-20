//! One scan at a time, even if the dashboard asks faster than the disk answers.
use std::time::{Duration, Instant};

use crate::core::aside::Aside;
use crate::core::room::list::{List, Snapshot};
use crate::core::room::store::Rooms;

type Request = (Option<String>, Option<u64>);

pub struct Watch {
    aside: Aside<Request, Snapshot>,
    asked: Option<(Instant, Option<String>)>,
    busy: bool,
}

impl Watch {
    pub fn start(rooms: Rooms) -> Self {
        let list = std::cell::RefCell::new(List::default());
        Self {
            aside: Aside::start(move |(name, mark): Request| {
                list.borrow_mut().scan(&rooms, name.as_deref(), mark)
            }),
            asked: None,
            busy: false,
        }
    }

    pub fn ask_due(&mut self, open: Option<&str>, mark: Option<u64>, interval: Duration) {
        if self.busy
            || self
                .asked
                .as_ref()
                .is_some_and(|(at, name)| name.as_deref() == open && at.elapsed() < interval)
        {
            return;
        }
        let name = open.map(str::to_owned);
        self.aside.give((name.clone(), mark));
        self.asked = Some((Instant::now(), name));
        self.busy = true;
    }

    pub fn done(&mut self) -> Option<Snapshot> {
        let answer = self.aside.done().pop()?;
        self.busy = false;
        Some(answer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::room::{entry::Kind, list::setup};

    fn answer(watch: &mut Watch) -> Snapshot {
        let start = Instant::now();
        loop {
            if let Some(answer) = watch.done() {
                return answer;
            }
            assert!(start.elapsed() < Duration::from_secs(5));
            std::thread::yield_now();
        }
    }

    #[test]
    fn open_and_follow() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = Rooms::at(dir.path().into());
        let room = rooms.open_new("one", setup()).unwrap();
        let mut watch = Watch::start(rooms);
        let interval = Duration::from_secs(60);
        watch.ask_due(None, None, interval);
        let initial = answer(&mut watch);
        assert_eq!(initial.rows.len(), 1);
        assert!(initial.transcript.is_none());
        watch.ask_due(None, None, interval);
        assert!(!watch.busy);
        watch.ask_due(Some("one"), None, interval);
        watch.ask_due(None, None, Duration::ZERO);
        assert_eq!(watch.asked.as_ref().unwrap().1.as_deref(), Some("one"));
        let first = answer(&mut watch).transcript.unwrap();
        assert_eq!(first.name, "one");
        assert!(first.entries.is_empty());
        watch.ask_due(Some("one"), Some(first.mark), Duration::ZERO);
        assert!(answer(&mut watch).transcript.is_none());
        let entry = room
            .hold()
            .unwrap()
            .add(&[], "a", Kind::Say, None, "a\n\tb\x1b")
            .unwrap();
        watch.ask_due(Some("one"), Some(first.mark), Duration::ZERO);
        let next = answer(&mut watch).transcript.unwrap();
        assert_eq!(next.entries, [entry]);
        assert!(next.mark > first.mark);
    }
}
