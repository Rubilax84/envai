use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{Context, Result, bail};

use crate::core::agent::AgentKind;
use crate::core::claude::usual_profile;
use crate::core::doors::Doors;
use crate::core::identity::SystemLogins;
use crate::core::install::{Installer, binary_signature};
use crate::core::nest::Nest;
use crate::core::outside_live;
use crate::core::paths::Paths;
use crate::core::platform::Platform;
use crate::core::profile::{Kind, Profile, Profiles};
use crate::core::registry::{Place, Record, RegistryStore};
use crate::core::release::OfficialReleases;
use crate::core::release_key::ReleaseKey;
use crate::core::sessions::{self, Live, Ps};
use crate::core::shell::{Shell, Terminal};
use crate::core::signed::SignedReleases;
use crate::core::typing::{self, Typing};
use crate::ui::report;

const USUAL: &str = "this is your usual Claude. envai leaves it as it is: use claude itself";

pub struct App {
    pub paths: Paths,
    pub store: RegistryStore,
    pub cwd: PathBuf,
    releases: OfficialReleases,
}

impl App {
    pub fn new() -> Result<Self> {
        let paths = Paths::from_env()?;
        let cwd = std::env::current_dir().context("the folder you are in is gone")?;
        Ok(Self {
            store: RegistryStore::new(paths.registry_file()),
            cwd: cwd.canonicalize()?,
            releases: OfficialReleases::default(),
            paths,
        })
    }

    /// What Claude starts in the folder the person is in.
    pub fn place(&self) -> Result<Option<Place>> {
        self.place_of(AgentKind::Claude)
    }

    /// What `agent` starts in the folder the person is in. A profile the
    /// terminal itself names, as direnv does, goes before the default.
    pub fn place_of(&self, agent: AgentKind) -> Result<Option<Place>> {
        let place = self.store.load()?.place(agent, &self.cwd, &self.paths);
        Ok(place.filter(|place| place.is_said() || self.named_by(agent).is_none()))
    }

    /// The session ids the agents give the programs they start, when this
    /// runs inside one. An agent started inside another inherits its
    /// variables, so there can be several; an empty value is no id.
    pub fn sessions(&self) -> Vec<String> {
        AgentKind::ALL
            .into_iter()
            .filter_map(|kind| kind.adapter().session_var)
            .filter_map(|var| std::env::var(var).ok())
            .filter(|id| !id.is_empty())
            .collect()
    }

    /// The one session this runs in: the innermost agent's. Agents are
    /// listed outermost first (Claude, then Codex), because the one run
    /// from the other's shell is the one whose session is being worked in,
    /// and the dashboard can mark only one row as current.
    pub fn this_session(&self) -> Option<String> {
        self.sessions().pop()
    }

    pub fn named_by_terminal(&self) -> Option<PathBuf> {
        self.named_by(AgentKind::Claude)
    }

    /// The profile of `agent` the terminal names, as direnv does.
    pub fn named_by(&self, agent: AgentKind) -> Option<PathBuf> {
        let agent = agent.agent();
        std::env::var_os(agent.home_var()?)
            .filter(|dir| !dir.is_empty())
            .map(|dir| agent.named_profile(PathBuf::from(dir), self.home()))
    }

    /// Claude goes past envai where the terminal names the profile, but not
    /// past the walls that were put around it or its commands, nor past what
    /// makes it strict.
    pub fn kept_by_terminal(&self, agent: AgentKind) -> Result<bool> {
        let Some(profile) = self.named_by(agent) else {
            return Ok(false);
        };
        let registry = self.store.load()?;
        let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        let named = real(&profile);
        let of_folders = registry.nests.iter();
        let of_folders = of_folders.map(|(root, record)| (Nest::at(root).profile(), record));
        let shared = registry.profiles.iter();
        let mut all = shared.map(|(home, r)| (home.clone(), r)).chain(of_folders);
        Ok(all.any(|(home, record)| {
            let config = &record.config;
            (config.holds_commands() || config.strict) && real(&home) == named
        }))
    }

    /// What `current` names: the folder's Claude, or the one of the terminal.
    pub fn here(&self) -> Result<Nest> {
        if let Some(place) = self.place()? {
            return place.nest(&self.paths).context(USUAL);
        }
        let profiles = self.profiles()?;
        let named = self.named_by_terminal();
        match named.and_then(|home| profiles.at(&home)) {
            Some(profile) => self.nest_of(profile).context(USUAL),
            None => self.nothing_here(),
        }
    }

    /// In the folder it uses, or just where the person is.
    pub fn nest_of(&self, profile: &Profile) -> Option<Nest> {
        self.nest_in(profile, &self.cwd)
    }

    /// The same for somebody in `folder`.
    pub fn nest_in(&self, profile: &Profile, folder: &Path) -> Option<Nest> {
        let root = profile.folder_of(folder).unwrap_or(folder);
        profile.nest(root, &self.paths)
    }

    pub fn nothing_here<T>(&self) -> Result<T> {
        let registry = self.store.load()?;
        bail!(report::no_nest(&registry.below(&self.cwd), self.home()))
    }

