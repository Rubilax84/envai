//! Lock-free snapshots. Only the open room keeps its transcript between scans.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::SystemTime;

use anyhow::Result;

use super::entry::{Entry, Kind, Setup};
use super::gist::gist;
use super::left;
use super::store::{LOG, Rooms, log_mark, read_log};
use super::tail::Tail;
use super::turns::{self, Ending, State};
use crate::core::text::printable;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoomSummary {
    pub name: String,
    pub details: std::result::Result<Details, String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Details {
    pub topic: String,
    pub turn_limit: u32,
    pub members: Vec<String>,
    pub dropped: Vec<String>,
    pub state: State,
    pub last_at: Option<u64>,
    /// Since when nothing moved in a room that is not over and that nobody is
    /// at any more.
    pub left: Option<u64>,
    pub from: Option<String>,
    pub has_summary: bool,
    /// What a room that is over decided, in one short line.
    pub decision: Option<String>,
    pub count: usize,
    pub review: Option<Link>,
    /// The review opened of this room.
    pub next: Option<String>,
}

/// Where a review stands: the room its chain began with, its number there,
/// and the room it was opened of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub root: String,
    pub number: u32,
    pub follows: String,
}

/// The same order for the command and the dashboard. Within a group
/// the newest activity comes first, with ties left in name order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Phase {
    Open,
    Awaiting,
    Closed,
    Unreadable,
}

impl RoomSummary {
    pub fn phase(&self) -> Phase {
        if self.details.as_ref().is_ok_and(|d| d.left.is_some()) {
            return Phase::Closed;
        }
        match self.details.as_ref().map(|d| &d.state) {
            Ok(State::Turn { .. }) => Phase::Open,
            Ok(State::Closed {
                summary_due: true, ..
            }) => Phase::Awaiting,
            Ok(State::Closed { .. }) => Phase::Closed,
            Err(_) => Phase::Unreadable,
        }
    }

    pub fn order(&self) -> (Phase, Reverse<Option<u64>>) {
        (
            self.phase(),
            Reverse(self.details.as_ref().ok().and_then(Details::moved_at)),
        )
    }
}

impl Details {
    /// Where the room stands, and the review of it, if there is one.
    pub fn status(&self) -> String {
        let stands = self.stands();
        match &self.next {
            Some(next) => format!("{stands} · reviewed in {next}"),
            None => stands,
        }
    }

    /// When it was last alive, as far as is known.
    pub fn moved_at(&self) -> Option<u64> {
        self.left.or(self.last_at)
    }

    fn stands(&self) -> String {
        if self.left.is_some() {
            return "left unfinished".into();
        }
        match self.state {
            State::Turn { speaker, round } => {
                format!("waiting on {} · round {round}", self.members[speaker])
            }
            State::Closed {
                scribe,
                summary_due: true,
                ..
            } => format!("summary owed by {}", self.members[scribe]),
            State::Closed { ending, .. } => match ending {
                Ending::Consensus => "everyone agreed",
                Ending::OutOfRounds => "rounds ran out",
                Ending::TooFewLeft => "too few left",
            }
            .into(),
        }
    }

    pub fn members_with_status(&self) -> impl Iterator<Item = String> + '_ {
        self.members.iter().map(|name| {
            if self.dropped.contains(name) {
                format!("{name} (dropped)")
            } else {
                name.clone()
            }
        })
    }
}

fn summarize(name: &str, setup: &Setup, entries: &[Entry]) -> Details {
    // A copied folder says it is a review that it is not.
    let review = setup.review.as_ref().filter(|review| review.name() == name);
    let state = turns::state(setup, entries);
    let is_over = state.awaited().is_none();
    let mut summaries = entries.iter().filter(|e| e.kind == Kind::Summary);
    let last = summaries.next_back().filter(|_| is_over);
    Details {
        turn_limit: setup.turn_limit,
        topic: printable(setup.topic.lines().next().unwrap_or_default()),
        members: setup.members.iter().map(|m| printable(&m.name)).collect(),
        dropped: entries
            .iter()
            .filter(|e| e.kind == Kind::Dropped)
            .map(|e| printable(&e.from))
            .collect(),
        state,
        last_at: entries.last().map(|e| e.at),
        left: None,
        from: entries.last().map(|e| printable(&e.from)),
        has_summary: entries.iter().any(|e| e.kind == Kind::Summary),
        decision: last.and_then(|summary| gist(&summary.text)),
        count: entries.len(),
        review: review.map(|review| Link {
            root: review.root.clone(),
            number: review.number,
            follows: review.follows.clone(),
        }),
        next: None,
    }
}

