//! Every profile on this Mac in one list, of each agent: the usual one, the
//! ones made by hand, the ones envai made, and the ones that live inside a
//! folder.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use super::agent::{AgentKind, Home};
use super::claude::Claude;
use super::direnv;
use super::groups::checked_name;
use super::identity::{Identity, Logins};
use super::nest::Nest;
use super::paths::Paths;
use super::registry::{Record, Registry};
use super::release::Version;

/// Where an agent envai starts finds its profile's name, for a status
/// line to show which account it works in.
pub const NAME_VAR: &str = "ENVAI_PROFILE";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// `~/.claude`, which Claude takes by itself. envai leaves it as it is.
    Usual,
    /// Made by hand, such as `~/.claude-work`.
    Found,
    /// Made by envai.
    Made,
    /// Inside one folder, and only for it.
    Own,
}

impl Kind {
    /// Whether envai may sign out and move a profile of this kind to the Trash.
    pub fn can_be_removed(self) -> bool {
        matches!(self, Self::Found | Self::Made | Self::Own)
    }
}

/// Who decided that a folder uses a profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    Told,
    Own,
    Envrc,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub agent: AgentKind,
    pub name: String,
    pub kind: Kind,
    pub home: PathBuf,
    pub identity: Identity,
    pub record: Option<Record>,
    pub folders: BTreeMap<PathBuf, Link>,
    pub is_default: bool,
}

impl Profile {
    /// The usual profile has no record: it runs the usual Claude, as does a
    /// profile made by hand before anything was installed for it.
    pub fn next_version(&self, usual: Option<&Version>) -> Option<Version> {
        let record = self.record.as_ref();
        record.map_or_else(|| usual.cloned(), |record| record.next_version(usual))
    }

    /// The folder a profile cannot leave.
    pub fn own_root(&self) -> Option<&Path> {
        match self.kind {
            Kind::Own => self.home.parent()?.parent(),
            _ => None,
        }
    }

    /// This profile at work in `root`, if envai starts it at all.
    /// Whether it starts the agent's own command, the one a person installs:
    /// envai brings the Claude of every profile but the usual one.
    pub fn starts_own_command(&self) -> bool {
        self.kind == Kind::Usual || !self.agent.agent().is_managed()
    }

    pub fn nest(&self, root: &Path, paths: &Paths) -> Option<Nest> {
        match self.kind {
            Kind::Usual => None,
            Kind::Own => self.own_root().map(Nest::at),
            Kind::Found | Kind::Made => Some(Nest::on_profile(root, &self.home, paths)),
        }
    }

    /// The folder it uses around `cwd`.
    pub fn folder_of<'a>(&self, cwd: &'a Path) -> Option<&'a Path> {
        cwd.ancestors().find(|dir| self.folders.contains_key(*dir))
    }

    /// Where a person who stands in `cwd` may want this profile. Claude asks
    /// to trust the home folder at every start, and no other folder twice.
    pub fn choices(&self, cwd: &Path, home: &Path) -> Vec<PathBuf> {
        if cwd != home || self.kind == Kind::Own {
            return vec![cwd.into()];
        }
        let told = self.folders.keys().filter(|folder| *folder != home);
        let known = told.filter(|folder| folder.is_dir()).cloned();
        let known: Vec<_> = known.collect();
        let confined = self.record.as_ref().is_some_and(|r| r.config.confine);
        let here = (!confined || known.is_empty()).then(|| cwd.into());
        known.into_iter().chain(here).collect()
    }
}

pub struct Profiles {
    pub list: Vec<Profile>,
}

impl Profiles {
    /// The accounts are asked for side by side: macOS takes a moment for each.
    pub fn read(registry: &Registry, paths: &Paths, logins: &dyn Logins) -> Self {
        let mut list = known(registry, paths);
        std::thread::scope(|scope| {
            for profile in &mut list {
                let home = &paths.home;
                scope.spawn(move || {
                    let agent = profile.agent.agent();
                    profile.identity = agent.identity(&profile.home, home, logins);
                });
            }
        });
        Self { list }
    }

    /// Without the accounts, which most commands do not need.
    pub fn names(registry: &Registry, paths: &Paths) -> Self {
        Self {
            list: known(registry, paths),
        }
    }

    pub fn at(&self, home: &Path) -> Option<&Profile> {
        self.list.iter().find(|profile| profile.home == home)
    }

    /// What a person calls the profile at `home`; empty for one envai does
    /// not know.
    pub fn name_at(&self, home: &Path) -> String {
        self.at(home)
            .map(|found| found.name.clone())
            .unwrap_or_default()
    }

    pub fn named(&self, name: &str) -> Result<&Profile> {
        let found = self.list.iter().find(|profile| profile.name == name);
        found.with_context(|| {
            let names: Vec<_> = self.list.iter().map(|p| p.name.as_str()).collect();
            format!(
                "there is no profile '{name}'. Profiles: {}",
                names.join(", ")
            )
        })
    }

    /// A name that can be typed without quotes and is not taken.
    pub fn check_new_name(&self, name: &str) -> Result<()> {
        checked_name(name)?;
        if self.list.iter().any(|profile| profile.name == name) {
            bail!("there is already a profile '{name}'")
        }
        Ok(())
    }
}

