use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::{Context, Error, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::agent::AgentKind;
use super::config::NestConfig;
use super::fsutil::{is_dangling, lock_file, private_dir, write_atomic};
use super::install::Installed;
use super::nest::Nest;
use super::paths::Paths;
use super::release::{Channel, Version};

/// One folder as the registry remembers it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    /// Whose profile it is. A list of Claude's alone is written as before.
    #[serde(default, skip_serializing_if = "AgentKind::is_claude")]
    pub agent: AgentKind,
    #[serde(default)]
    pub config: NestConfig,
    #[serde(default)]
    pub installed: Option<Installed>,
}

impl Record {
    /// What may be printed: a variable's value can be a token.
    pub fn without_values(&self) -> Self {
        Self {
            agent: self.agent,
            config: self.config.without_values(),
            installed: self.installed.clone(),
        }
    }

    /// Is the usual Claude, which this one follows, on another version?
    pub fn lags_behind(&self, usual: Option<&Version>) -> bool {
        let (Some(usual), Some(installed)) = (usual, &self.installed) else {
            return false;
        };
        self.config.channel == Channel::Usual && installed.version != *usual
    }

    /// The Claude its next start runs: one that follows the usual Claude is
    /// brought to its version first. A channel of its own is installed only
    /// when it starts, so before that nothing is known of it.
    pub fn next_version(&self, usual: Option<&Version>) -> Option<Version> {
        match &self.installed {
            Some(_) if self.lags_behind(usual) => usual.cloned(),
            Some(installed) => Some(installed.version.clone()),
            None if self.config.channel == Channel::Usual => usual.cloned(),
            None => None,
        }
    }
}

/// Every folder this user nested. It lives outside the folders on purpose:
/// a repository that ships its own `.envai` is not in here, so nothing
/// of it ever runs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Registry {
    #[serde(default)]
    pub nests: BTreeMap<PathBuf, Record>,
    /// Settings of the profiles that folders share, by where each lives.
    #[serde(default)]
    pub profiles: BTreeMap<PathBuf, Record>,
    /// Which profile a folder uses.
    #[serde(default)]
    pub folders: BTreeMap<PathBuf, PathBuf>,
    /// Names the person gave. A profile never moves: its login is tied to
    /// its place, so a name is kept apart from it.
    #[serde(default)]
    pub names: BTreeMap<PathBuf, String>,
    /// The profile outside every folder of the list, if not the usual one.
    #[serde(default)]
    pub default: Option<PathBuf>,
    /// The same of every agent but Claude, whose are the two above: a list
    /// of Claude's alone is written as before.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub agents: BTreeMap<AgentKind, Places>,
}

/// Which profile of one agent each folder uses, and outside them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Places {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub folders: BTreeMap<PathBuf, PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<PathBuf>,
}

impl Places {
    fn is_empty(&self) -> bool {
        self.folders.is_empty() && self.default.is_none()
    }
}

static NO_FOLDERS: BTreeMap<PathBuf, PathBuf> = BTreeMap::new();

/// Why a folder gets the profile it gets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    /// It was told to use this profile.
    Told,
    /// It has a Claude of its own inside.
    Own,
    /// Nothing was said here, and this is the person's default.
    Default,
}

/// The answer to "what starts here".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub agent: AgentKind,
    pub root: PathBuf,
    pub profile: PathBuf,
    pub why: Why,
}

impl Place {
    /// Somebody said it about a folder; it is not the default.
    pub fn is_said(&self) -> bool {
        self.why != Why::Default
    }

    /// The agent as it is without envai.
    pub fn is_usual(&self, paths: &Paths) -> bool {
        self.profile == self.agent.agent().usual_profile(&paths.home)
    }

    /// `None` is the usual Claude, which envai leaves as it is.
    pub fn nest(&self, paths: &Paths) -> Option<Nest> {
        match self.why {
            _ if self.is_usual(paths) => None,
            Why::Own => Some(Nest::at(&self.root)),
            Why::Told | Why::Default => Some(Nest::on_profile(&self.root, &self.profile, paths)),
        }
    }
}

impl Registry {
    /// Does any folder or profile have this version?
    pub fn uses(&self, version: &Version) -> bool {
        let mut records = self.nests.values().chain(self.profiles.values());
        records.any(|record| matches!(&record.installed, Some(i) if i.version == *version))
    }