/// Shows each review under the topic of the room its chain began with, and
/// names it at the room it was opened of. Told from the rows alone; one that
/// is not there, or cannot be read, leaves the others as they are.
fn link(rows: &mut [RoomSummary]) {
    let mut topics = BTreeMap::new();
    let mut nexts = BTreeMap::new();
    for row in rows.iter() {
        let Ok(details) = &row.details else {
            continue;
        };
        match &details.review {
            Some(review) => {
                nexts.insert(review.follows.clone(), row.name.clone());
            }
            None => {
                topics.insert(row.name.clone(), details.topic.clone());
            }
        }
    }
    for row in rows {
        let Ok(details) = &mut row.details else {
            continue;
        };
        details.next = nexts.remove(&row.name);
        let root = details.review.as_ref().map(|review| &review.root);
        if let Some(topic) = root.and_then(|root| topics.get(root)) {
            details.topic.clone_from(topic);
        }
    }
}

/// The UI shares the open log until the next append.
pub type Transcript = Arc<Tail>;

#[derive(Default)]
pub struct Snapshot {
    pub rows: Vec<RoomSummary>,
    /// Sent on opening, growth, truncation or replacement.
    pub transcript: Option<Transcript>,
}

#[derive(Default)]
pub struct List {
    open: Option<Transcript>,
    cached: BTreeMap<String, (u64, Details)>,
}

impl List {
    /// An error where the folder of the rooms cannot be read; where there is
    /// none yet, there are no rooms.
    pub fn scan(
        &mut self,
        rooms: &Rooms,
        open: Option<&str>,
        displayed: Option<u64>,
    ) -> Result<Snapshot> {
        self.read(rooms, open, displayed, || {})
    }

    fn read(
        &mut self,
        rooms: &Rooms,
        open: Option<&str>,
        displayed: Option<u64>,
        mut after_read: impl FnMut(),
    ) -> Result<Snapshot> {
        let names = rooms.names()?;
        let mut snapshot = Snapshot::default();
        let mut opened = self.open.take().filter(|t| Some(t.name.as_str()) == open);
        let mut previous = std::mem::take(&mut self.cached);
        for name in names {
            let dir = rooms.dir().join(&name);
            if !dir.symlink_metadata().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let selected = open == Some(&name);
            let path = dir.join(LOG);
            if let Some((mark, details)) = previous.remove(&name)
                && if selected {
                    displayed == Some(mark) && opened.as_ref().is_some_and(|t| t.unchanged(&path))
                } else {
                    log_mark(&path).ok() == Some(mark)
                }
            {
                if selected {
                    self.open = opened.take();
                }
                self.cached.insert(name.clone(), (mark, details.clone()));
                snapshot.rows.push(RoomSummary {
                    name,
                    details: Ok(details),
                });
                continue;
            }
            let details = rooms
                .room(&name)
                .and_then(|room| {
                    let log = if selected {
                        let mut log = opened.take().unwrap_or_default();
                        let tail = Arc::make_mut(&mut log);
                        tail.refresh(&room)?;
                        tail.topic.clone_from(&room.setup.topic);
                        tail.turn_limit = room.setup.turn_limit;
                        self.open = Some(Arc::clone(&log));
                        snapshot.transcript = Some(Arc::clone(&log));
                        log
                    } else {
                        Arc::new(read_log(&room)?)
                    };
                    after_read();
                    let details = summarize(&name, &room.setup, &log.entries);
                    self.cached
                        .insert(name.clone(), (log.mark, details.clone()));
                    Ok(details)
                })
                .map_err(|e| printable(&e.to_string()));
            snapshot.rows.push(RoomSummary { name, details });
        }
        // Told anew each time: it comes with time, not with a change.
        let now = SystemTime::now();
        for row in &mut snapshot.rows {
            if let Ok(details) = &mut row.details
                && details.state.awaited().is_some()
            {
                let dir = rooms.dir().join(&row.name);
                details.left = left::since(&dir, details.last_at, now);
            }
        }
        snapshot.rows.sort_by(|a, b| a.name.cmp(&b.name));
        link(&mut snapshot.rows);
        Ok(snapshot)
    }
}

