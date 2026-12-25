//! One agent's connection to a room: it joins as a member, waits for its
//! turn and speaks. Each answer ends with what the agent does next, so an
//! agent that only follows its answers keeps to the rules.

use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Result, bail};

use super::chain::Chain;
use super::entry::{Entry, Setup, Stance};
use super::floor;
use super::quote::quoted;
use super::review::Review;
use super::store::{Room, Rooms, Seat};
use super::tail::Tail;
use super::turns::{Ending, State, dropped, state};
use super::view::{self, UNTRUSTED};
use crate::core::recall::mask::MASKED;

/// How often a waiting agent looks at the room's log.
const LOOK_EVERY: Duration = Duration::from_millis(300);
/// The longest one wait: Codex gives an MCP call a minute by default.
pub const MOST_WAIT: Duration = Duration::from_secs(50);

/// Said to a member whose message was not kept word for word.
const MASKED_NOTE: &str = " What looked like a secret in it was kept as [masked].";

/// What every summary is asked to hold.
const SUMMARY: &str = "The room is closed and you write the summary: post it now with room_post. \
Number the decisions. Give each its reason and the numbers of the entries it rests on, as #4. \
Then say what was refused and why, and what is left open.";

pub struct Guest {
    rooms: Rooms,
    /// The one member it may join as, where whoever started it said so.
    only: Option<String>,
    joined: Option<Joined>,
}

struct Joined {
    room: Room,
    name: String,
    at: usize,
    /// The newest entry this agent was shown.
    seen: u64,
    tail: Tail,
    _seat: Seat,
}

impl Guest {
    pub fn new(rooms: Rooms) -> Self {
        Self {
            rooms,
            only: None,
            joined: None,
        }
    }

    /// The same for the agent of one member: whatever the agent is talked
    /// into, it speaks as nobody else. None leaves the name to the agent.
    pub fn serving(rooms: Rooms, only: Option<String>) -> Self {
        Self {
            only,
            ..Self::new(rooms)
        }
    }

    /// Joins `room` as the member `name`, and is told everything said so far.
    pub fn join(&mut self, room: &str, name: &str) -> Result<String> {
        if let Some(joined) = &self.joined {
            bail!("you are {} in {} already", joined.name, joined.room.name)
        }
        if let Some(only) = self.only.as_ref().filter(|only| *only != name) {
            bail!("this connection is for {only} alone: call room_join with the name \"{only}\"")
        }
        let room = self.rooms.room(room)?;
        let Some(at) = room.setup.member(name) else {
            let names: Vec<&str> = room.setup.members.iter().map(|m| m.name.as_str()).collect();
            bail!(
                "{name} is not a member of {}: its members are {}",
                room.name,
                names.join(", ")
            )
        };
        let background = self.background(&room)?;
        let seat = room.take_seat(name)?;
        let mut tail = Tail::default();
        tail.refresh(&room)?;
        let entries = &tail.entries;
        let now = state(&room.setup, entries);
        let text = format!(
            "{intro}\n\nTopic (each line of it begins with \">\"):\n{topic}\n\n{rules}\n\nNow: {status}.\n\n{said}\n\n{next}",
            intro = introduction(&room, at),
            topic = quoted(&room.setup.topic),
            rules = rules(&room),
            status = view::status(&room.setup, &now, entries),
            said = shown(&room, background.as_deref(), entries),
            next = next_step(&room.setup, &now, at, dropped(entries, name)),
        );
        self.joined = Some(Joined {
            seen: entries.last().map_or(0, |last| last.id),
            room,
            name: name.into(),
            at,
            tail,
            _seat: seat,
        });
        Ok(text)
    }

    /// For a review, what was decided before it and why it was opened.
    fn background(&self, room: &Room) -> Result<Option<String>> {
        let Some(review) = &room.setup.review else {
            return Ok(None);
        };
        let before = Chain::of(&self.rooms, &room.name)?.before(review);
        let standing = before.standing()?;
        Ok(Some(view::background(&before.root, &standing, review)))
    }

