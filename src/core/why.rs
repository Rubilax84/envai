//! May a confined Claude read and change this, and what decides it? Answered
//! from the very settings Claude is given.

use std::path::{Component, Path, PathBuf};

use serde_json::Value;

use super::config::NestConfig;
use super::confine::{self, CREDENTIALS, GIT, SHUT_BY_SANDBOX, STARTED};
use super::folders::Folders;
use super::github;
use super::isolation;
use super::nest::{NEST_DIR, Nest};
use super::paths::Paths;
use super::recall::earlier;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reason {
    /// The session starts there.
    Here,
    AllowEdit(PathBuf),
    AllowRead(PathBuf),
    /// A group the session is in gives the folder.
    Group(String, PathBuf),
    Base,
    /// The copies of the folder's earlier sessions.
    Earlier,
    Profile,
    /// The profile's own GitHub login, for its commands.
    GitHub,
    /// git, editors or the next Claude start it, without the walls.
    Started,
    Credentials,
    /// A toolchain or a cache.
    Builds,
    /// What it writes in passing goes there.
    Passing,
    /// The place of other sessions, of any kind.
    Shared,
    Home,
    OutsideHome,
    NotAmongFolders,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    pub may: bool,
    pub why: Reason,
}

/// Claude's own tools go by one set of rules, the commands it runs by another;
/// what the tools may not read is shut to both.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub tools_read: Verdict,
    pub tools_change: Verdict,
    pub commands_read: Verdict,
    pub commands_change: Verdict,
}

/// `path` under its real name, for a session in `cwd`.
pub fn explain(path: &Path, nest: &Nest, config: &NestConfig, paths: &Paths, cwd: &Path) -> Answer {
    let told = config.in_folder(cwd);
    let settings = isolation::settings(nest, &told, paths);
    let judge = Judge {
        path,
        nest,
        config,
        paths,
        cwd,
    };
    let files = |name: &str| patterns(&settings["sandbox"]["filesystem"][name]);
    let mut opened = patterns(&settings["permissions"]["additionalDirectories"]);
    opened.push(pattern(cwd));
    let mut writable = files("allowWrite");
    writable.extend([pattern(cwd), pattern(&confine::passing(nest))]);
    let mut unwritable = files("denyWrite");
    unwritable.extend(SHUT_BY_SANDBOX.map(|name| pattern(&cwd.join("**").join(name))));
    let denied = patterns(&settings["permissions"]["deny"]);
    let of = |tool: &str| -> Vec<String> {
        let rules = denied.iter();
        rules.filter_map(|rule| place_of(tool, rule)).collect()
    };
    let (login, edits) = (of("Read"), of("Edit"));
    let unreadable = [files("denyRead"), login.clone()].concat();
    Answer {
        tools_read: judge.among(&opened, &login),
        tools_change: judge.among(&opened, &edits),
        commands_read: judge.nearest(&files("allowRead"), &unreadable),
        commands_change: judge.among(&writable, &unwritable),
    }
}

struct Judge<'a> {
    path: &'a Path,
    nest: &'a Nest,
    config: &'a NestConfig,
    paths: &'a Paths,
    cwd: &'a Path,
}

