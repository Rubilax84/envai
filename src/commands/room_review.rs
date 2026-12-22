//! `envai room reopen` and `envai room decision`: coming back to what a
//! room decided.

use std::time::SystemTime;

use anyhow::{Result, bail};

use crate::core::local_time;
use crate::core::room::chain::{self, Chain};
use crate::core::room::floor::Voice;
use crate::core::room::review::Reason;
use crate::core::room::store::Rooms;
use crate::core::room::view;
use crate::core::text::printable_text;
use crate::core::utc;

pub fn reopen(
    rooms: &Rooms,
    name: &str,
    voice: Voice,
    fact: String,
    asked: Option<String>,
) -> Result<()> {
    let by = voice.into();
    let room = chain::reopen(rooms, name, Reason { fact, asked, by })?;
    println!(
        "Opened {0}, a review of {name}.\nStart its agents here: envai room start {0}",
        room.name
    );
    Ok(())
}

/// Prints how the decision was reached before the decision itself, so that
/// neither is passed on without the other.
pub fn decision(rooms: &Rooms, name: &str) -> Result<()> {
    let standing = Chain::of(rooms, name)?.standing()?;
    let Some(decision) = &standing.decision else {
        bail!(view::nothing_decided(&standing.later))
    };
    let at = utc::moment(decision.summary.at).unwrap_or(SystemTime::UNIX_EPOCH);
    let when = local_time::shown(at);
    let text = view::decision(decision, &standing.later, &when);
    println!("{}", printable_text(&text));
    Ok(())
}
