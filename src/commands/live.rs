//! Who is at work now, in every profile: asked of the profiles themselves,
//! of `ps` and of `lsof`.

use std::path::Path;
use std::time::SystemTime;

use crate::core::agent::AgentKind;
use crate::core::outside_live;
use crate::core::paths::Paths;
use crate::core::profile::Profile;
use crate::core::sessions::{self, Live, Ps};

/// The Claudes, and the agents envai only starts, at work in these
/// profiles.
pub fn now(paths: &Paths, profiles: &[Profile]) -> Live {
    let of = |agent: AgentKind| {
        let theirs = profiles
            .iter()
            .filter(move |profile| profile.agent == agent);
        theirs.map(|profile| profile.home.as_path())
    };
    let mut live = sessions::live(of(AgentKind::Claude), &Ps);
    let system = outside_live::System::default();
    let now = SystemTime::now();
    for kind in AgentKind::ALL {
        let Some(outside) = kind.outside() else {
            continue;
        };
        let homes: Vec<_> = of(kind).map(Path::to_path_buf).collect();
        live.extend(outside_live::live(&homes, &outside.watched(), &system, now));
    }
    let live = sessions::at_work(live, &sessions::passing_places(), &paths.home);
    let usual = paths.usual_version();
    let profile = |home: &Path| profiles.iter().find(|profile| profile.home == home);
    let next = |home: &Path| profile(home)?.next_version(usual.as_ref());
    sessions::to_restart(live, next)
}
