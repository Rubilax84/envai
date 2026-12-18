//! Who may speak, applied to a room under its lock: what a member posts is
//! checked against the rules and added in one step, so two agents never
//! both take the same turn.

use anyhow::{Result, bail};

use super::entry::{Entry, Kind, PERSON, Stance, checked_text};
use super::store::Room;
use super::turns::{State, state};

/// Adds the member `name`'s message: on its turn, or as the summary it owes
/// once the room closed.
pub fn post(room: &Room, name: &str, text: &str, stance: Stance) -> Result<Entry> {
    let text = checked_text(text)?;
    let Some(at) = room.setup.member(name) else {
        bail!("{name} is not a member of {}", room.name)
    };
    let held = room.hold()?;
    let entries = held.entries()?;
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

/// Adds the person's words. They take no turn and close nothing.
pub fn interject(room: &Room, text: &str) -> Result<Entry> {
    let text = checked_text(text)?;
    let held = room.hold()?;
    let entries = held.entries()?;
    held.add(&entries, PERSON, Kind::Human, None, text)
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
        let said = interject(&room, "think of the cost").unwrap();
        assert_eq!((said.from.as_str(), said.kind), (PERSON, Kind::Human));
        assert!(post(&room, "a", "noted", Object).is_ok());
        assert!(interject(&room, "").is_err());
    }
}
