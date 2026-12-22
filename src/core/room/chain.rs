//! A room and the reviews opened of it, one after another: which rooms they
//! are, what of all they decided holds now, and the opening of the next.
//! Read from the rooms alone, nothing about the chain is kept beside them.

use anyhow::{Context, Result, anyhow, bail};

use super::entry::{Entry, Kind, Setup};
use super::review::{FIRST, Reason, Review, name_of, number_in, topic};
use super::store::{Room, Rooms};
use super::turns::{Ending, State, state};

/// Every room of one chain, oldest first.
#[derive(Debug, Clone)]
pub struct Chain {
    pub root: Room,
    /// The review with the number 2 and on, none left out.
    reviews: Vec<Room>,
}

/// What holds after the rooms of a chain.
#[derive(Debug, Clone)]
pub struct Standing {
    /// The last one that was summed up.
    pub decision: Option<Decision>,
    /// The rooms after it, oldest first.
    pub later: Vec<Undecided>,
}

#[derive(Debug, Clone)]
pub struct Decision {
    pub room: Room,
    pub summary: Entry,
    /// None where the log is damaged and no longer tells.
    pub ending: Option<Ending>,
}

/// A room with no summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Undecided {
    pub name: String,
    /// Whether one is still to come.
    pub open: bool,
}

impl Chain {
    /// The chain the room `name` is of, by whichever of its rooms. A room
    /// that is missing or does not follow the one before it is an error: an
    /// older decision would pass for the one that holds.
    pub fn of(rooms: &Rooms, name: &str) -> Result<Self> {
        let room = rooms.room(name)?;
        let names = rooms.names()?;
        let root = root_of(&room, &as_kept(&names, name))?;
        if !names.contains(&root) {
            return Err(missing(rooms, &root, &root));
        }
        let first = rooms.room(&root)?;
        if first.setup.review.is_some() {
            bail!("the room {root} is a review itself, so no chain of reviews begins with it")
        }
        let mut chain = Self {
            root: first,
            reviews: Vec::new(),
        };
        for (number, review) in reviews_of(rooms, &names, &root)? {
            chain.take(rooms, number, review)?;
        }
        Ok(chain)
    }

    /// Adds the review `number`, if it is the next.
    fn take(&mut self, rooms: &Rooms, number: u32, room: Room) -> Result<()> {
        let root = &self.root.name;
        if number != self.next_number() {
            return Err(missing(rooms, &name_of(root, self.next_number()), root));
        }
        let before = &self.newest().name;
        let follows = room.setup.review.as_ref().map(|review| &review.follows);
        if follows != Some(before) {
            bail!(
                "{} follows {} by its setup, and not {before}: the reviews of {root} do not \
                 fit together, so what holds now cannot be told",
                room.name,
                follows.map_or("nothing", String::as_str)
            )
        }
        self.reviews.push(room);
        Ok(())
    }

    /// The number of the review that would come next.
    fn next_number(&self) -> u32 {
        self.reviews.len() as u32 + FIRST
    }

    pub fn newest(&self) -> &Room {
        self.reviews.last().unwrap_or(&self.root)
    }

    /// The review opened of `room`, which is one of these.
    pub fn after(&self, room: &Room) -> Option<&Room> {
        let review = room.setup.review.as_ref();
        let at = review.map_or(0, |review| review.number.saturating_sub(FIRST) + 1);
        self.reviews.get(at as usize)
    }

    /// The rooms of the chain, oldest first.
    pub fn rooms(&self) -> impl Iterator<Item = &Room> {
        [&self.root].into_iter().chain(&self.reviews)
    }

    /// The chain as it was before `review`.
    pub fn before(mut self, review: &Review) -> Self {
        let earlier = review.number.saturating_sub(FIRST);
        self.reviews.truncate(earlier as usize);
        self
    }

    /// Reads the logs from the newest back, as far as the last summary.
    pub fn standing(&self) -> Result<Standing> {
        let mut later = Vec::new();
        let mut decision = None;
        for room in self.reviews.iter().rev().chain([&self.root]) {
            let entries = room.entries()?;
            decision = decided(room, &entries);
            if decision.is_some() {
                break;
            }
            later.push(Undecided {
                name: room.name.clone(),
                open: is_open(&room.setup, &entries),
            });
        }
        later.reverse();
        Ok(Standing { decision, later })
    }
}

