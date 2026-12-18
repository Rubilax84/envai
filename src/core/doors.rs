//! Folders no confined Claude works in: whoever writes there decides what is
//! started without the walls.

use std::path::{Path, PathBuf};

use super::confine::{GIT, STARTED};
use super::nest::NEST_DIR;
use super::paths::Paths;
use super::profile::Profiles;
use super::registry::Registry;

/// envai's own list and the profiles. A profile in an `.envai` is not among
/// them: it is shut wherever it lies.
pub struct Doors(Vec<PathBuf>);

impl Doors {
    /// envai's own folder and every profile the list knows.
    pub fn known(registry: &Registry, paths: &Paths) -> Self {
        let profiles = Profiles::names(registry, paths).list.into_iter();
        Self::of(&paths.config_dir, profiles.map(|profile| profile.home))
    }

    /// Under their real names, as the folders they are compared with.
    pub fn of(config_dir: &Path, profiles: impl Iterator<Item = PathBuf>) -> Self {
        let profiles = profiles.filter(|home| !is_in_a_folder(home));
        let doors = [config_dir.to_path_buf()].into_iter().chain(profiles);
        Self(doors.map(real).collect())
    }

    /// What Claude could get out through with this folder to work in. From
    /// inside an `.envai` or a `.git`, or of what `STARTED` names, the rules that shut them
    /// see nothing to shut.
    pub fn in_reach(&self, dir: &Path) -> Option<PathBuf> {
        let touches = |door: &&PathBuf| door.starts_with(dir) || dir.starts_with(door);
        let shut = |place: &&Path| {
            let whole = [NEST_DIR, GIT].into_iter().chain(STARTED);
            whole.into_iter().any(|name| place.ends_with(name))
        };
        let started = || {
            let around = STARTED.iter().any(|name| holds(dir, name));
            let above = || dir.ancestors().find(shut);
            around.then_some(dir).or_else(above)
        };
        let listed = self.0.iter().find(touches).map(PathBuf::as_path);
        listed.or_else(started).map(Path::to_path_buf)
    }
}

/// The folder a name lies in. Not every folder in it: the working copies Claude
/// makes lie in `.claude/worktrees`.
fn holds(dir: &Path, name: &str) -> bool {
    let around = Path::new(name).parent();
    around.is_some_and(|around| around != Path::new("") && dir.ends_with(around))
}

fn is_in_a_folder(profile: &Path) -> bool {
    let mut parts = profile.components();
    parts.any(|part| part.as_os_str() == NEST_DIR)
}

fn real(path: PathBuf) -> PathBuf {
    path.canonicalize().unwrap_or(path)
}
