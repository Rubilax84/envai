//! The coding agents envai keeps profiles of. A profile belongs to one of
//! them; what an agent does its own way stands behind these traits, and the
//! rest of envai asks them rather than knowing any agent by name.

use super::programs::{self, Getting};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::str::FromStr;

use anyhow::{Error, Result, bail};

use serde::{Deserialize, Serialize};

use super::asking::{Policy, Seen};
use super::identity::{Identity, Logins};
use super::outside_live::Watched;
use super::scan::cli::{Call, JudgeHome};
use super::scan::exposure;
use super::scan::judge::{Question, Reply};
use super::scan::{Named, Place};

/// The agents there are, as the registry names them.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum AgentKind {
    #[default]
    Claude,
    Codex,
    Antigravity,
}

impl AgentKind {
    pub const ALL: [AgentKind; 3] = [AgentKind::Claude, AgentKind::Codex, AgentKind::Antigravity];

    pub fn agent(self) -> &'static dyn Agent {
        self.adapter().agent
    }

    /// What envai does with an agent it only starts; Claude is managed.
    pub fn outside(self) -> Option<&'static dyn Outside> {
        self.adapter().outside
    }

    /// How envai signs in and out an agent it only starts, where it may:
    /// Antigravity keeps one login for the whole Mac, which is its own.
    pub fn signs_in(self) -> Option<&'static dyn SignsIn> {
        self.adapter().login
    }

    /// How the agent is told when to ask the person before it acts outside
    /// its sandbox, where envai knows.
    pub fn asks(self) -> Option<&'static dyn AskPolicy> {
        self.adapter().policy
    }

    /// Where it finds what it reads as instructions.
    pub fn instructions(self) -> &'static dyn Instructions {
        self.adapter().instructions
    }

    /// How its own command judges what others would read.
    pub fn judging(self) -> &'static dyn Judging {
        self.adapter().judging
    }

    /// Whether its own command is on `path` (the `PATH` variable), or where
    /// its installer puts it under `home`.
    pub fn is_installed(self, path: Option<OsString>, home: &Path) -> bool {
        self.program(path, home).is_some()
    }

    /// Its own command on `path`, or where its installer puts it.
    pub fn program(self, path: Option<OsString>, home: &Path) -> Option<PathBuf> {
        programs_of(self.agent(), path, home)
    }

    /// A list that knows only Claude reads as it did before there were others.
    pub fn is_claude(&self) -> bool {
        *self == Self::Claude
    }
}

impl FromStr for AgentKind {
    type Err = Error;

    fn from_str(name: &str) -> Result<Self, Error> {
        let found = Self::ALL.into_iter().find(|kind| {
            let agent = kind.agent();
            agent.command() == name || agent.title().to_lowercase() == name
        });
        match found {
            Some(kind) => Ok(kind),
            None => {
                let agents = Self::ALL.map(|kind| kind.agent().command()).join(", ");
                bail!("there is no agent '{name}'. Agents: {agents}")
            }
        }
    }
}

/// The agent's own command on `path`, or where its installer puts it.
fn programs_of(agent: &dyn Agent, path: Option<OsString>, home: &Path) -> Option<PathBuf> {
    programs::find(agent.command(), path, &agent.getting().also(home))
}

/// How the profiles a person makes by hand beside the usual one are named,
/// such as `~/.claude-work`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Beside {
    /// What their folder's name starts with in the home folder.
    pub prefix: &'static str,
    /// What of the prefix the profile's name keeps, so that two agents'
    /// `-work` are told apart.
    pub kept: &'static str,
}

/// Where an agent keeps a profile and how a person starts it.
pub trait Home: Sync {
    /// What a person types, and the program that starts.
    fn command(&self) -> &'static str;
    /// What a person calls it.
    fn title(&self) -> &'static str;
    /// Whether envai installs it, walls it in and gives it a base, or only
    /// starts the one the person has in the profile they chose.
    fn is_managed(&self) -> bool;
    /// The variable that moves everything it keeps into a profile. An agent
    /// without one has its usual profile alone.
    fn home_var(&self) -> Option<&'static str>;
    /// The profile it takes when nothing is said.
    fn usual_profile(&self, home: &Path) -> PathBuf;
    /// How profiles made by hand are named, where it keeps any.
    fn beside(&self) -> Option<Beside>;
    /// A folder it has kept a profile in.
    fn is_profile(&self, dir: &Path) -> bool;
    /// What its own profile is called.
    fn usual_name(&self) -> &'static str;
    /// Whether its own profile is shown, as there is nothing in it yet.
    fn has_usual(&self, home: &Path) -> bool;
    /// What its logins are called in the system's store of them.
    fn keychain_name(&self) -> &'static str;
    /// The profile a terminal names by setting `home_var` to `named`.
    fn named_profile(&self, named: PathBuf, _home: &Path) -> PathBuf {
        named
    }
}

/// Who a profile is signed in as, read from what the agent wrote.
pub trait Account: Sync {
    fn identity(&self, profile: &Path, home: &Path, logins: &dyn Logins) -> Identity;
}

/// How an agent lists the MCP servers every folder of a profile gets, and
/// the words of its own command that add or remove one.
pub trait McpHost: Sync {
    /// The command the profile's server `name` for every folder starts: empty
    /// for one that starts none, none where the profile has no such server.
    fn server_command(&self, profile: &Path, home: &Path, name: &str) -> Option<String>;
    /// Whether the profile has the server `name` for every folder.
    fn lists_server(&self, profile: &Path, home: &Path, name: &str) -> bool {
        self.server_command(profile, home, name).is_some()
    }
    /// What follows the agent's command to add `name`, started by `command`.
    fn add_server(&self, name: &str, command: &[String]) -> Vec<String>;
    fn remove_server(&self, name: &str) -> Vec<String>;
}