/// Opens a room that is no review. Reviews left of an earlier room of that
/// name would be taken for its own, and what they decided for its decision.
pub fn open(rooms: &Rooms, name: &str, setup: Setup) -> Result<Room> {
    let names = rooms.names()?;
    // One that is still there is told of below.
    if !names.iter().any(|kept| kept == name) {
        let left = reviews_of(rooms, &names, name)?;
        if !left.is_empty() {
            let left: Vec<&str> = left.iter().map(|(_, room)| room.name.as_str()).collect();
            bail!(
                "reviews of an earlier room called {name} are still in {}: {}. What they \
                 decided would pass for the new room's: take another name, or move their \
                 folders elsewhere",
                rooms.dir().display(),
                left.join(", ")
            )
        }
    }
    rooms.open_new(name, setup)
}

/// Opens the next review of the chain the room `name` is of. Its members,
/// rounds and time for a turn are those of the newest room there, which has
/// to be over.
pub fn reopen(rooms: &Rooms, name: &str, reason: Reason) -> Result<Room> {
    let reason = reason.checked()?;
    let chain = finished(rooms, name)?;
    let newest = chain.newest();
    let root = &chain.root.name;
    let review = Review {
        root: root.clone(),
        number: chain.next_number(),
        follows: newest.name.clone(),
        fact: reason.fact,
        asked: reason.asked,
        by: reason.by,
    };
    let next = review.name();
    let setup = Setup {
        topic: topic(root),
        review: Some(review),
        ..newest.setup.clone()
    };
    rooms
        .open_new(&next, setup)
        .map_err(|error| in_the_way(rooms, &next, root).unwrap_or(error))
}

/// An error where `reopen` would refuse whatever the reason is, and why.
pub fn can_reopen(rooms: &Rooms, name: &str) -> Result<()> {
    finished(rooms, name).map(drop)
}

/// The chain the room `name` is of, whose newest room has to be over.
fn finished(rooms: &Rooms, name: &str) -> Result<Chain> {
    let chain = Chain::of(rooms, name)?;
    let newest = chain.newest();
    match is_open(&newest.setup, &newest.entries()?) {
        true => Err(unfinished(newest)),
        false => Ok(chain),
    }
}

/// Why the next review did not get its name, where a room has it: another
/// reopened the chain meanwhile, or the room is none of the chain.
fn in_the_way(rooms: &Rooms, name: &str, root: &str) -> Option<anyhow::Error> {
    let there = rooms.room(name).ok()?;
    Some(match belongs(&there, root) {
        true => unfinished(&there),
        false => anyhow!(
            "the next review of {root} would be called {name}, and that is another room, \
             no review of {root}: move its folder {} elsewhere",
            there.dir.display()
        ),
    })
}

fn unfinished(room: &Room) -> anyhow::Error {
    let name = &room.name;
    match room.setup.review {
        Some(_) => anyhow!(
            "{name} is a review that is not finished: go on with it by envai room start {name}"
        ),
        None => anyhow!(
            "{name} is still open, there is nothing to reopen: go on with it by \
             envai room start {name}, or add to it with envai room say {name}"
        ),
    }
}

fn missing(rooms: &Rooms, name: &str, root: &str) -> anyhow::Error {
    anyhow!(
        "the room {name} is missing from the reviews of {root}, so what holds now cannot be \
         told: put its folder back in {}",
        rooms.dir().display()
    )
}

/// The room's name as its folder has it: a disk that ignores case finds the
/// folder by another spelling too.
fn as_kept(names: &[String], name: &str) -> String {
    let same = |kept: &&String| kept.to_lowercase() == name.to_lowercase();
    match names.iter().any(|kept| kept == name) {
        true => name.into(),
        false => names.iter().find(same).map_or(name, |kept| kept).into(),
    }
}

