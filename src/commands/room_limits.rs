//! Which members of a room have any of their usage limit left. A member that
//! has none is not called: it could only fall silent on its turn.

use std::path::PathBuf;
use std::time::SystemTime;

use anyhow::{Result, bail};

use super::app::App;
use super::usage::side_by_side;
use crate::core::agent::AgentKind;
use crate::core::local_time;
use crate::core::room::entry::Member;
use crate::core::room::spent::spent_until;
use crate::core::room::store::Room;
use crate::core::room::turns::State;
use crate::core::usage::Usage;
use crate::core::utc;

/// The members a room goes on with, and those left alone.
pub struct Called<'a> {
    pub members: Vec<&'a Member>,
    /// Each with why, for the room's log.
    pub spent: Vec<(&'a Member, String)>,
}

impl<'a> Called<'a> {
    /// Of `members`, who are still in `room`. An error where those that can
    /// be called are too few to go on from where it stands.
    pub fn of(app: &App, room: &Room, stands: &State, members: Vec<&'a Member>) -> Result<Self> {
        let resets = spent_agents(app, &members);
        let until = |agent| resets.iter().find(|(spent, _)| *spent == agent);
        let mut called = Self {
            members: Vec::new(),
            spent: Vec::new(),
        };
        for member in members {
            match until(member.agent) {
                Some((_, until)) => {
                    let why = format!("its usage limit is spent until {until}");
                    called.spent.push((member, why));
                }
                None => called.members.push(member),
            }
        }
        match called.members.len() < fewest(room, stands) {
            true => bail!(called.too_few(room)),
            false => Ok(called),
        }
    }

    fn too_few(&self, room: &Room) -> String {
        let name = &room.name;
        let mut said = match self.members.first() {
            Some(left) => format!(
                "only {} of the room {name} can be called now, and nobody could answer it",
                left.name
            ),
            None => format!("no member of the room {name} can be called now"),
        };
        for (member, why) in &self.spent {
            said += &format!("\n  {}: {why}", member.name);
        }
        said + &format!("\nNobody was started or dropped. Try later: envai room start {name}")
    }
}

/// A discussion takes two. One is enough for the summary that is still owed,
/// and for a review: it corrects the decision by itself.
fn fewest(room: &Room, stands: &State) -> usize {
    match stands {
        State::Turn { .. } if room.setup.review.is_none() => 2,
        _ => 1,
    }
}

/// The agents of `members` with a spent limit, and until when on the
/// person's clock. Each is asked once and beside the others, as one may
/// wait on its provider. One that cannot be asked is not among them.
fn spent_agents(app: &App, members: &[&Member]) -> Vec<(AgentKind, String)> {
    let now = SystemTime::now();
    let cache_dir = &app.paths.cache_dir;
    let here: Vec<_> = AgentKind::ALL
        .into_iter()
        .filter(|agent| members.iter().any(|member| member.agent == *agent))
        .filter_map(|agent| Some((agent, profile_of(app, agent)?)))
        .collect();
    let asked = side_by_side(&here, |(agent, profile)| {
        (*agent, (agent.adapter().usage)(profile, cache_dir, now))
    });
    let until = |(agent, usage): (AgentKind, Usage)| {
        let resets = spent_until(&usage, utc::unix_seconds(now))?;
        let resets = utc::moment(resets.unsigned_abs())?;
        Some((agent, local_time::shown(resets)))
    };
    asked.into_iter().filter_map(until).collect()
}

/// The profile `agent` starts with in this folder; none where envai cannot
/// tell, which the start itself then tells of.
pub fn profile_of(app: &App, agent: AgentKind) -> Option<PathBuf> {
    let place = app.place_of(agent).ok()?;
    let said = place.map(|place| place.profile);
    let said = said.or_else(|| app.named_by(agent));
    Some(said.unwrap_or_else(|| agent.agent().usual_profile(app.home())))
}