#[cfg(test)]
pub(crate) fn setup() -> Setup {
    use super::entry::Member;
    use crate::core::agent::AgentKind;
    Setup {
        turn_limit: 5,
        review: None,
        topic: "first\nsecond".into(),
        members: ["a", "b"]
            .into_iter()
            .map(|name| Member {
                name: name.into(),
                agent: AgentKind::Claude,
            })
            .collect(),
        rounds: 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::Write;

    fn entry(id: u64, kind: Kind) -> Entry {
        Entry {
            id,
            at: id + 10,
            from: "a".into(),
            kind,
            stance: None,
            text: "hello".into(),
        }
    }

    fn append(path: &std::path::Path, e: Entry) {
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .unwrap();
        writeln!(file, "{}", serde_json::to_string(&e).unwrap()).unwrap();
    }

    #[test]
    fn states_and_siblings() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = Rooms::at(dir.path().into());
        fs::write(dir.path().join("file"), "").unwrap();
        fs::create_dir(dir.path().join(".temp")).unwrap();
        for (name, count) in [("done", 3), ("due", 2), ("running", 1)] {
            let path = rooms.open_new(name, setup()).unwrap().dir.join(LOG);
            for id in 1..=count {
                append(
                    &path,
                    entry(id, if id == 3 { Kind::Summary } else { Kind::Say }),
                );
            }
        }
        let rows = List::default().scan(&rooms, None, None).unwrap().rows;
        assert_eq!(
            rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
            ["done", "due", "running"]
        );
        let details = |i: usize| rows[i].details.as_ref().unwrap();
        for (i, due) in [(0, false), (1, true)] {
            assert_eq!(
                details(i).state,
                State::Closed {
                    ending: Ending::OutOfRounds,
                    scribe: 0,
                    summary_due: due
                }
            );
            assert_eq!(details(i).has_summary, !due);
        }
        assert_eq!(
            details(2).state,
            State::Turn {
                speaker: 1,
                round: 1
            }
        );
        assert_eq!(details(2).topic, "first");
        assert_eq!(details(2).members, ["a", "b"]);
        assert_eq!(details(2).last_at, Some(11));
    }

    #[test]
    fn damaged_rooms_and_lines() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = Rooms::at(dir.path().into());
        let bad = rooms.open_new("bad", setup()).unwrap();
        fs::write(bad.dir.join("room.json"), "{").unwrap();
        let room = rooms.open_new("good", setup()).unwrap();
        let path = room.dir.join(LOG);
        fs::write(&path, b"bad\n").unwrap();
        append(&path, entry(1, Kind::Say));
        fs::OpenOptions::new()
            .append(true)
            .open(path)
            .unwrap()
            .write_all(b"{\"id\":2")
            .unwrap();
        let mut list = List::default();
        let rows = list.scan(&rooms, None, None).unwrap().rows;
        assert_eq!(rows.len(), 2);
        assert!(rows[0].details.is_err());
        assert_eq!(rows[1].details.as_ref().unwrap().count, 1);
        fs::write(
            bad.dir.join("room.json"),
            serde_json::to_vec(&setup()).unwrap(),
        )
        .unwrap();
        assert_eq!(
            list.scan(&rooms, None, None).unwrap().rows[0]
                .details
                .as_ref()
                .unwrap()
                .count,
            0
        );
    }

    #[test]
    fn no_folder_is_no_rooms_and_an_unreadable_one_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rooms");
        let rooms = Rooms::at(path.clone());
        let mut list = List::default();
        assert!(list.scan(&rooms, None, None).unwrap().rows.is_empty());
        rooms.open_new("r", setup()).unwrap();
        list.scan(&rooms, Some("r"), None).unwrap();
        let aside = dir.path().join("aside");
        fs::rename(&path, &aside).unwrap();
        fs::write(&path, "").unwrap();
        let said = format!("{:#}", list.scan(&rooms, None, None).err().unwrap());
        assert!(
            said.starts_with(&format!("cannot read {}: ", path.display())),
            "{said}"
        );
        // One failed look loses nothing that was read before.
        fs::remove_file(&path).unwrap();
        fs::rename(&aside, &path).unwrap();
        let again = list.read(&rooms, None, None, || panic!("read unchanged log"));
        assert_eq!(again.unwrap().rows.len(), 1);
        // A folder that is gone takes what was known of it along.
        fs::rename(&path, &aside).unwrap();
        assert!(list.scan(&rooms, None, None).unwrap().rows.is_empty());
        assert!(list.cached.is_empty());
    }

    #[test]
    fn append_after_read_and_reuse() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = Rooms::at(dir.path().into());
        let path = rooms.open_new("room", setup()).unwrap().dir.join(LOG);
        append(&path, entry(1, Kind::Say));
        let mut list = List::default();
        let first = list
            .read(&rooms, None, None, || append(&path, entry(2, Kind::Say)))
            .unwrap();
        assert_eq!(first.rows[0].details.as_ref().unwrap().count, 1);
        let next = list.scan(&rooms, None, None).unwrap();
        assert_eq!(next.rows[0].details.as_ref().unwrap().count, 2);
        let same = list
            .read(&rooms, None, None, || panic!("read unchanged log"))
            .unwrap();
        assert_eq!(same.rows, next.rows);
    }

    #[test]
    fn safe_fields() {
        let codes = "\x1b]52;c;aGk=\x07\x1b[2J\u{009b}\u{202e}";
        let mut setup = setup();
        setup.topic = format!("{codes}\nsecond");
        // A member like this would also fail setup validation on disk.
        setup.members[0].name = codes.into();
        let mut e = entry(1, Kind::Say);
        e.from = codes.into();
        let details = summarize("r", &setup, &[e]);
        let safe = "�]52;c;aGk=��[2J��";
        assert_eq!(details.topic, safe);
        assert_eq!(details.members[0], safe);
        assert_eq!(details.from.as_deref(), Some(safe));
    }

    #[test]
    fn the_open_log_grows_in_memory_and_tracks_replacement() {
        use super::super::tail::BYTES;
        let dir = tempfile::tempdir().unwrap();
        let rooms = Rooms::at(dir.path().into());
        let room = rooms
            .open_new(
                "r",
                Setup {
                    turn_limit: 14,
                    ..setup()
                },
            )
            .unwrap();
        let path = room.dir.join(LOG);
        let mut list = List::default();
        append(&path, entry(1, Kind::Say));
        let first = list
            .scan(&rooms, Some("r"), None)
            .unwrap()
            .transcript
            .unwrap();
        assert_eq!(first.topic, "first\nsecond");
        assert_eq!(first.turn_limit, 14);
        BYTES.set(0);
        let mut drop = entry(2, Kind::Dropped);
        drop.from = "b\u{202e}".into();
        append(&path, drop);
        let next = list.scan(&rooms, Some("r"), Some(first.mark)).unwrap();
        let log = next.transcript.unwrap();
        assert_eq!(log.entries.len(), 2);
        assert_eq!(first.entries.len(), 1);
        assert_eq!(BYTES.get() as u64, log.mark - first.mark);
        assert_eq!(next.rows[0].details.as_ref().unwrap().dropped, ["b�"]);
        let new = room.dir.join("replacement");
        let replaced = fs::read_to_string(&path).unwrap().replace("hello", "world");
        fs::write(&new, replaced).unwrap();
        fs::rename(new, &path).unwrap();
        let now = list.scan(&rooms, Some("r"), Some(log.mark)).unwrap();
        assert_eq!(now.transcript.unwrap().entries[0].text, "world");
        list.scan(&rooms, None, None).unwrap();
        assert!(list.open.is_none());
    }

    /// The room `r`, reviewed twice.
    fn reviewed(rooms: &Rooms) {
        use super::super::chain::reopen;
        use super::super::review::{By, Reason};
        rooms.open_new("r", setup()).unwrap();
        for name in ["r", "r.2", "r.3"] {
            let path = rooms.dir().join(name).join(LOG);
            append(&path, entry(1, Kind::Dropped));
            append(&path, entry(2, Kind::Summary));
            if name != "r.3" {
                let reason = Reason {
                    fact: "f".into(),
                    asked: None,
                    by: By::Person,
                };
                reopen(rooms, "r", reason).unwrap();
            }
        }
    }

    fn details(rows: &[RoomSummary]) -> BTreeMap<&str, &Details> {
        rows.iter()
            .filter_map(|row| Some((row.name.as_str(), row.details.as_ref().ok()?)))
            .collect()
    }

    #[test]
    fn a_review_has_the_first_topic_and_a_reviewed_room_names_the_next() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = Rooms::at(dir.path().join("rooms"));
        reviewed(&rooms);
        // A copy says of itself that it is r.2.
        let copy = rooms.dir().join("copy");
        fs::create_dir(&copy).unwrap();
        fs::copy(rooms.dir().join("r.2/room.json"), copy.join("room.json")).unwrap();
        let mut list = List::default();
        for look in ["read", "kept"] {
            let rows = list.scan(&rooms, None, None).unwrap().rows;
            let rows = details(&rows);
            for name in ["r", "r.2", "r.3"] {
                assert_eq!(rows[name].topic, "first", "{look} {name}");
            }
            assert_eq!(
                rows["r"].status(),
                "too few left · reviewed in r.2",
                "{look}"
            );
            assert_eq!(rows["r.2"].next.as_deref(), Some("r.3"), "{look}");
            assert_eq!(rows["r.3"].status(), "too few left", "{look}");
            assert!(rows["copy"].topic.starts_with("A review of the room r."));
        }
        // Gone or unreadable, the rest is told as it was.
        fs::remove_dir_all(rooms.dir().join("r")).unwrap();
        fs::write(rooms.dir().join("r.3/room.json"), "{").unwrap();
        let rows = List::default().scan(&rooms, None, None).unwrap().rows;
        let rows = details(&rows);
        assert!(rows["r.2"].topic.starts_with("A review of the room r."));
        assert_eq!(rows["r.2"].next, None);
    }

    #[test]
    fn telling_of_reviews_reads_each_log_once_and_an_unchanged_one_never() {
        use super::super::tail::BYTES;
        let dir = tempfile::tempdir().unwrap();
        let rooms = Rooms::at(dir.path().join("rooms"));
        reviewed(&rooms);
        let logs = ["r", "r.2", "r.3"].map(|name| rooms.room(name).unwrap().mark());
        let mut list = List::default();
        BYTES.set(0);
        list.scan(&rooms, None, None).unwrap();
        assert_eq!(BYTES.get() as u64, logs.iter().sum::<u64>());
        BYTES.set(0);
        list.scan(&rooms, None, None).unwrap();
        assert_eq!(BYTES.get(), 0);
    }

    #[test]
    fn a_folder_that_is_only_linked_here_is_not_listed() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = Rooms::at(dir.path().join("rooms"));
        let room = rooms.open_new("r", setup()).unwrap();
        std::os::unix::fs::symlink(&room.dir, rooms.dir().join("linked")).unwrap();
        let rows = List::default().scan(&rooms, None, None).unwrap().rows;
        assert_eq!(details(&rows).into_keys().collect::<Vec<_>>(), ["r"]);
    }

    #[test]
    fn only_a_room_that_is_over_says_what_it_decided() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = Rooms::at(dir.path().into());
        let of = |name: &str, kinds: &[(Kind, &str)]| {
            let path = rooms.open_new(name, setup()).unwrap().dir.join(LOG);
            for (id, (kind, text)) in (1..).zip(kinds) {
                let text = (*text).into();
                append(
                    &path,
                    Entry {
                        text,
                        ..entry(id, *kind)
                    },
                );
            }
        };
        let say = (Kind::Say, "hello");
        of("due", &[say, say]);
        of("done", &[say, say, (Kind::Summary, "# D\n- *it*\n")]);
        of(
            "twice",
            &[say, say, (Kind::Summary, "old"), (Kind::Summary, "new")],
        );
        of("empty", &[say, say, (Kind::Summary, "\n")]);
        // A summary in a room that goes on is no decision of it.
        of("goes-on", &[(Kind::Summary, "early")]);
        let rows = List::default().scan(&rooms, None, None).unwrap().rows;
        let rows = details(&rows);
        let decided = |name| rows[name].decision.as_deref();
        assert_eq!(decided("due"), None);
        assert_eq!(decided("done"), Some("*it*"));
        assert_eq!(decided("twice"), Some("new"));
        assert_eq!(decided("empty"), None);
        assert!(rows["goes-on"].state.awaited().is_some());
        assert_eq!(decided("goes-on"), None);
    }
}