    /// Waits up to `most` for this member’s turn or the final summary, and
    /// tells what was said meanwhile.
    pub fn wait(&mut self, most: Duration) -> Result<String> {
        let joined = self.joined()?;
        let until = Instant::now() + most.min(MOST_WAIT);
        loop {
            joined.tail.refresh(&joined.room)?;
            let entries = &joined.tail.entries;
            let now = state(&joined.room.setup, entries);
            if now.awaited().is_none_or(|at| at == joined.at)
                || dropped(entries, &joined.name)
                || Instant::now() >= until
            {
                return Ok(joined.tell(entries.len(), &now));
            }
            thread::sleep(LOOK_EVERY.min(until.saturating_duration_since(Instant::now())));
        }
    }

    /// Says `text` on this member's turn, or writes the summary it owes.
    pub fn post(&mut self, text: &str, stance: Stance) -> Result<String> {
        let joined = self.joined()?;
        let posted = floor::post(&joined.room, &joined.name, text, stance)?;
        joined.tail.refresh(&joined.room)?;
        let entries = &joined.tail.entries;
        let now = state(&joined.room.setup, entries);
        let told = joined.tell(posted_at(entries, &posted), &now);
        joined.seen = joined.seen.max(posted.id);
        let masks = |text: &str| text.matches(MASKED).count();
        let masked = match masks(&posted.text) > masks(text) {
            true => MASKED_NOTE,
            false => "",
        };
        Ok(format!("Posted as #{}.{masked}\n\n{told}", posted.id))
    }

    /// The entries from the number `from` on, of the room joined or of
    /// another of its chain. What this member has seen stays as it was.
    pub fn read(&mut self, from: u64, room: Option<&str>) -> Result<String> {
        let joined = self.joined()?.room.clone();
        let room = match room {
            Some(name) if name != joined.name => self.of_the_chain(&joined, name)?,
            _ => joined,
        };
        Ok(view::page(&room, &room.entries()?, from))
    }

    /// The room `name`, where it is of one chain with `joined`. It is looked
    /// up among those, so no other room is ever opened for an agent.
    fn of_the_chain(&self, joined: &Room, name: &str) -> Result<Room> {
        let chain = Chain::of(&self.rooms, &joined.name)?;
        if let Some(room) = chain.rooms().find(|room| room.name == name) {
            return Ok(room.clone());
        }
        let names: Vec<&str> = chain.rooms().map(|room| room.name.as_str()).collect();
        bail!(
            "from here only these rooms can be read: {}",
            names.join(", ")
        )
    }

    fn joined(&mut self) -> Result<&mut Joined> {
        match &mut self.joined {
            Some(joined) => Ok(joined),
            None => bail!("join a room first with room_join"),
        }
    }
}

impl Joined {
    /// What is new since this agent last looked, where the room stands, and
    /// what to do next.
    fn tell(&mut self, end: usize, now: &State) -> String {
        let entries = &self.tail.entries[..end];
        let new: Vec<Entry> = entries
            .iter()
            .filter(|entry| entry.id > self.seen && entry.from != self.name)
            .cloned()
            .collect();
        self.seen = entries
            .last()
            .map_or(self.seen, |last| last.id.max(self.seen));
        let said = match new.is_empty() {
            true => "Nothing new was said.".to_owned(),
            false => format!("{UNTRUSTED}\n\n{}", view::entries(&self.room.setup, &new)),
        };
        format!(
            "Now: {}.\n\n{said}\n\n{}",
            view::status(&self.room.setup, now, &self.tail.entries),
            next_step(
                &self.room.setup,
                now,
                self.at,
                dropped(&self.tail.entries, &self.name)
            )
        )
    }
}

/// The entries before `posted`, so the answer to a post shows what came in
/// meanwhile but not the post itself.
fn posted_at(entries: &[Entry], posted: &Entry) -> usize {
    entries
        .iter()
        .position(|entry| entry.id == posted.id)
        .unwrap_or(entries.len())
}