impl Judge<'_> {
    /// Nothing but what is opened, and of it nothing that is shut.
    fn among(&self, opened: &[String], shut: &[String]) -> Verdict {
        let (opened, shut) = (self.closest(opened), self.closest(shut));
        let may = opened.is_some() && shut.is_none();
        let why = shut.or(opened).map(|rule| self.reason(&rule));
        Verdict {
            may,
            why: why.unwrap_or(Reason::NotAmongFolders),
        }
    }

    /// Everything, and of two rules the closer one.
    fn nearest(&self, opened: &[String], shut: &[String]) -> Verdict {
        let (opened, shut) = (self.closest(opened), self.closest(shut));
        let depth = |rule: &Option<String>| rule.as_ref().map(|rule| rule.split('/').count());
        let may = depth(&opened) >= depth(&shut);
        let why = if may { opened } else { shut };
        Verdict {
            may,
            why: why.map_or(Reason::OutsideHome, |rule| self.reason(&rule)),
        }
    }

    fn closest(&self, rules: &[String]) -> Option<String> {
        let found = rules.iter().filter(|rule| covers(rule, self.path));
        found.max_by_key(|rule| rule.split('/').count()).cloned()
    }

    fn reason(&self, rule: &str) -> Reason {
        let place = Path::new(rule);
        let is = |dir: &Path| dir == place;
        let profile = self.nest.profile();
        let of_profile =
            || place.starts_with(&profile) || self.nest.guarded().iter().any(|dir| is(dir));
        if is(&self.paths.home) {
            Reason::Home
        } else if is(&github::dir(self.nest)) {
            Reason::GitHub
        } else if of_profile() || in_nest(place) {
            Reason::Profile
        } else if is(self.cwd) || is(self.nest.root()) {
            Reason::Here
        } else if self.config.allow_edit.iter().any(|dir| is(dir)) {
            Reason::AllowEdit(place.into())
        } else if let Some(given) = self.group_giving(&is, |group| &group.edit) {
            given
        } else if self.config.base.as_deref().is_some_and(is) {
            Reason::Base
        } else if let Some(opened) = self.opened_to_read(place) {
            opened
        } else if confine::builds(self.paths).iter().any(|dir| is(dir)) {
            Reason::Builds
        } else if is_started(place) {
            Reason::Started
        } else if CREDENTIALS
            .iter()
            .any(|name| is(&self.paths.home.join(name)))
        {
            Reason::Credentials
        } else if is(&earlier::place(self.paths, self.nest.root(), &profile)) {
            Reason::Earlier
        } else if is(&confine::passing(self.nest)) {
            Reason::Passing
        } else {
            Reason::Shared
        }
    }

    /// The folder itself, or the one it was opened with: the folders beside
    /// those Claude works in stand for the one that holds them.
    fn opened_to_read(&self, place: &Path) -> Option<Reason> {
        if is_started(place) {
            return None;
        }
        let holds = |dir: &Path| place.starts_with(dir);
        let mut opened = self.config.allow_read.iter();
        let own = opened.find(|dir| holds(dir)).cloned();
        own.map(Reason::AllowRead)
            .or_else(|| self.group_giving(&holds, |group| &group.read))
    }

    fn group_giving(
        &self,
        fits: &dyn Fn(&Path) -> bool,
        list: fn(&Folders) -> &Vec<PathBuf>,
    ) -> Option<Reason> {
        self.config.groups_of(self.cwd).find_map(|(name, group)| {
            let dir = list(group).iter().find(|dir| fits(dir))?;
            Some(Reason::Group(name.into(), dir.clone()))
        })
    }
}

fn is_started(place: &Path) -> bool {
    let mut names = STARTED.iter().chain(&SHUT_BY_SANDBOX).chain([&GIT]);
    names.any(|name| place.ends_with(name))
}

fn in_nest(place: &Path) -> bool {
    let mut parts = place.components();
    parts.any(|part| part.as_os_str() == NEST_DIR)
}

fn patterns(list: &Value) -> Vec<String> {
    let list = list.as_array().into_iter().flatten();
    list.filter_map(Value::as_str).map(str::to_owned).collect()
}

fn pattern(dir: &Path) -> String {
    dir.to_string_lossy().into_owned()
}

/// What an `Edit(//folder/**)` shuts, or a `Read(//file)`.
fn place_of(tool: &str, rule: &str) -> Option<String> {
    let path = rule.strip_prefix(tool)?.strip_prefix("(/")?;
    let path = path.strip_suffix(')')?;
    let path = path.strip_suffix("/**").unwrap_or(path);
    Some(path.replace('\\', ""))
}

/// Is the path what the pattern says, or inside it? `**` is any folders, or
/// none, and a star is any rest of a name.
pub fn covers(pattern: &str, path: &Path) -> bool {
    let pattern: Vec<_> = pattern.split('/').filter(|part| !part.is_empty()).collect();
    let names = path.components().filter_map(|part| match part {
        Component::Normal(name) => name.to_str(),
        _ => None,
    });
    begins(&pattern, &names.collect::<Vec<_>>())
}

fn begins(pattern: &[&str], names: &[&str]) -> bool {
    let Some((first, rest)) = pattern.split_first() else {
        return true;
    };
    if *first == "**" {
        return (0..=names.len()).any(|skipped| begins(rest, &names[skipped..]));
    }
    names.split_first().is_some_and(|(name, inside)| {
        let same = match first.strip_suffix('*') {
            Some(start) => name.starts_with(start),
            None => name == first,
        };
        same && begins(rest, inside)
    })
}