    /// Which profile of `agent` each folder was told to use.
    pub fn folders_of(&self, agent: AgentKind) -> &BTreeMap<PathBuf, PathBuf> {
        match agent {
            AgentKind::Claude => &self.folders,
            other => self.agents.get(&other).map_or(&NO_FOLDERS, |p| &p.folders),
        }
    }

    pub fn folders_of_mut(&mut self, agent: AgentKind) -> &mut BTreeMap<PathBuf, PathBuf> {
        match agent {
            AgentKind::Claude => &mut self.folders,
            other => &mut self.agents.entry(other).or_default().folders,
        }
    }

    /// The profile of `agent` outside every folder, if not its usual one.
    pub fn default_of(&self, agent: AgentKind) -> Option<&PathBuf> {
        match agent {
            AgentKind::Claude => self.default.as_ref(),
            other => self.agents.get(&other)?.default.as_ref(),
        }
    }

    pub fn default_of_mut(&mut self, agent: AgentKind) -> &mut Option<PathBuf> {
        match agent {
            AgentKind::Claude => &mut self.default,
            other => &mut self.agents.entry(other).or_default().default,
        }
    }

    /// An agent nothing is said of any more is not written down.
    fn tidy(&mut self) {
        self.agents.retain(|_, places| !places.is_empty());
    }

    /// What of `agent` starts in `dir`: the innermost folder that says so,
    /// then the default. `None` is the usual one, as nobody said otherwise.
    /// A profile a folder was told to use goes before the one inside it.
    pub fn place(&self, agent: AgentKind, dir: &Path, paths: &Paths) -> Option<Place> {
        let said = dir.ancestors().find_map(|root| self.said_by(agent, root));
        said.or_else(|| {
            let place = Place {
                agent,
                root: dir.to_path_buf(),
                profile: self.default_of(agent)?.clone(),
                why: Why::Default,
            };
            (!place.is_usual(paths)).then_some(place)
        })
    }

    fn said_by(&self, agent: AgentKind, root: &Path) -> Option<Place> {
        let own = self.nests.get(root).is_some_and(|r| r.agent == agent);
        let (profile, why) = match (self.folders_of(agent).get(root), own) {
            (Some(profile), _) => (profile.clone(), Why::Told),
            (None, true) => (Nest::at(root).profile(), Why::Own),
            (None, false) => return None,
        };
        Some(Place {
            agent,
            root: root.to_path_buf(),
            profile,
            why,
        })
    }

    pub fn record(&self, nest: &Nest) -> Option<&Record> {
        match nest.is_shared() {
            true => self.profiles.get(&nest.profile()),
            false => self.nests.get(nest.root()),
        }
    }

    pub fn record_mut(&mut self, nest: &Nest) -> Option<&mut Record> {
        match nest.is_shared() {
            true => self.profiles.get_mut(&nest.profile()),
            false => self.nests.get_mut(nest.root()),
        }
    }

    /// Nothing refers to the profile any more.
    pub fn forget(&mut self, profile: &Path) {
        self.nests
            .retain(|root, _| Nest::at(root).profile() != profile);
        self.profiles.remove(profile);
        self.names.remove(profile);
        for agent in AgentKind::ALL {
            self.folders_of_mut(agent).retain(|_, used| used != profile);
            self.default_of_mut(agent).take_if(|used| used == profile);
        }
        self.tidy();
    }

    /// The folders under `dir` with a profile of `agent`, the nearest first.
    /// One that was deleted, or that only another agent has a profile in, is of
    /// no help to somebody looking for a place to go.
    pub fn below(&self, agent: AgentKind, dir: &Path) -> Vec<&Path> {
        let nests = self.nests.iter().filter(|(_, r)| r.agent == agent);
        let mut roots: Vec<&Path> = nests
            .map(|(root, _)| root)
            .chain(self.folders_of(agent).keys())
            .map(PathBuf::as_path)
            .filter(|root| *root != dir && root.starts_with(dir) && root.is_dir())
            .collect();
        roots.sort_by_key(|root| (root.components().count(), *root));
        roots.dedup();
        roots
    }
}

/// Agents an older envai kept profiles of and this one no longer does: what
/// was said of them is let go, not read as said by a newer envai. Their
/// folders stay where they are.
const RETIRED: [&str; 1] = ["gemini"];

