//! `envai room reopen` and `envai room decision`: coming back to what a
//! room decided.

use std::time::SystemTime;

use anyhow::{Result, bail};

use super::room::shown;
use crate::core::local_time;
use crate::core::room::chain::{self, Chain};
use crate::core::room::floor::Voice;
use crate::core::room::review::Reason;
use crate::core::room::store::Rooms;
use crate::core::room::view;
use crate::core::text::printable_text;
use crate::core::utc;
use crate::ui::dashboard::RoomAsk;

pub fn reopen(
    rooms: &Rooms,
    name: &str,
    voice: Voice,
    fact: String,
    asked: Option<String>,
) -> Result<()> {
    let by = voice.into();
    let room = chain::reopen(rooms, name, Reason { fact, asked, by })?;
    println!("{}", view::opened(&room.name, name));
    Ok(())
}

pub fn decision(rooms: &Rooms, name: &str) -> Result<()> {
    println!("{}", shown(&decided(rooms, name)?));
    Ok(())
}

/// How the decision was reached before the decision itself, so that neither
/// is passed on without the other; safe to print.
fn decided(rooms: &Rooms, name: &str) -> Result<String> {
    let standing = Chain::of(rooms, name)?.standing()?;
    let Some(decision) = &standing.decision else {
        bail!(view::nothing_decided(&standing.later))
    };
    let at = utc::moment(decision.summary.at).unwrap_or(SystemTime::UNIX_EPOCH);
    let when = local_time::shown(at);
    let text = view::decision(decision, &standing.later, &when);
    Ok(printable_text(&text))
}

/// The same for the person at the dashboard, answered as `RoomAsk` says. No
/// agent is started.
pub fn answer(rooms: &Rooms, asked: &RoomAsk) -> Result<String> {
    match asked {
        RoomAsk::Decision(name) => decided(rooms, name),
        RoomAsk::CanReopen(name) => chain::can_reopen(rooms, name).map(|()| String::new()),
        RoomAsk::Reopen { name, fact } => {
            let reason = Reason {
                fact: fact.clone(),
                asked: None,
                by: Voice::Person.into(),
            };
            chain::reopen(rooms, name, reason).map(|room| room.name)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::room::entry::Stance;
    use crate::core::room::floor::post;
    use crate::core::room::list::setup;
    use crate::core::room::review::By;

    #[test]
    fn the_dashboard_is_answered_in_the_words_of_the_commands() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = Rooms::at(dir.path().join("rooms"));
        let room = rooms.open_new("r", setup()).unwrap();
        let ask = |asked: RoomAsk| answer(&rooms, &asked).map_err(|error| format!("{error:#}"));
        let decision = || ask(RoomAsk::Decision("r".into()));
        let can_reopen = || ask(RoomAsk::CanReopen("r".into()));
        let reopen = |fact: &str| {
            ask(RoomAsk::Reopen {
                name: "r".into(),
                fact: fact.into(),
            })
        };
        assert!(decision().unwrap_err().contains("nothing is decided yet"));
        let open = can_reopen().unwrap_err();
        assert!(open.contains("r is still open"), "{open}");
        assert_eq!(reopen("new").unwrap_err(), open);

        for (name, text) in [("a", "yes"), ("b", "yes"), ("a", "Call it\x1b nest.")] {
            post(&room, name, text, Stance::Agree).unwrap();
        }
        let said = decision().unwrap();
        assert_eq!(said, decided(&rooms, "r").unwrap());
        assert!(said.ends_with("Call it\u{FFFD} nest."), "{said}");
        assert_eq!(can_reopen(), Ok(String::new()));
        assert_eq!(reopen(" ").unwrap_err(), "the fact is empty");
        assert_eq!(rooms.names().unwrap(), ["r"], "nothing was opened");
        assert_eq!(reopen("the name is taken"), Ok("r.2".into()));
        let review = rooms.room("r.2").unwrap().setup.review.unwrap();
        let told = (review.fact.as_str(), review.asked, review.by);
        assert_eq!(told, ("the name is taken", None, By::Person));
    }
}