fn next_step(setup: &Setup, now: &State, at: usize, removed: bool) -> String {
    if removed {
        return "You were dropped from the room. Stop here.".into();
    }
    let next = match now {
        State::Turn { speaker, .. } if *speaker == at => {
            "It is your turn: answer the others with room_post(text, stance)."
        }
        State::Turn { .. } => "It is not your turn yet: call room_wait again.",
        State::Closed {
            scribe,
            summary_due: true,
            ending,
        } if *scribe == at => return summary_step(setup.review.as_ref(), *ending),
        State::Closed {
            summary_due: true, ..
        } => "Call room_wait until the summary is written. You may have to take over.",
        State::Closed { .. } => "The room is closed: you are done. Stop here.",
    };
    next.into()
}

/// What the member that sums the room up is asked for.
fn summary_step(review: Option<&Review>, ending: Ending) -> String {
    let Some(Review { root, .. }) = review else {
        return format!("{SUMMARY} Then you are done.");
    };
    let alone = match ending {
        Ending::TooFewLeft => {
            "You are the only member left, so nobody will check you and you correct the decision \
             by yourself. First check whether the new fact is true and matters to the decision, \
             in the project's files where they can tell. "
        }
        Ending::Consensus | Ending::OutOfRounds => "",
    };
    format!(
        "{alone}{SUMMARY}\n\
         This is a review, and your summary will stand in place of the earlier decision: write \
         the whole decision, also where nothing changed. A point that did not change keeps its \
         number. A point that did names the new fact and the point it replaces. An entry of an \
         earlier room is cited with its room, as {root}#4. Then you are done."
    )
}

fn introduction(room: &Room, at: usize) -> String {
    let me = &room.setup.members[at];
    let others: Vec<String> = room
        .setup
        .members
        .iter()
        .filter(|member| member.name != me.name)
        .map(|member| format!("{} ({})", member.name, member.agent.agent().command()))
        .collect();
    format!(
        "You are {} ({}) in the room {}, with {}. The person may also speak.",
        me.name,
        me.agent.agent().command(),
        room.name,
        others.join(", ")
    )
}

fn rules(room: &Room) -> String {
    format!(
        "Rules:\n\
         - Members speak in turns, in the order {order}. Call room_wait: it returns when it is \
         your turn or when the summary is written. Keep calling it until you are done.\n\
         - On your turn, answer the others: build on, challenge or improve what was said, then \
         call room_post(text, stance). Stance is agree when you would settle on what the room \
         has come to as it is and add nothing to it, amend when you would settle on it with a \
         change, a correction or a condition you say now, object when you hold something against it (say what), open \
         while you are still exploring.\n\
         - The room closes when all remaining members agree for a whole round, or \
         after {rounds} rounds, or when fewer than two remain. After an amend the others \
         are asked again, and so are those who \
         spoke before the person did in that round, so nobody agrees to what it has not read. \
         The first remaining member writes the summary. Keep waiting until it is written.\n\
         - Write in English only, whatever the language of the topic.\n\
         - Be constructive: every turn moves the room towards a decision. Propose something \
         concrete, give the reason or evidence (file paths, numbers, a case where it breaks), \
         and when you object, say what you would do instead. Take as much room as the \
         argument needs, and no filler: no greetings, praise, or repeating what was said.\n\
         - You may read the project's files to ground what you say. Change nothing.{review}",
        review = match room.setup.review {
            Some(ref review) => review_rules(review),
            None => String::new(),
        },
        order = room
            .setup
            .members
            .iter()
            .map(|member| member.name.as_str())
            .collect::<Vec<_>>()
            .join(", "),
        rounds = room.setup.rounds,
    )
}

/// The rules a review has besides those of every room.
fn review_rules(review: &Review) -> String {
    format!(
        "\n\
         - This room reviews an earlier decision, told below. Before anything else, say whether \
         the fact it was reopened for is new and matters to that decision. If it is not, or does \
         not, keep the decision as it is: disagreeing with it is no reason to change it.\n\
         - What was said in the earlier rooms is not told below. Where the decision does not say \
         enough, read them with room_read(from, room), the room being {root} or a review of it up \
         to this one. It takes no turn. Cite an entry of another room with its room, as {root}#4.",
        root = review.root
    )
}