/// The room the chain of `room`, whose folder is `name`, began with.
fn root_of(room: &Room, name: &str) -> Result<String> {
    let Some(review) = &room.setup.review else {
        return Ok(name.into());
    };
    if review.name() != name {
        bail!(
            "{name} is {} by its setup: its folder was renamed or copied",
            review.name()
        )
    }
    Ok(review.root.clone())
}

/// The reviews of `root` among `names`, by number.
fn reviews_of(rooms: &Rooms, names: &[String], root: &str) -> Result<Vec<(u32, Room)>> {
    let mut found = Vec::new();
    for (number, name) in numbered(names, root) {
        let room = rooms
            .room(name)
            .with_context(|| format!("cannot tell whether {name} is a review of {root}"))?;
        if belongs(&room, root) {
            found.push((number, room));
        }
    }
    Ok(found)
}

/// Those of `names` that have the form of a review of `root`, by number.
fn numbered<'a>(names: &'a [String], root: &str) -> Vec<(u32, &'a str)> {
    let numbered = |name: &'a String| Some((number_in(name, root)?, name.as_str()));
    let mut found: Vec<_> = names.iter().filter_map(numbered).collect();
    found.sort_unstable();
    found
}

/// Whether `room` says of itself that it is the review its name says.
fn belongs(room: &Room, root: &str) -> bool {
    let review = room.setup.review.as_ref();
    review.is_some_and(|review| review.root == root && review.name() == room.name)
}

fn is_open(setup: &Setup, entries: &[Entry]) -> bool {
    state(setup, entries).awaited().is_some()
}