/// The registry as written, without what it said of the retired agents.
/// Anything not shaped as a registry is left for reading to refuse.
fn without_retired(mut written: Value) -> Value {
    let Some(top) = written.as_object_mut() else {
        return written;
    };
    let retired = |agent: Option<&str>| agent.is_some_and(|agent| RETIRED.contains(&agent));
    for list in ["nests", "profiles"] {
        if let Some(records) = top.get_mut(list).and_then(Value::as_object_mut) {
            records.retain(|_, record| !retired(record.get("agent").and_then(Value::as_str)));
        }
    }
    if let Some(agents) = top.get_mut("agents").and_then(Value::as_object_mut) {
        agents.retain(|agent, _| !retired(Some(agent)));
    }
    written
}

pub struct RegistryStore {
    file: PathBuf,
}

impl RegistryStore {
    pub fn new(file: PathBuf) -> Self {
        Self { file }
    }

    pub fn load(&self) -> Result<Registry> {
        match fs::read(&self.file) {
            Ok(bytes) => {
                let list: Value =
                    serde_json::from_slice(&bytes).map_err(|error| self.unread(error))?;
                // Anything else would pass for a list with nothing in it.
                if !list.is_object() {
                    bail!(self.unreadable())
                }
                serde_json::from_value(without_retired(list)).map_err(|error| self.unread(error))
            }
            Err(error) if error.kind() == ErrorKind::NotFound && !is_dangling(&self.file) => {
                Ok(Registry::default())
            }
            Err(error) if error.kind() == ErrorKind::PermissionDenied => bail!(
                "envai may not read its list from here. A Claude that is confined may not: \
                 use a terminal of your own"
            ),
            Err(error) => {
                Err(error).with_context(|| format!("cannot read {}", self.file.display()))
            }
        }
    }

    /// What is in order as JSON and says what this envai does not know was said
    /// by a newer one. To go on without it could be to go on without walls.
    fn unread(&self, error: serde_json::Error) -> Error {
        let newer = error.is_data();
        let error = Error::new(error);
        match newer {
            true => error.context(format!(
                "this envai is {} and the list was written by a newer one. Run envai upgrade",
                Version::of_envai()
            )),
            false => error.context(self.unreadable()),
        }
    }

    fn unreadable(&self) -> String {
        format!("{} is not readable as a registry", self.file.display())
    }

    /// Reads, changes and writes under a lock: two terminals may be nesting
    /// two folders at once.
    pub fn update<T>(&self, change: impl FnOnce(&mut Registry) -> Result<T>) -> Result<T> {
        let dir = self.file.parent().context("the registry has no folder")?;
        private_dir(dir)?;
        let _lock = self.lock(dir)?;
        let mut registry = self.load()?;
        let result = change(&mut registry)?;
        registry.tidy();
        write_atomic(&self.file, &serde_json::to_vec_pretty(&registry)?)?;
        Ok(result)
    }

    fn lock(&self, dir: &Path) -> Result<File> {
        let path = dir.join("nests.lock");
        let file = lock_file(&path).with_context(|| format!("cannot open {}", path.display()))?;
        file.lock()
            .with_context(|| format!("cannot lock {}", path.display()))?;
        Ok(file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_no_list_is_not_taken_for_an_empty_one_and_stays() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("nests.json");
        let store = RegistryStore::new(file.clone());
        for (spoilt, says) in [
            ("[]", "not readable as a registry"),
            ("null", "not readable as a registry"),
            ("{", "not readable as a registry"),
            ("", "not readable as a registry"),
            (r#"{"later": 1}"#, "a newer one"),
        ] {
            fs::write(&file, spoilt).unwrap();
            let error = store.update(|_| Ok(())).unwrap_err().to_string();
            assert!(error.contains(says), "{spoilt}: {error}");
            assert_eq!(fs::read_to_string(&file).unwrap(), spoilt);
        }
        fs::write(&file, "{}").unwrap();
        store.update(|_| Ok(())).unwrap();
        fs::remove_file(&file).unwrap();
        std::os::unix::fs::symlink("/nowhere/at/all", &file).unwrap();
        assert!(store.update(|_| Ok(())).is_err());
        assert!(file.is_symlink(), "a link whose file is away stays");
    }
}