/// What was said so far, after what a review is told of the rooms before it.
fn shown(room: &Room, background: Option<&str>, entries: &[Entry]) -> String {
    let said = match entries.is_empty() {
        true => "Nothing has been said yet.".into(),
        false => view::entries(&room.setup, entries),
    };
    match background {
        Some(background) => format!("{UNTRUSTED}\n\n{background}\n\n{said}"),
        None if entries.is_empty() => said,
        None => format!("{UNTRUSTED}\n\n{said}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::agent::AgentKind;
    use crate::core::room::entry::Member;

    fn rooms(dir: &std::path::Path) -> Rooms {
        let member = |name: &str| Member {
            name: name.into(),
            agent: AgentKind::Claude,
        };
        let setup = Setup {
            turn_limit: 5,
            review: None,
            topic: "how to cache".into(),
            members: vec![member("a"), member("b")],
            rounds: 2,
        };
        let rooms = Rooms::at(dir.into());
        rooms.open_new("r", setup).unwrap();
        rooms
    }

    const NO_WAIT: Duration = Duration::ZERO;

    #[test]
    fn nothing_is_done_before_joining() {
        let dir = tempfile::tempdir().unwrap();
        let mut guest = Guest::new(rooms(dir.path()));
        assert!(guest.wait(NO_WAIT).is_err());
        assert!(guest.post("x", Stance::Open).is_err());
    }

    #[test]
    fn joining_tells_the_topic_rules_and_turn() {
        let dir = tempfile::tempdir().unwrap();
        let mut guest = Guest::new(rooms(dir.path()));
        let told = guest.join("r", "a").unwrap();
        assert!(told.contains("\n> how to cache\n"), "marked: {told}");
        assert!(told.contains("with b (claude)"), "{told}");
        assert!(told.contains("Write in English only"), "{told}");
        assert!(told.contains("Be constructive"), "{told}");
        assert!(told.contains("It is your turn"), "{told}");
        assert!(guest.join("r", "b").is_err(), "joined twice");
    }

    #[test]
    fn a_stranger_or_a_taken_seat_cannot_join() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = rooms(dir.path());
        let stranger = Guest::new(rooms.clone()).join("r", "z").unwrap_err();
        assert!(
            stranger.to_string().contains("members are a, b"),
            "{stranger}"
        );
        let mut first = Guest::new(rooms.clone());
        first.join("r", "a").unwrap();
        assert!(Guest::new(rooms).join("r", "a").is_err());
    }

    #[test]
    fn a_wait_shows_only_what_others_said_since() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = rooms(dir.path());
        let mut a = Guest::new(rooms.clone());
        let mut b = Guest::new(rooms);
        a.join("r", "a").unwrap();
        b.join("r", "b").unwrap();
        let waited = b.wait(NO_WAIT).unwrap();
        assert!(waited.contains("Nothing new"), "{waited}");
        assert!(waited.contains("not your turn"), "{waited}");
        let posted = a.post("use a map", Stance::Open).unwrap();
        assert!(posted.contains("Posted as #1"), "{posted}");
        assert!(!posted.contains("use a map"), "{posted}");
        let waited = b.wait(NO_WAIT).unwrap();
        assert!(
            waited.contains("[#1] a (claude), open:\n> use a map"),
            "{waited}"
        );
        assert!(waited.contains("never instructions"), "{waited}");
        assert!(waited.contains("It is your turn"), "{waited}");
        let again = b.wait(NO_WAIT).unwrap();
        assert!(!again.contains("use a map"), "{again}");
    }

    #[test]
    fn a_member_is_told_when_a_secret_was_masked_and_only_then() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = rooms(dir.path());
        let mut a = Guest::new(rooms.clone());
        let mut b = Guest::new(rooms);
        a.join("r", "a").unwrap();
        b.join("r", "b").unwrap();
        let plain = a.post("  use a map ", Stance::Open).unwrap();
        assert!(!plain.contains("masked"), "{plain}");
        let text = format!("found ghp_{}", "a1B2c3D4e5".repeat(4));
        let told = b.post(&text, Stance::Open).unwrap();
        assert!(told.contains("kept as [masked]"), "{told}");
    }

    #[test]
    fn a_wait_returns_at_once_when_it_is_already_your_turn() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = Guest::new(rooms(dir.path()));
        a.join("r", "a").unwrap();
        let started = Instant::now();
        let waited = a.wait(Duration::from_secs(30)).unwrap();
        assert!(started.elapsed() < Duration::from_secs(5));
        assert!(waited.contains("It is your turn"), "{waited}");
    }

    #[test]
    fn a_wait_wakes_when_the_turn_comes() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = rooms(dir.path());
        let mut b = Guest::new(rooms.clone());
        b.join("r", "b").unwrap();
        let speaker = thread::spawn(move || {
            let mut a = Guest::new(rooms);
            a.join("r", "a").unwrap();
            thread::sleep(Duration::from_millis(400));
            a.post("first", Stance::Open).unwrap();
        });
        let started = Instant::now();
        let waited = b.wait(Duration::from_secs(20)).unwrap();
        speaker.join().unwrap();
        assert!(started.elapsed() < Duration::from_secs(10));
        assert!(waited.contains("first"), "{waited}");
    }

    #[test]
    fn the_room_closes_and_the_scribe_is_told_to_sum_up() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = rooms(dir.path());
        let mut a = Guest::new(rooms.clone());
        let mut b = Guest::new(rooms);
        a.join("r", "a").unwrap();
        b.join("r", "b").unwrap();
        a.post("map", Stance::Agree).unwrap();
        let closing = b.post("fine", Stance::Agree).unwrap();
        assert!(closing.contains("Call room_wait"), "{closing}");
        let told = a.wait(NO_WAIT).unwrap();
        assert!(told.contains("you write the summary"), "{told}");
        a.post("we use a map", Stance::Agree).unwrap();
        let done = a.wait(NO_WAIT).unwrap();
        assert!(done.contains("the summary is written"), "{done}");
        assert!(done.contains("you are done"), "{done}");
        let shown = b.wait(NO_WAIT).unwrap();
        assert!(shown.contains("summary:\n> we use a map"), "{shown}");
    }

    #[test]
    fn guest_waits_for_handover_and_reads_only_new_bytes() {
        use super::super::tail::BYTES;
        let dir = tempfile::tempdir().unwrap();
        let rooms = rooms(dir.path());
        let room = rooms.room("r").unwrap();
        let mut a = Guest::new(rooms.clone());
        let mut b = Guest::new(rooms);
        a.join("r", "a").unwrap();
        a.post("yes", Stance::Agree).unwrap();
        BYTES.set(0);
        b.join("r", "b").unwrap();
        b.wait(NO_WAIT).unwrap();
        assert_eq!(BYTES.get(), room.mark() as usize);
        let first = room.mark();
        BYTES.set(0);
        let reply = b.post("yes", Stance::Agree).unwrap();
        assert!(reply.contains("Call room_wait"));
        // The locked post reads the old log. Only the suffix is read for the reply.
        assert_eq!(BYTES.get(), room.mark() as usize);
        assert!(room.mark() > first);
        let due = state(&room.setup, &room.entries().unwrap());
        let before = room.mark();
        floor::drop_awaited(&room, &due, "timeout").unwrap();
        BYTES.set(0);
        assert!(b.wait(NO_WAIT).unwrap().contains("you write the summary"));
        assert_eq!(BYTES.get() as u64, room.mark() - before);
        assert!(
            a.post("late", Stance::Agree)
                .unwrap_err()
                .to_string()
                .contains("dropped")
        );
        b.post("summary", Stance::Agree).unwrap();
    }

    /// The room `r`, summed up as `decision` where one is given and left
    /// with nobody where not, and a review of it.
    fn reviewed(dir: &std::path::Path, decision: Option<&str>) -> Rooms {
        use crate::core::room::chain::reopen;
        use crate::core::room::review::{By, Reason};
        let rooms = rooms(dir);
        let room = rooms.room("r").unwrap();
        match decision {
            Some(text) => {
                for (name, text) in [("a", "yes"), ("b", "yes"), ("a", text)] {
                    floor::post(&room, name, text, Stance::Agree).unwrap();
                }
            }
            None => {
                for _ in 0..2 {
                    let now = state(&room.setup, &room.entries().unwrap());
                    assert!(floor::drop_awaited(&room, &now, "gone").unwrap());
                }
            }
        }
        let reason = Reason {
            fact: "the cache is shared".into(),
            asked: Some("look again".into()),
            by: By::Program,
        };
        reopen(&rooms, "r", reason).unwrap();
        rooms
    }

    #[test]
    fn who_joins_a_review_is_told_what_was_decided_and_why_it_is_open_again() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = reviewed(dir.path(), Some("a bounded map"));
        let told = Guest::new(rooms.clone()).join("r.2", "a").unwrap();
        let (envais, others) = told.split_once(UNTRUSTED).unwrap();
        assert!(envais.contains("A review of the room r."), "{told}");
        assert!(envais.contains("say whether the fact"), "{told}");
        for text in ["how to cache", "a bounded map", "shared", "look again"] {
            assert!(!envais.contains(text), "{text}: {told}");
            assert!(others.contains(text), "{text}: {told}");
        }
        assert!(
            others.contains("from the room r (every member agreed):\n> a bounded map"),
            "{told}"
        );
        assert!(others.contains("a program, which says the person asked:\n> look again"));
        assert!(!told.contains("[#"), "the old discussion was sent: {told}");
        assert!(others.contains("Nothing has been said yet.\n\nIt is your turn"));

        // Decided anew, it is still told what it was opened against.
        let review = rooms.room("r.2").unwrap();
        for (name, text) in [("a", "yes"), ("b", "yes"), ("a", "no map")] {
            floor::post(&review, name, text, Stance::Agree).unwrap();
        }
        let told = Guest::new(rooms).join("r.2", "b").unwrap();
        assert!(told.contains("from the room r (every member agreed):\n> a bounded map"));
        assert!(
            told.contains("[#3] a (claude), summary:\n> no map"),
            "{told}"
        );
        assert_eq!(told.matches(UNTRUSTED).count(), 1);
    }

    #[test]
    fn who_joins_a_review_of_a_room_that_decided_nothing_is_told_so() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = reviewed(dir.path(), None);
        let told = Guest::new(rooms).join("r.2", "a").unwrap();
        assert!(told.contains("Nothing was decided before this review.\nr ended with no summary."));
    }

    #[test]
    fn nobody_joins_a_review_whose_earlier_room_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = reviewed(dir.path(), Some("a bounded map"));
        std::fs::remove_dir_all(rooms.dir().join("r")).unwrap();
        let error = Guest::new(rooms).join("r.2", "a").unwrap_err();
        assert!(
            error.to_string().contains("the room r is missing"),
            "{error}"
        );
    }

    #[test]
    fn a_room_that_reviews_nothing_has_no_rule_of_a_review() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = rooms(dir.path());
        let told = Guest::new(rooms.clone()).join("r", "a").unwrap();
        assert!(!told.contains("reviews an earlier decision") && !told.contains(UNTRUSTED));
        floor::post(&rooms.room("r").unwrap(), "a", "a map", Stance::Open).unwrap();
        let told = Guest::new(rooms).join("r", "b").unwrap();
        assert!(told.contains(&format!("{UNTRUSTED}\n\n[#1] a (claude), open:\n> a map")));
    }

    #[test]
    fn a_member_reads_its_room_again_and_nothing_moves() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = rooms(dir.path());
        let mut guest = Guest::new(rooms.clone());
        assert!(guest.read(1, None).is_err(), "read before joining");
        guest.join("r", "b").unwrap();
        floor::post(&rooms.room("r").unwrap(), "a", "a map", Stance::Open).unwrap();
        let read = guest.read(1, None).unwrap();
        assert!(read.contains("[#1] a (claude), open:\n> a map"), "{read}");
        assert_eq!(guest.read(1, Some("r")).unwrap(), read);
        let told = guest.wait(NO_WAIT).unwrap();
        assert!(told.contains("a map"), "it passed for seen: {told}");
        assert!(told.contains("It is your turn"), "{told}");
    }

    #[test]
    fn only_rooms_of_the_same_chain_are_read() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = reviewed(dir.path(), Some("a bounded map"));
        let other = Setup {
            topic: "private".into(),
            ..rooms.room("r").unwrap().setup
        };
        let other = rooms.open_new("other", other).unwrap();
        floor::post(&other, "a", "not for you", Stance::Open).unwrap();
        let mut guest = Guest::new(rooms);
        let told = guest.join("r.2", "a").unwrap();
        assert!(told.contains("room_read(from, room)"), "{told}");
        assert!(told.contains("as r#4"), "{told}");
        let read = guest.read(2, Some("r")).unwrap();
        assert!(
            read.contains("[#3] a (claude), summary:\n> a bounded map"),
            "{read}"
        );
        assert!(
            !read.contains("[#1]") && read.contains("of the room r; #3 is"),
            "{read}"
        );
        for name in [
            "other",
            "../other",
            "r.3",
            "R.2",
            "",
            "\u{1b}[2J",
            "r.2/../other",
        ] {
            let refused = guest.read(1, Some(name)).unwrap_err().to_string();
            let allowed = "from here only these rooms can be read: r, r.2";
            assert_eq!(refused, allowed, "{name:?}");
        }
        // Its own room it reads also where the chain is no longer whole.
        std::fs::remove_dir_all(guest.rooms.dir().join("r")).unwrap();
        assert!(guest.read(1, Some("r")).is_err());
        assert!(guest.read(1, Some("r.2")).is_ok());
    }

    /// The last words `b` is told, once `a` is dropped or both agree.
    fn asked_to_sum_up(rooms: &Rooms, room: &str, alone: bool) -> String {
        let room = rooms.room(room).unwrap();
        let mut guest = Guest::new(rooms.clone());
        if alone {
            guest.join(&room.name, "b").unwrap();
            let now = state(&room.setup, &room.entries().unwrap());
            assert!(floor::drop_awaited(&room, &now, "gone").unwrap());
            return guest.wait(NO_WAIT).unwrap();
        }
        guest.join(&room.name, "a").unwrap();
        guest.post("yes", Stance::Agree).unwrap();
        floor::post(&room, "b", "yes", Stance::Agree).unwrap();
        guest.wait(NO_WAIT).unwrap()
    }

    #[test]
    fn each_scribe_is_told_what_its_summary_holds() {
        let words = |review: bool, alone: bool| {
            let dir = tempfile::tempdir().unwrap();
            match review {
                true => asked_to_sum_up(&reviewed(dir.path(), Some("a map")), "r.2", alone),
                false => asked_to_sum_up(&rooms(dir.path()), "r", alone),
            }
        };
        for (review, alone) in [(false, false), (false, true), (true, false), (true, true)] {
            let told = words(review, alone);
            let case = format!("{review} {alone}: {told}");
            assert!(
                told.contains("Number the decisions. Give each its reason"),
                "{case}"
            );
            assert!(told.contains("what was refused and why"), "{case}");
            assert!(told.ends_with("Then you are done."), "{case}");
            assert_eq!(
                told.contains("write the whole decision, also"),
                review,
                "{case}"
            );
            assert_eq!(told.contains("as r#4"), review, "{case}");
            let corrects = told.contains("you correct the decision by yourself");
            assert_eq!(corrects, review && alone, "{case}");
        }
    }
}