fn decided(room: &Room, entries: &[Entry]) -> Option<Decision> {
    let summary = entries.iter().rfind(|entry| entry.kind == Kind::Summary)?;
    let ending = match state(&room.setup, entries) {
        State::Closed { ending, .. } => Some(ending),
        State::Turn { .. } => None,
    };
    Some(Decision {
        room: room.clone(),
        summary: summary.clone(),
        ending,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::room::entry::Stance;
    use crate::core::room::floor::{drop_awaited, post};
    use crate::core::room::list::setup;
    use crate::core::room::review::By;
    use std::fs;
    use std::path::Path;

    fn reason() -> Reason {
        Reason {
            fact: "a new fact".into(),
            asked: None,
            by: By::Person,
        }
    }

    /// Both members agree and the first sums up.
    fn settle(room: &Room, summary: &str) {
        for (name, text) in [("a", "yes"), ("b", "yes"), ("a", summary)] {
            post(room, name, text, Stance::Agree).unwrap();
        }
    }

    fn drop_next(room: &Room) {
        let now = state(&room.setup, &room.entries().unwrap());
        assert!(drop_awaited(room, &now, "no limit left").unwrap());
    }

    /// The room `r`, decided and reopened until it has `reviews` reviews,
    /// each decided too.
    fn decided_rooms(dir: &Path, reviews: u32) -> Rooms {
        let rooms = Rooms::at(dir.join("rooms"));
        settle(&rooms.open_new("r", setup()).unwrap(), "decision 1");
        for number in FIRST..FIRST + reviews {
            let review = reopen(&rooms, "r", reason()).unwrap();
            settle(&review, &format!("decision {number}"));
        }
        rooms
    }

    fn names(chain: &Chain) -> Vec<&str> {
        chain.rooms().map(|room| room.name.as_str()).collect()
    }

    /// The setup of the room `name` changed by `change`, as by another hand.
    fn rewrite(rooms: &Rooms, name: &str, change: impl FnOnce(&mut serde_json::Value)) {
        let file = rooms.dir().join(name).join("room.json");
        let mut setup = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        change(&mut setup);
        fs::write(file, setup.to_string()).unwrap();
    }

    fn refused(rooms: &Rooms, name: &str) -> String {
        format!("{:#}", Chain::of(rooms, name).unwrap_err())
    }

    fn holds(rooms: &Rooms, name: &str) -> (String, Vec<Undecided>) {
        let standing = Chain::of(rooms, name).unwrap().standing().unwrap();
        (standing.decision.unwrap().summary.text, standing.later)
    }

    #[test]
    fn the_whole_chain_is_found_from_any_of_its_rooms() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = decided_rooms(dir.path(), 10);
        for name in ["r", "r.2", "r.11"] {
            let chain = Chain::of(&rooms, name).unwrap();
            assert_eq!(names(&chain)[..3], ["r", "r.2", "r.3"]);
            assert_eq!(names(&chain)[8..], ["r.9", "r.10", "r.11"]);
            assert_eq!(chain.newest().name, "r.11");
        }
        assert_eq!(holds(&rooms, "r.2"), ("decision 11".into(), vec![]));
    }

    #[test]
    fn a_review_takes_after_the_newest_room_and_leaves_it_as_it_was() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = Rooms::at(dir.path().into());
        let kept = Setup {
            turn_limit: 9,
            rounds: 4,
            ..setup()
        };
        let first = rooms.open_new("r", kept.clone()).unwrap();
        drop_next(&first);
        post(&first, "b", "decision 1", Stance::Agree).unwrap();
        let files = || {
            let read = |file: &str| fs::read(first.dir.join(file)).unwrap();
            (read("room.json"), read("log.jsonl"))
        };
        let before = files();
        let review = reopen(&rooms, "r", reason()).unwrap();
        assert_eq!(files(), before);
        assert_eq!(review.name, "r.2");
        let Setup {
            topic,
            members,
            rounds,
            turn_limit,
            review,
        } = rooms.room("r.2").unwrap().setup;
        assert!(topic.contains("room r.") && !topic.contains("fact"));
        assert_eq!(
            (members, rounds, turn_limit),
            (kept.members, kept.rounds, kept.turn_limit)
        );
        let expected = Review {
            root: "r".into(),
            number: 2,
            follows: "r".into(),
            fact: "a new fact".into(),
            asked: None,
            by: By::Person,
        };
        assert_eq!(review, Some(expected));
        settle(&rooms.room("r.2").unwrap(), "decision 2");
        let third = reopen(&rooms, "r", reason()).unwrap().setup.review.unwrap();
        assert_eq!((third.number, third.follows.as_str()), (3, "r.2"));
    }

    #[test]
    fn a_root_that_ends_as_a_review_does_is_a_root() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = decided_rooms(dir.path(), 0);
        settle(&rooms.open_new("r.2", setup()).unwrap(), "another matter");
        assert_eq!(reopen(&rooms, "r.2", reason()).unwrap().name, "r.2.2");
        assert_eq!(names(&Chain::of(&rooms, "r").unwrap()), ["r"]);
        assert_eq!(
            names(&Chain::of(&rooms, "r.2.2").unwrap()),
            ["r.2", "r.2.2"]
        );
    }

    #[test]
    fn a_long_root_is_reopened_in_latin_and_in_cyrillic() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = Rooms::at(dir.path().into());
        for root in ["discussion-of-the-names1", "обговорення-назв-команд1"] {
            settle(&rooms.open_new(root, setup()).unwrap(), "first");
            let review = reopen(&rooms, root, reason()).unwrap();
            settle(&review, "second");
            let third = reopen(&rooms, &review.name, reason()).unwrap();
            assert_eq!(
                names(&Chain::of(&rooms, root).unwrap()),
                [root, &review.name, &third.name]
            );
            assert_eq!(holds(&rooms, &third.name).0, "second");
        }
    }

    #[test]
    fn of_two_reopenings_at_once_one_is_and_the_other_is_told_of_it() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = Rooms::at(dir.path().into());
        let at_once = std::sync::Barrier::new(4);
        for round in 0..25 {
            let name = format!("r{round}");
            settle(&rooms.open_new(&name, setup()).unwrap(), "decided");
            let opened: Vec<_> = std::thread::scope(|scope| {
                let open = || {
                    scope.spawn(|| {
                        at_once.wait();
                        reopen(&rooms, &name, reason())
                    })
                };
                let running: Vec<_> = (0..4).map(|_| open()).collect();
                running.into_iter().map(|one| one.join().unwrap()).collect()
            });
            assert_eq!(opened.iter().flatten().count(), 1);
            for error in opened.iter().filter_map(|it| it.as_ref().err()) {
                let error = error.to_string();
                assert!(
                    error.contains(&format!("envai room start {name}.2")),
                    "{error}"
                );
            }
        }
    }

    #[test]
    fn who_lost_the_name_is_told_what_has_it() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = decided_rooms(dir.path(), 0);
        assert!(in_the_way(&rooms, "r.2", "r").is_none());
        reopen(&rooms, "r", reason()).unwrap();
        let pending = in_the_way(&rooms, "r.2", "r").unwrap().to_string();
        assert!(pending.contains("r.2 is a review that is not finished"));
        let other = in_the_way(&rooms, "r", "r").unwrap().to_string();
        assert!(other.contains("another room"), "{other}");
    }

    #[test]
    fn a_strangers_room_is_none_of_the_chain_and_stops_the_next_review() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = decided_rooms(dir.path(), 1);
        settle(&rooms.open_new("r.3", setup()).unwrap(), "a stranger's");
        let refused = |rooms: &Rooms| reopen(rooms, "r", reason()).unwrap_err().to_string();
        assert_eq!(holds(&rooms, "r"), ("decision 2".into(), vec![]));
        assert!(refused(&rooms).contains("would be called r.3, and that is another room"));
        // Another chain's, and one of this chain under a name it does not have.
        for (root, number) in [("q", 3), ("r", 4)] {
            rewrite(&rooms, "r.3", |setup| {
                setup["review"] = serde_json::json!({ "root": root, "number": number,
                    "follows": "r.2", "fact": "f", "by": "person" });
            });
            assert_eq!(holds(&rooms, "r"), ("decision 2".into(), vec![]));
            assert!(refused(&rooms).contains("r.3, and that is another room"));
        }
    }

    #[test]
    fn two_roots_whose_reviews_share_a_name_are_not_one_chain() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = Rooms::at(dir.path().into());
        let (long, short) = ("discussion-of-the-names1", "discussion-of-t-905000");
        for root in [long, short] {
            settle(&rooms.open_new(root, setup()).unwrap(), root);
        }
        let review = reopen(&rooms, long, reason()).unwrap();
        assert_eq!(review.name, name_of(short, 2));
        settle(&review, "of the long one");
        assert_eq!(holds(&rooms, short), (short.into(), vec![]));
        let error = reopen(&rooms, short, reason()).unwrap_err().to_string();
        assert!(error.contains("that is another room"), "{error}");
    }

    #[test]
    fn a_room_gone_from_the_chain_is_named_and_no_older_decision_told() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = decided_rooms(dir.path(), 2);
        let away = |name: &str| (rooms.dir().join(name), dir.path().join("away"));
        for gone in ["r.2", "r"] {
            let (there, away) = away(gone);
            fs::rename(&there, &away).unwrap();
            let error = refused(&rooms, "r.3");
            assert!(error.contains(&format!("the room {gone} is missing")));
            assert!(reopen(&rooms, "r.3", reason()).is_err());
            fs::rename(&away, &there).unwrap();
        }
        assert!(Chain::of(&rooms, "r").is_ok());
    }

    #[test]
    fn a_review_that_follows_another_room_breaks_the_chain() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = decided_rooms(dir.path(), 2);
        rewrite(&rooms, "r.3", |setup| {
            setup["review"]["follows"] = "r".into();
        });
        let error = refused(&rooms, "r");
        assert!(
            error.contains("r.3 follows r by its setup, and not r.2"),
            "{error}"
        );
    }

    #[test]
    fn a_path_in_a_setup_is_never_followed() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = decided_rooms(dir.path(), 1);
        // A room outside, which a path followed would find.
        fs::create_dir(dir.path().join("x")).unwrap();
        fs::copy(
            rooms.dir().join("r/room.json"),
            dir.path().join("x/room.json"),
        )
        .unwrap();
        for field in ["root", "follows"] {
            let mut kept = serde_json::Value::Null;
            rewrite(&rooms, "r.2", |setup| {
                kept = setup["review"][field].take();
                setup["review"][field] = "../x".into();
            });
            for name in ["r", "r.2"] {
                let error = refused(&rooms, name);
                assert!(error.contains("'../x' cannot be a name"), "{error}");
            }
            rewrite(&rooms, "r.2", |setup| setup["review"][field] = kept);
        }
        assert!(Chain::of(&rooms, "r.2").is_ok());
    }

    #[test]
    fn a_review_that_cannot_be_read_is_named() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = decided_rooms(dir.path(), 1);
        fs::write(rooms.dir().join("r.2/room.json"), "{").unwrap();
        let error = refused(&rooms, "r");
        assert!(
            error.contains("cannot tell whether r.2 is a review of r"),
            "{error}"
        );
    }

    #[test]
    fn a_renamed_review_and_a_root_that_is_a_review_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = decided_rooms(dir.path(), 1);
        fs::rename(rooms.dir().join("r.2"), rooms.dir().join("copy")).unwrap();
        let error = refused(&rooms, "copy");
        assert!(error.contains("copy is r.2 by its setup"), "{error}");
        fs::rename(rooms.dir().join("copy"), rooms.dir().join("r.2")).unwrap();
        rewrite(&rooms, "r", |setup| {
            setup["review"] = serde_json::json!({ "root": "q", "number": 2,
                "follows": "q", "fact": "f", "by": "person" });
        });
        let error = refused(&rooms, "r.2");
        assert!(error.contains("the room r is a review itself"), "{error}");
    }

    #[test]
    fn a_pending_review_leaves_the_decision_and_is_the_one_to_go_on_with() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = decided_rooms(dir.path(), 0);
        let review = reopen(&rooms, "r", reason()).unwrap();
        let pending = Undecided {
            name: "r.2".into(),
            open: true,
        };
        assert_eq!(holds(&rooms, "r"), ("decision 1".into(), vec![pending]));
        // Agreed, but its summary is still owed.
        for name in ["a", "b"] {
            let error = reopen(&rooms, "r", reason()).unwrap_err().to_string();
            assert!(error.contains("envai room start r.2"), "{error}");
            post(&review, name, "yes", Stance::Agree).unwrap();
        }
        assert!(reopen(&rooms, "r", reason()).is_err());
        post(&review, "a", "decision 2", Stance::Agree).unwrap();
        assert!(reopen(&rooms, "r", reason()).is_ok());
    }

    #[test]
    fn a_first_room_still_open_is_not_reopened() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = Rooms::at(dir.path().into());
        rooms.open_new("r", setup()).unwrap();
        let error = reopen(&rooms, "r", reason()).unwrap_err().to_string();
        assert!(
            error.contains("r is still open") && error.contains("envai room start r,"),
            "{error}"
        );
        let standing = Chain::of(&rooms, "r").unwrap().standing().unwrap();
        assert!(standing.decision.is_none() && standing.later[0].open);
    }

    #[test]
    fn a_review_that_ended_with_no_summary_decides_nothing_and_may_be_followed() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = decided_rooms(dir.path(), 0);
        let review = reopen(&rooms, "r", reason()).unwrap();
        drop_next(&review);
        drop_next(&review);
        reopen(&rooms, "r", reason()).unwrap();
        let later = [("r.2", false), ("r.3", true)].map(|(name, open)| Undecided {
            name: name.into(),
            open,
        });
        assert_eq!(holds(&rooms, "r"), ("decision 1".into(), later.to_vec()));
    }

    #[test]
    fn how_a_decision_was_reached_is_told_from_its_log() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = decided_rooms(dir.path(), 0);
        let ending = |name: &str| {
            let standing = Chain::of(&rooms, name).unwrap().standing().unwrap();
            standing.decision.unwrap().ending
        };
        assert_eq!(ending("r"), Some(Ending::Consensus));
        let alone = rooms.open_new("alone", setup()).unwrap();
        drop_next(&alone);
        post(&alone, "b", "mine", Stance::Agree).unwrap();
        assert_eq!(ending("alone"), Some(Ending::TooFewLeft));
        // The turns lost from the log, the summary left.
        let log = rooms.dir().join("r/log.jsonl");
        let text = fs::read_to_string(&log).unwrap();
        fs::write(&log, format!("{}\n", text.lines().last().unwrap())).unwrap();
        assert_eq!(ending("r"), None);
    }

    #[test]
    fn a_chain_before_a_review_has_only_what_came_earlier() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = decided_rooms(dir.path(), 2);
        let before = |name: &str| {
            let review = rooms.room(name).unwrap().setup.review.unwrap();
            let chain = Chain::of(&rooms, name).unwrap().before(&review);
            chain.standing().unwrap().decision.unwrap().summary.text
        };
        assert_eq!(before("r.2"), "decision 1");
        assert_eq!(before("r.3"), "decision 2");
    }

    #[test]
    fn a_room_is_known_by_the_name_of_its_folder() {
        let names = ["plan", "Plan.2"].map(String::from);
        assert_eq!(as_kept(&names, "plan"), "plan");
        assert_eq!(as_kept(&names, "PLAN"), "plan");
        assert_eq!(as_kept(&names, "other"), "other");
        let both = ["Plan", "plan"].map(String::from);
        assert_eq!(as_kept(&both, "plan"), "plan");
    }

    #[test]
    fn the_review_opened_of_each_room_is_found() {
        let dir = tempfile::tempdir().unwrap();
        let chain = Chain::of(&decided_rooms(dir.path(), 2), "r").unwrap();
        let after = |at: usize| {
            let room = chain.rooms().nth(at).unwrap();
            chain.after(room).map(|next| next.name.as_str())
        };
        assert_eq!(
            [after(0), after(1), after(2)],
            [Some("r.2"), Some("r.3"), None]
        );
    }

    #[test]
    fn no_room_is_opened_to_which_reviews_of_an_earlier_one_would_pass() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = decided_rooms(dir.path(), 2);
        let refused = |name: &str| format!("{:#}", open(&rooms, name, setup()).unwrap_err());
        assert_eq!(refused("r"), "there is a room called r already");
        fs::remove_dir_all(rooms.dir().join("r")).unwrap();
        let left = refused("r");
        assert!(
            left.contains("earlier room called r are still in"),
            "{left}"
        );
        assert!(left.contains(": r.2, r.3. What they decided"), "{left}");
        assert!(left.contains("take another name, or move"), "{left}");
        assert!(!rooms.dir().join("r").exists());
        open(&rooms, "other", setup()).unwrap();

        // What cannot be read may be one.
        let kept = rooms.dir().join("r.2/room.json");
        fs::write(&kept, "{").unwrap();
        let unclear = refused("r");
        assert!(unclear.contains("cannot tell whether r.2 is"), "{unclear}");

        for name in ["r.2", "r.3"] {
            fs::rename(rooms.dir().join(name), dir.path().join(name)).unwrap();
        }
        // A room that is no review stands in nobody's way.
        open(&rooms, "r.2", setup()).unwrap();
        open(&rooms, "r", setup()).unwrap();
    }

    #[test]
    fn the_first_room_ever_is_opened() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = Rooms::at(dir.path().join("none/yet"));
        open(&rooms, "r", setup()).unwrap();
        let bad = open(&rooms, "../r", setup()).unwrap_err().to_string();
        assert!(bad.contains("cannot be a name"), "{bad}");
    }

    #[test]
    fn a_room_can_be_reopened_once_the_newest_of_its_chain_is_over() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = decided_rooms(dir.path(), 1);
        can_reopen(&rooms, "r").unwrap();
        can_reopen(&rooms, "r.2").unwrap();
        assert!(!rooms.dir().join("r.3").exists(), "it only asks");
        reopen(&rooms, "r", reason()).unwrap();
        for name in ["r", "r.3"] {
            let asked = can_reopen(&rooms, name).unwrap_err().to_string();
            let refused = reopen(&rooms, name, reason()).unwrap_err().to_string();
            assert_eq!(asked, refused);
            assert!(
                asked.contains("r.3 is a review that is not finished"),
                "{asked}"
            );
        }
        assert!(can_reopen(&rooms, "nowhere").is_err());
    }
}