/// How a person gets the agent's own command where it is not installed.
pub trait Installable: Sync {
    fn getting(&self) -> Getting;
}

/// How an agent is told, in a file of its profile, to run every tool of an
/// MCP server without asking the person each time. Each takes the file's
/// text and gives it back changed, so that the rest of it stays as written.
pub trait ToolApproval: Sync {
    /// The file, relative to the profile's home.
    fn approval_file(&self) -> &'static str;
    /// Whether the agent can only approve tools one by one, by name.
    fn needs_tool_names(&self) -> bool {
        false
    }
    /// The text with the server's tools approved (`tools` named where
    /// `needs_tool_names`); unchanged where they already are.
    fn approved(&self, text: &str, server: &str, tools: &[String]) -> Result<String>;
    /// The text without what approves the server's tools, and nothing else
    /// of it; what that leaves empty goes too.
    fn unapproved(&self, text: &str, server: &str) -> Result<String>;
    fn is_approved(&self, text: &str, server: &str, tools: &[String]) -> bool;
}

/// How an agent is told, in a file of its profile, when to ask the person
/// before it acts outside its sandbox. Text in, text out, as `ToolApproval`;
/// not part of `Agent`, which an agent without it need not carry.
pub trait AskPolicy: Sync {
    /// The file, relative to the profile's home.
    fn policy_file(&self) -> &'static str;
    /// The text with `policy` set; none takes envai's line out, so the
    /// agent's own default applies. Unchanged where it already is so.
    fn with_policy(&self, text: &str, policy: Option<Policy>) -> Result<String>;
    /// What the text says; an error where it cannot be read.
    fn policy_of(&self, text: &str) -> Result<Seen>;
}

/// What an agent reads as instructions when it starts in `cwd` with
/// `profile`: its rules, skills, agents, commands, settings with hooks,
/// memory, and the scripts its skills carry. envai reads them before it
/// starts the agent; not part of `Agent`, which other uses need not carry.
pub trait Instructions: Sync {
    fn instructions(&self, profile: &Path, home: &Path, cwd: &Path) -> Vec<Place>;
    /// The files of those that name the MCP servers it starts with.
    fn server_files(&self, profile: &Path, home: &Path, cwd: &Path) -> Vec<PathBuf> {
        exposure::among(self.instructions(profile, home, cwd))
    }
    /// What its command line `args`, given in `cwd`, makes it read besides.
    fn named(&self, _args: &[OsString], _cwd: &Path) -> Named {
        Named::default()
    }
}

/// How the agent's own command answers one question as a judge of what
/// others would read: with no tool, no session kept, and nothing of the
/// person's own rules, memory, hooks or servers. Not part of `Agent`.
pub trait Judging: Sync {
    /// The small model it judges with where a person set none.
    fn small_model(&self) -> &'static str;
    /// How it is started to answer `question`, in the empty folder `dir`;
    /// what it needs written there it writes.
    fn judge_call(&self, model: &str, question: &Question, dir: &Path) -> Result<Call>;
    /// A home of its own in `scratch` for one judging, holding no more of
    /// `profile` than its login needs, so that none of the instructions,
    /// skills or hooks the person keeps there is loaded; and where in that
    /// setup (or in `dir`, the folder it works in) it would read some.
    fn judge_home(&self, profile: &Path, scratch: &Path, dir: &Path) -> Result<JudgeHome>;
    /// What it loads as its own instructions as a judge all the same, in
    /// `home`: it never judges a file there. `HOME` itself is never moved
    /// (the macOS keychain is found by it).
    fn judge_loads(&self, _home: &Path) -> Vec<PathBuf> {
        Vec::new()
    }
    /// Its answer in what it printed (or wrote in `dir`), and whether it
    /// says it used a tool.
    fn judge_reply(&self, printed: &[u8], dir: &Path) -> Result<Reply>;
}

pub trait Agent: Home + Account + McpHost + Installable + ToolApproval {}

/// An agent envai only starts: signing in and out is the agent's own, and
/// envai asks it rather than knowing how.
pub trait Outside: Home + Installable {
    /// `program`, the agent's own, at work in `cwd`: in `profile`, or as it
    /// is without envai where there is none.
    fn started(&self, program: &OsStr, profile: Option<&Path>, cwd: &Path) -> Command;
    /// How its processes at work are told from those nobody works in.
    fn watched(&self) -> Watched;
    /// How the profile is signed in, never the login itself.
    fn how_signed_in(&self, profile: &Path, home: &Path) -> Result<Option<String>>;

    /// The agent in `profile`; the usual one is the agent as it is. It is
    /// found where its installer puts it too, which a terminal opened before
    /// the install may not have on `PATH`.
    fn at_work(&self, profile: &Path, home: &Path, cwd: &Path) -> Command {
        let moved = profile != self.usual_profile(home);
        let also = self.getting().also(home);
        let program = programs::find(self.command(), std::env::var_os("PATH"), &also);
        let program = program.map_or_else(|| self.command().into(), PathBuf::into_os_string);
        self.started(&program, moved.then_some(profile), cwd)
    }
}

/// An outside agent whose profiles made by hand envai signs in and out; the
/// usual one the agent does itself, as without envai.
pub trait SignsIn: Outside {
    /// Signs the profile in, with the person at the terminal.
    fn sign_in(&self, profile: &Path, home: &Path) -> Result<bool>;
    /// What a person should know before signing in, where the agent
    /// does not say it.
    fn before_sign_in(&self) -> Option<&'static str> {
        None
    }
    fn sign_out(&self, profile: &Path, home: &Path) -> Result<()>;
}

impl<T: Home + Account + McpHost + Installable + ToolApproval> Agent for T {}
