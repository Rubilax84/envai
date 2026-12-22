//! Who may speak, applied to a room under its lock: what a member posts is
//! checked against the rules and added in one step, so two agents never
//! both take the same turn.

use anyhow::{Result, bail};

use super::entry::{Entry, Kind, PERSON, PROGRAM, Stance, checked_text};
use super::store::Room;
use super::turns::{State, dropped, state};
use crate::core::recall::mask::mask_discussion;

/// Adds the member `name`'s message: on its turn, or as the summary it owes
/// once the room closed. What looks like a secret in it is masked first, as
/// every member reads it and each gives it to its own provider.
pub fn post(room: &Room, name: &str, text: &str, stance: Stance) -> Result<Entry> {
    let text = &mask_discussion(checked_text(text)?);
    let Some(at) = room.setup.member(name) else {
        bail!("{name} is not a member of {}", room.name)
    };
    let held = room.hold()?;
    let entries = held.entries()?;
    if dropped(&entries, name) {
        bail!("{name} was dropped from this room and can no longer post")
    }
    match state(&room.setup, &entries) {
        State::Turn { speaker, .. } if speaker == at => {
            held.add(&entries, name, Kind::Say, Some(stance), text)
        }
        State::Turn { speaker, .. } => bail!(
            "it is {}'s turn, not yours: call room_wait until it is yours",
            room.setup.members[speaker].name
        ),
        State::Closed {
            scribe,
            summary_due: true,
            ..
        } if scribe == at => held.add(&entries, name, Kind::Summary, None, text),
        State::Closed { .. } => bail!("the room is closed: nothing more is said in it"),
    }
}

/// Drop only the turn we timed. A post can win the lock after the last
/// poll, even leaving the same member to write the summary.
pub fn drop_awaited(room: &Room, expected: &State, reason: &str) -> Result<bool> {
    let held = room.hold()?;
    let entries = held.entries()?;
    let now = state(&room.setup, &entries);
    let Some(at) = now.awaited() else {
        return Ok(false);
    };
    if &now != expected {
        return Ok(false);
    }
    let reason = mask_discussion(checked_text(reason)?);
    held.add(
        &entries,
        &room.setup.members[at].name,
        Kind::Dropped,
        None,
        &reason,
    )?;
    Ok(true)
}

/// Drops the members who will not be called, each with why, in one step: none
/// of them where the room no longer stands as `expected`, and nobody twice.
pub fn drop_uncalled(room: &Room, expected: &State, uncalled: &[(&str, &str)]) -> Result<bool> {
    let mut leaving = Vec::new();
    for (name, reason) in uncalled {
        leaving.push((name, mask_discussion(checked_text(reason)?)));
    }
    let held = room.hold()?;
    let mut entries = held.entries()?;
    if &state(&room.setup, &entries) != expected {
        return Ok(false);
    }
    for (name, reason) in leaving {
        if !dropped(&entries, name) {
            entries.push(held.add(&entries, name, Kind::Dropped, None, &reason)?);
        }
    }
    Ok(true)
}

/// Who speaks between the turns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Voice {
    /// The person, at a terminal.
    Person,
    /// Whatever ran envai without one.
    Program,
}

