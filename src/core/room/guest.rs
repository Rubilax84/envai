//! One agent's connection to a room: it joins as a member, waits for its
//! turn and speaks. Each answer ends with what the agent does next, so an
//! agent that only follows its answers keeps to the rules.

use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Result, bail};

use super::entry::{Entry, Stance};
use super::floor;
use super::store::{Room, Rooms, Seat};
use super::turns::{State, state};
use super::view::{self, UNTRUSTED};
use crate::core::recall::mask::MASKED;

/// How often a waiting agent looks at the room's log.
const LOOK_EVERY: Duration = Duration::from_millis(300);
/// The longest one wait: Codex gives an MCP call a minute by default.
pub const MOST_WAIT: Duration = Duration::from_secs(50);

/// Said to a member whose message was not kept word for word.
const MASKED_NOTE: &str = " What looked like a secret in it was kept as [masked].";

pub struct Guest {
    rooms: Rooms,
    joined: Option<Joined>,
}

struct Joined {
    room: Room,
    name: String,
    at: usize,
    /// The newest entry this agent was shown.
    seen: u64,
    _seat: Seat,
}

impl Guest {
    pub fn new(rooms: Rooms) -> Self {
        Self {
            rooms,
            joined: None,
        }
    }

    /// Joins `room` as the member `name`, and is told everything said so far.
    pub fn join(&mut self, room: &str, name: &str) -> Result<String> {
        if let Some(joined) = &self.joined {
            bail!("you are {} in {} already", joined.name, joined.room.name)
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
        let seat = room.take_seat(name)?;
        let entries = room.entries()?;
        let now = state(&room.setup, &entries);
        let text = format!(
            "{intro}\n\nTopic:\n{topic}\n\n{rules}\n\nNow: {status}.\n\n{said}\n\n{next}",
            intro = introduction(&room, at),
            topic = room.setup.topic,
            rules = rules(&room),
            status = view::status(&room.setup, &now),
            said = shown(&room, &entries),
            next = next_step(&now, at),
        );
        self.joined = Some(Joined {
            seen: entries.last().map_or(0, |last| last.id),
            room,
            name: name.into(),
            at,
            _seat: seat,
        });
        Ok(text)
    }

    /// Waits up to `most` for this member's turn or the room's end, and
    /// tells what was said meanwhile.
    pub fn wait(&mut self, most: Duration) -> Result<String> {
        let joined = self.joined()?;
        let until = Instant::now() + most.min(MOST_WAIT);
        let mut mark = None;
        loop {
            let now_mark = joined.room.mark();
            if mark != Some(now_mark) {
                mark = Some(now_mark);
                let entries = joined.room.entries()?;
                let now = state(&joined.room.setup, &entries);
                if is_for(&now, joined.at) || Instant::now() >= until {
                    return Ok(joined.tell(&entries, &now));
                }
            } else if Instant::now() >= until {
                let entries = joined.room.entries()?;
                let now = state(&joined.room.setup, &entries);
                return Ok(joined.tell(&entries, &now));
            }
            thread::sleep(LOOK_EVERY.min(until.saturating_duration_since(Instant::now())));
        }
    }

    /// Says `text` on this member's turn, or writes the summary it owes.
    pub fn post(&mut self, text: &str, stance: Stance) -> Result<String> {
        let joined = self.joined()?;
        let posted = floor::post(&joined.room, &joined.name, text, stance)?;
        let entries = joined.room.entries()?;
        let now = state(&joined.room.setup, &entries);
        let told = joined.tell(&entries[..posted_at(&entries, &posted)], &now);
        joined.seen = joined.seen.max(posted.id);
        let masks = |text: &str| text.matches(MASKED).count();
        let masked = match masks(&posted.text) > masks(text) {
            true => MASKED_NOTE,
            false => "",
        };
        Ok(format!("Posted as #{}.{masked}\n\n{told}", posted.id))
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
    fn tell(&mut self, entries: &[Entry], now: &State) -> String {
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
            view::status(&self.room.setup, now),
            next_step(now, self.at)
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

/// Whether a wait ends for the member at `at`: its turn, or the room's end.
fn is_for(now: &State, at: usize) -> bool {
    match now {
        State::Turn { speaker, .. } => *speaker == at,
        State::Closed { .. } => true,
    }
}

fn next_step(now: &State, at: usize) -> &'static str {
    match now {
        State::Turn { speaker, .. } if *speaker == at => {
            "It is your turn: answer the others with room_post(text, stance)."
        }
        State::Turn { .. } => "It is not your turn yet: call room_wait again.",
        State::Closed {
            scribe,
            summary_due: true,
            ..
        } if *scribe == at => {
            "The room is closed and you write the summary: post it now with room_post \
             (what was decided, why, and what is left open). Then you are done."
        }
        State::Closed { .. } => "The room is closed: you are done. Stop here.",
    }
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
        "You are {} ({}) in the room {}, with {}. The person who opened it may also speak.",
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
         your turn or when the room closes. Keep calling it until it says you are done.\n\
         - On your turn, answer the others: build on, challenge or improve what was said, then \
         call room_post(text, stance). Stance is agree when you would settle on what the room \
         has come to as it is and add nothing to it, amend when you would settle on it with a \
         change, a correction or a condition you say now, object when you hold something against it (say what), open \
         while you are still exploring.\n\
         - The room closes when every member agrees, one after another, for a whole round, or \
         after {rounds} rounds. After an amend the others are asked again, and so are those who \
         spoke before the person did in that round, so nobody agrees to what it has not read. Then {scribe} writes the summary.\n\
         - Write in English only, whatever the language of the topic.\n\
         - Be constructive: every turn moves the room towards a decision. Propose something \
         concrete, give the reason or evidence (file paths, numbers, a case where it breaks), \
         and when you object, say what you would do instead. Take as much room as the \
         argument needs, and no filler: no greetings, praise, or repeating what was said.\n\
         - You may read the project's files to ground what you say. Change nothing.",
        order = room
            .setup
            .members
            .iter()
            .map(|member| member.name.as_str())
            .collect::<Vec<_>>()
            .join(", "),
        rounds = room.setup.rounds,
        scribe = room.setup.members[0].name,
    )
}

fn shown(room: &Room, entries: &[Entry]) -> String {
    match entries.is_empty() {
        true => "Nothing has been said yet.".into(),
        false => format!("{UNTRUSTED}\n\n{}", view::entries(&room.setup, entries)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::agent::AgentKind;
    use crate::core::room::entry::{Member, Setup};

    fn rooms(dir: &std::path::Path) -> Rooms {
        let member = |name: &str| Member {
            name: name.into(),
            agent: AgentKind::Claude,
        };
        let setup = Setup {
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
        assert!(told.contains("how to cache"), "{told}");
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
            waited.contains("[#1] a (claude), open:\nuse a map"),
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
        assert!(closing.contains("you are done"), "{closing}");
        let told = a.wait(NO_WAIT).unwrap();
        assert!(told.contains("you write the summary"), "{told}");
        a.post("we use a map", Stance::Agree).unwrap();
        let done = a.wait(NO_WAIT).unwrap();
        assert!(done.contains("the summary is written"), "{done}");
        assert!(done.contains("you are done"), "{done}");
        let shown = b.wait(NO_WAIT).unwrap();
        assert!(shown.contains("summary:\nwe use a map"), "{shown}");
    }
}