fn known(registry: &Registry, paths: &Paths) -> Vec<Profile> {
    let envrc = direnv::folders(&paths.home);
    let mut list: Vec<Profile> = homes(registry, paths, &envrc)
        .into_iter()
        .map(|(home, (kind, agent))| Profile {
            agent,
            name: registry.names.get(&home).cloned().unwrap_or_default(),
            record: record_of(registry, &home, kind),
            is_default: match registry.default_of(agent) {
                Some(default) => *default == home,
                None => kind == Kind::Usual,
            },
            folders: BTreeMap::new(),
            identity: Identity::default(),
            home,
            kind,
        })
        .collect();
    list.sort_by(|a, b| (a.agent, a.kind, &a.home).cmp(&(b.agent, b.kind, &b.home)));
    name_the_rest(&mut list);
    for (folder, home, link) in links(registry, paths, envrc) {
        if let Some(profile) = list.iter_mut().find(|profile| profile.home == home) {
            profile.folders.entry(folder).or_insert(link);
        }
    }
    list
}

fn homes(
    registry: &Registry,
    paths: &Paths,
    envrc: &BTreeMap<PathBuf, PathBuf>,
) -> BTreeMap<PathBuf, (Kind, AgentKind)> {
    let mut homes = BTreeMap::new();
    for kind in AgentKind::ALL {
        found(kind, paths, &mut homes);
    }
    for home in envrc.values() {
        if Claude.is_profile(home) {
            homes
                .entry(home.clone())
                .or_insert((Kind::Found, AgentKind::Claude));
        }
    }
    for (home, record) in &registry.profiles {
        let kind = match home.starts_with(paths.profiles_dir()) {
            true => Kind::Made,
            false => Kind::Found,
        };
        homes.insert(home.clone(), (kind, record.agent));
    }
    for (root, record) in &registry.nests {
        homes.insert(Nest::at(root).profile(), (Kind::Own, record.agent));
    }
    homes
}

/// The agent's own profile, and the ones made by hand beside it under its
/// prefix, such as `~/.claude-work`.
fn found(kind: AgentKind, paths: &Paths, homes: &mut BTreeMap<PathBuf, (Kind, AgentKind)>) {
    let agent = kind.agent();
    if agent.has_usual(&paths.home) {
        homes.insert(agent.usual_profile(&paths.home), (Kind::Usual, kind));
    }
    let Some(beside) = agent.beside() else {
        return;
    };
    let prefix = beside.prefix;
    for dir in std::fs::read_dir(&paths.home)
        .into_iter()
        .flatten()
        .flatten()
    {
        let name = dir.file_name();
        let named = name
            .to_str()
            .is_some_and(|name| name.len() > prefix.len() && name.starts_with(prefix));
        if named && agent.is_profile(&dir.path()) {
            homes.insert(dir.path(), (Kind::Found, kind));
        }
    }
}

fn record_of(registry: &Registry, home: &Path, kind: Kind) -> Option<Record> {
    match kind {
        Kind::Own => registry.nests.get(home.parent()?.parent()?),
        _ => registry.profiles.get(home),
    }
    .cloned()
}

/// Every folder that a profile reaches. What envai was told comes first: it
/// is what starts, whatever an `.envrc` says.
fn links(
    registry: &Registry,
    paths: &Paths,
    envrc: BTreeMap<PathBuf, PathBuf>,
) -> Vec<(PathBuf, PathBuf, Link)> {
    let told = AgentKind::ALL.iter().flat_map(|a| registry.folders_of(*a));
    let mut links: Vec<_> = told
        .map(|(folder, home)| (folder.clone(), home.clone(), Link::Told))
        .collect();
    let free = |folder: &Path| !registry.folders.contains_key(folder);
    for root in registry.nests.keys().filter(|root| free(root)) {
        links.push((root.clone(), Nest::at(root).profile(), Link::Own));
    }
    for (folder, home) in envrc {
        if registry
            .place(AgentKind::Claude, &folder, paths)
            .is_none_or(|place| !place.is_said())
        {
            links.push((folder, home, Link::Envrc));
        }
    }
    links
}

/// A name of its own for each profile nobody named.
fn name_the_rest(list: &mut [Profile]) {
    let mut taken: Vec<String> = list.iter().map(|profile| profile.name.clone()).collect();
    for profile in list.iter_mut().filter(|profile| profile.name.is_empty()) {
        let natural = natural_name(profile);
        let name = (1..)
            .map(|n| match n {
                1 => natural.clone(),
                _ => format!("{natural}-{n}"),
            })
            .find(|name| !taken.contains(name))
            .expect("an unused name exists");
        taken.push(name.clone());
        profile.name = name;
    }
}

fn natural_name(profile: &Profile) -> String {
    let agent = profile.agent.agent();
    let dir = match profile.kind {
        Kind::Usual => return agent.usual_name().into(),
        Kind::Found => Some(profile.home.as_path()),
        Kind::Made => profile.home.parent(),
        Kind::Own => profile.own_root(),
    };
    let name = dir
        .and_then(Path::file_name)
        .unwrap_or_default()
        .to_string_lossy();
    let beside = agent.beside();
    let own = beside.and_then(|beside| Some((beside.kept, name.strip_prefix(beside.prefix)?)));
    let name = match own {
        Some((kept, own)) => format!("{kept}{own}"),
        None => name.into_owned(),
    };
    let typed: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || "-_.".contains(c) {
                c
            } else {
                '-'
            }
        })
        .take(24)
        .collect();
    match typed.trim_start_matches(['-', '_', '.']) {
        "" => "profile".into(),
        typed => typed.into(),
    }
}