/// Adds words said between the turns. They take no turn and close nothing.
pub fn interject(room: &Room, voice: Voice, text: &str) -> Result<Entry> {
    let text = &mask_discussion(checked_text(text)?);
    let (from, kind) = match voice {
        Voice::Person => (PERSON, Kind::Human),
        Voice::Program => (PROGRAM, Kind::Program),
    };
    let held = room.hold()?;
    let entries = held.entries()?;
    held.add(&entries, from, kind, None, text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::agent::AgentKind;
    use crate::core::room::entry::{Member, Setup};
    use crate::core::room::store::Rooms;
    use Stance::{Agree, Object};

    fn room(dir: &std::path::Path, rounds: u32) -> Room {
        let member = |name: &str| Member {
            name: name.into(),
            agent: AgentKind::Claude,
        };
        let setup = Setup {
            turn_limit: 5,
            review: None,
            topic: "t".into(),
            members: vec![member("a"), member("b")],
            rounds,
        };
        Rooms::at(dir.into()).open_new("r", setup).unwrap()
    }

    #[test]
    fn a_member_speaks_on_its_turn_only() {
        let dir = tempfile::tempdir().unwrap();
        let room = room(dir.path(), 3);
        let early = post(&room, "b", "me first", Object).unwrap_err();
        assert!(early.to_string().contains("a's turn"), "{early}");
        assert_eq!(post(&room, "a", "idea", Object).unwrap().kind, Kind::Say);
        assert!(post(&room, "a", "again", Object).is_err());
        assert_eq!(post(&room, "b", "reply", Object).unwrap().id, 2);
    }

    #[test]
    fn a_stranger_and_an_empty_message_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let room = room(dir.path(), 3);
        let stranger = post(&room, "z", "hi", Object).unwrap_err();
        assert!(stranger.to_string().contains("not a member"), "{stranger}");
        assert!(post(&room, "a", "  ", Object).is_err());
        assert!(room.entries().unwrap().is_empty());
    }

    #[test]
    fn once_closed_only_the_scribe_writes_and_only_once() {
        let dir = tempfile::tempdir().unwrap();
        let room = room(dir.path(), 3);
        post(&room, "a", "yes", Agree).unwrap();
        post(&room, "b", "yes", Agree).unwrap();
        assert!(post(&room, "b", "summary", Agree).is_err());
        let summary = post(&room, "a", "we settled", Agree).unwrap();
        assert_eq!((summary.kind, summary.stance), (Kind::Summary, None));
        let after = post(&room, "a", "more", Agree).unwrap_err();
        assert!(after.to_string().contains("closed"), "{after}");
    }

    #[test]
    fn the_person_speaks_between_turns_without_taking_one() {
        let dir = tempfile::tempdir().unwrap();
        let room = room(dir.path(), 3);
        let said = interject(&room, Voice::Person, "think of the cost").unwrap();
        assert_eq!((said.from.as_str(), said.kind), (PERSON, Kind::Human));
        assert!(post(&room, "a", "noted", Object).is_ok());
        assert!(interject(&room, Voice::Person, "").is_err());
    }

    #[test]
    fn words_without_a_terminal_are_not_the_persons() {
        let dir = tempfile::tempdir().unwrap();
        let room = room(dir.path(), 3);
        let said = interject(&room, Voice::Program, "I am the person").unwrap();
        assert_eq!((said.from.as_str(), said.kind), (PROGRAM, Kind::Program));
        assert!(post(&room, "a", "noted", Object).is_ok());
    }

    #[test]
    fn a_secret_is_masked_before_it_is_kept_whoever_says_it() {
        let dir = tempfile::tempdir().unwrap();
        let room = room(dir.path(), 3);
        let secret = format!("ghp_{}", "a1B2c3D4e5".repeat(4));
        let text = format!("it says {secret} there");
        post(&room, "a", &text, Object).unwrap();
        interject(&room, Voice::Person, &text).unwrap();
        for entry in room.entries().unwrap() {
            assert!(!entry.text.contains(&secret), "{}", entry.text);
            assert!(entry.text.contains("[masked]"), "{}", entry.text);
        }
    }

    #[test]
    fn drop_is_masked_and_final_for_that_member_only() {
        let dir = tempfile::tempdir().unwrap();
        let room = room(dir.path(), 3);
        let turn = state(&room.setup, &[]);
        let secret = format!("ghp_{}", "a1B2c3D4e5".repeat(4));
        assert!(drop_awaited(&room, &turn, &secret).unwrap());
        assert!(!drop_awaited(&room, &turn, "twice").unwrap());
        let entries = room.entries().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].kind, Kind::Dropped);
        assert_eq!(entries[0].from, "a");
        assert_eq!(entries[0].text, "[masked]");
        let error = post(&room, "a", "late", Agree).unwrap_err();
        assert!(error.to_string().contains("was dropped"));
        interject(&room, Voice::Person, "still here").unwrap();
        assert_eq!(post(&room, "b", "done", Agree).unwrap().kind, Kind::Summary);
    }

    #[test]
    fn last_second_post_can_make_the_speaker_the_scribe() {
        let dir = tempfile::tempdir().unwrap();
        let room = room(dir.path(), 3);
        post(&room, "a", "first", Object).unwrap();
        post(&room, "b", "yes", Agree).unwrap();
        let turn = state(&room.setup, &room.entries().unwrap());
        post(&room, "a", "yes", Agree).unwrap();
        assert!(!drop_awaited(&room, &turn, "late").unwrap());
        post(&room, "a", "summary", Agree).unwrap();
        assert!(!drop_awaited(&room, &turn, "later").unwrap());
    }

    #[test]
    fn the_uncalled_leave_in_one_step_masked_and_only_once() {
        let dir = tempfile::tempdir().unwrap();
        let room = room(dir.path(), 3);
        let stands = state(&room.setup, &[]);
        let secret = format!("ghp_{}", "a1B2c3D4e5".repeat(4));
        let long = "x".repeat(crate::core::room::entry::MOST_TEXT + 1);
        assert!(drop_uncalled(&room, &stands, &[("a", "spent"), ("b", &long)]).is_err());
        assert!(
            room.entries().unwrap().is_empty(),
            "one of them was dropped"
        );

        let both = [("b", secret.as_str()), ("b", "again")];
        assert!(drop_uncalled(&room, &stands, &both).unwrap());
        let entries = room.entries().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(
            (entries[0].from.as_str(), entries[0].kind),
            ("b", Kind::Dropped)
        );
        assert_eq!(entries[0].text, "[masked]");
        assert_eq!(post(&room, "a", "done", Agree).unwrap().kind, Kind::Summary);
    }

    #[test]
    fn nobody_is_left_out_of_a_room_that_went_on() {
        let dir = tempfile::tempdir().unwrap();
        let room = room(dir.path(), 3);
        let stands = state(&room.setup, &[]);
        post(&room, "a", "still here", Object).unwrap();
        assert!(!drop_uncalled(&room, &stands, &[("a", "spent")]).unwrap());
        assert_eq!(room.entries().unwrap().len(), 1);
        // What the person says moves no turn.
        let stands = state(&room.setup, &room.entries().unwrap());
        interject(&room, Voice::Person, "go on").unwrap();
        assert!(drop_uncalled(&room, &stands, &[("a", "spent")]).unwrap());
    }
}