    /// The named profile's Claude, or the folder's when none is named.
    pub fn target(&self, name: Option<&str>) -> Result<Nest> {
        let Some(name) = name else { return self.here() };
        let profiles = self.profiles()?;
        let profile = profiles.named(name)?;
        refuse_unmanaged(profile)?;
        let place = self.place()?.filter(|place| place.profile == profile.home);
        place
            .and_then(|place| place.nest(&self.paths))
            .or_else(|| self.nest_of(profile))
            .context(USUAL)
    }

    /// The same for what cannot be taken back. A terminal names a profile for
    /// what is started in it, and the Claude that runs there is started in it.
    pub fn told(&self, name: Option<&str>) -> Result<Nest> {
        if name.is_none() && self.place()?.is_none() {
            return self.nothing_here();
        }
        self.target(name)
    }

    /// The named profile, where it is of an agent envai only starts: what
    /// such a profile can do is asked of its own commands.
    pub fn unmanaged(&self, name: Option<&str>) -> Result<Option<Profile>> {
        let Some(name) = name else { return Ok(None) };
        let profile = self.profiles()?.named(name)?.clone();
        Ok((!profile.agent.agent().is_managed()).then_some(profile))
    }

    /// Is it the usual Claude that was asked for, by its name or by the folder?
    pub fn wants_usual(&self, name: Option<&str>) -> Result<bool> {
        Ok(match name {
            Some(name) => {
                let profiles = self.profiles()?;
                let profile = profiles.named(name)?;
                refuse_unmanaged(profile)?;
                profile.kind == Kind::Usual
            }
            None => match self.place()? {
                Some(place) => place.is_usual(&self.paths),
                None => self.named_by_terminal() == Some(usual_profile(self.home())),
            },
        })
    }

    pub fn profiles(&self) -> Result<Profiles> {
        Ok(Profiles::names(&self.store.load()?, &self.paths))
    }

    /// What no confined Claude may have in the folders it works in.
    pub fn doors(&self) -> Result<Doors> {
        Ok(Doors::known(&self.store.load()?, &self.paths))
    }

    /// The Claudes, and the agents envai only starts, at work in these
    /// profiles.
    pub fn live(&self, profiles: &[Profile]) -> Live {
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
        let live = sessions::at_work(live, &sessions::passing_places(), &self.paths.home);
        let usual = self.paths.usual_version();
        let profile = |home: &Path| profiles.iter().find(|profile| profile.home == home);
        let next = |home: &Path| profile(home)?.next_version(usual.as_ref());
        sessions::to_restart(live, next)
    }

    pub fn profiles_with_accounts(&self) -> Result<Profiles> {
        Ok(Profiles::read(
            &self.store.load()?,
            &self.paths,
            &SystemLogins::here(self.home()),
        ))
    }

    /// What a person calls it.
    pub fn name(&self, nest: &Nest) -> Result<String> {
        Ok(self.profiles()?.name_at(&nest.profile()))
    }

    /// A profile made by hand is not in the registry until it is changed.
    pub fn record(&self, nest: &Nest) -> Result<Record> {
        let registry = self.store.load()?;
        match registry.record(nest) {
            Some(record) => Ok(record.clone()),
            None if nest.is_shared() => Ok(Record::default()),
            None => bail!("{} is not in the list", nest.root().display()),
        }
    }

    pub fn change(
        &self,
        nest: &Nest,
        change: impl FnOnce(&mut Record) -> Result<()>,
    ) -> Result<()> {
        self.store.update(|registry| {
            if nest.is_shared() {
                registry.profiles.entry(nest.profile()).or_default();
            }
            let record = registry
                .record_mut(nest)
                .with_context(|| format!("{} is not in the list", nest.root().display()))?;
            change(record)
        })
    }

    /// Claude Code as Anthropic publishes it, for this computer, checked
    /// against Anthropic's own key.
    pub fn installer(&self) -> Result<Installer<'_>> {
        Ok(Installer {
            releases: SignedReleases {
                source: &self.releases,
                key: ReleaseKey::anthropic(),
                platform: Platform::here()?,
            },
            signature: binary_signature(self.paths.places.os),
            cache_dir: self.paths.cache_dir.clone(),
            official_versions: self.paths.official_versions(),
        })
    }

    pub fn terminal(&self) -> Option<Terminal> {
        let shell = Shell::parse(&std::env::var("SHELL").ok()?).ok()?;
        let zdotdir = std::env::var_os("ZDOTDIR").map(PathBuf::from);
        Some(Terminal::new(shell, self.home(), zdotdir.as_deref()))
    }

    /// From here on typing `claude` in the folder starts its own.
    /// `ENVAI_KEEP_SHELL=1` leaves the terminal's settings alone.
    pub fn make_typing_work(&self) -> Typing {
        let allowed = std::env::var_os("ENVAI_KEEP_SHELL").is_none();
        typing::set_up(self.terminal().as_ref(), allowed)
    }

    pub fn home(&self) -> &Path {
        &self.paths.home
    }
}

/// Versions, walls, bases and the rest are kept for Claude's profiles alone.
pub fn refuse_unmanaged(profile: &Profile) -> Result<()> {
    let agent = profile.agent.agent();
    if !agent.is_managed() {
        bail!(
            "{} is a profile of {}. envai does this for Claude profiles for now",
            profile.name,
            agent.title()
        )
    }
    Ok(())
}
