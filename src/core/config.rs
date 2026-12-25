use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

use super::agent::AgentKind;
use super::confine::can_hold;
use super::fsutil::{expand_home, tilde};
use super::groups::Groups;
use super::named::{self, Named};
use super::recall::mask::mask;
use super::release::Channel;
use super::scan::only::Only;
use super::servers;
use super::sites;
use super::strictness::Strictness;

/// What a person can set for one folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct NestConfig {
    pub base: Option<PathBuf>,
    pub channel: Channel,
    pub confine: bool,
    /// Every agent started here only where each guarantee holds. Not written
    /// while off, so an older envai still reads the list.
    #[serde(skip_serializing_if = "Strictness::is_off")]
    pub strict: Strictness,
    /// The commands of Claude held in its sandbox without the other walls.
    /// Not written while off, as `strict`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub sandbox_commands: bool,
    pub allow_read: Vec<PathBuf>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub allow_edit: Vec<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allow_net: Named,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allow_mcp: Named,
    /// Masked copies of the folder's earlier sessions for a confined one.
    /// Not written while off, as `strict`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub allow_recall: bool,
    /// Who alone may be sent the files here for the scan's second opinion.
    /// Not written while unset, as `strict`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub judge: Option<Only>,
    #[serde(skip_serializing_if = "Groups::is_empty")]
    pub groups: Groups,
    pub inherit: bool,
    pub env: BTreeMap<String, String>,
    pub env_keep: Vec<String>,
    pub args: Vec<String>,
    /// Where gh keeps the GitHub login for the profile's folders, if not in
    /// its own place.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gh_config: Option<PathBuf>,
}

impl Default for NestConfig {
    fn default() -> Self {
        Self {
            base: None,
            channel: Channel::Usual,
            confine: false,
            strict: Strictness::Off,
            sandbox_commands: false,
            allow_read: Vec::new(),
            allow_edit: Vec::new(),
            allow_net: None,
            allow_mcp: None,
            allow_recall: false,
            judge: None,
            groups: Groups::new(),
            inherit: false,
            env: BTreeMap::new(),
            env_keep: Vec::new(),
            args: Vec::new(),
            gh_config: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Base,
    Channel,
    Confine,
    Strict,
    SandboxCommands,
    AllowRead,
    AllowEdit,
    AllowNet,
    AllowMcp,
    AllowRecall,
    Judge,
    Inherit,
    Env,
    EnvKeep,
    Args,
    GhConfig,
}

impl Key {
    pub const ALL: [Key; 16] = [
        Key::Base,
        Key::Channel,
        Key::Confine,
        Key::Strict,
        Key::SandboxCommands,
        Key::AllowRead,
        Key::AllowEdit,
        Key::AllowNet,
        Key::AllowMcp,
        Key::AllowRecall,
        Key::Judge,
        Key::Inherit,
        Key::Env,
        Key::EnvKeep,
        Key::Args,
        Key::GhConfig,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Key::Base => "base",
            Key::Channel => "channel",
            Key::Confine => "confine",
            Key::Strict => "strict",
            Key::SandboxCommands => "sandbox-commands",
            Key::AllowRead => "allow-read",
            Key::AllowEdit => "allow-edit",
            Key::AllowNet => "allow-net",
            Key::AllowMcp => "allow-mcp",
            Key::AllowRecall => "allow-recall",
            Key::Judge => "judge",
            Key::Inherit => "inherit",
            Key::Env => "env",
            Key::EnvKeep => "env-keep",
            Key::Args => "args",
            Key::GhConfig => "gh-config",
        }
    }

    pub fn help(self) -> &'static str {
        match self {
            Key::Base => "folder with shared skills, rules and settings, or none",
            Key::Channel => "usual, stable, latest, or a version such as 2.1.330",
            Key::Confine => "keep Claude's file access inside the folder",
            Key::Strict => "on: start only where every guarantee holds; whole: no hooks or servers",
            Key::SandboxCommands => {
                "commands change only the folder and allow-edit, and run nowhere else"
            }
            Key::AllowRead => "extra folders readable while confined, comma separated",
            Key::AllowEdit => {
                "extra folders it may change while confined or sandboxed, comma separated"
            }
            Key::AllowNet => "sites it may reach while confined or sandboxed: any, none, or a list",
            Key::AllowMcp => "MCP servers it takes: any, none, or a list",
            Key::AllowRecall => "masked copies of the folder's earlier sessions while confined",
            Key::Judge => "who alone may judge its files: off, local, claude, codex, antigravity",
            Key::Inherit => "read CLAUDE.md of the parent folders too",
            Key::Env => "NAME=value pairs for Claude, comma separated",
            Key::EnvKeep => "ANTHROPIC_* and CLAUDE_* variables let through",
            Key::Args => "arguments for every start, comma separated",
            Key::GhConfig => "folder of gh's GitHub login in the profile's folders, or none",
        }
    }

    pub fn parse(raw: &str) -> Result<Self> {
        match Self::ALL.into_iter().find(|key| key.name() == raw) {
            Some(key) => Ok(key),
            None => {
                let known: Vec<_> = Self::ALL.iter().map(|key| key.name()).collect();
                bail!("no setting called '{raw}'. Settings: {}", known.join(", "))
            }
        }
    }
}

const HIDDEN: &str = "hidden";

impl NestConfig {
    /// Whether Claude's commands run in its sandbox and nowhere else: one of
    /// the walls, or the only one.
    pub fn holds_commands(&self) -> bool {
        self.confine || self.sandbox_commands
    }

    /// Whether a session gets copies of the folder's earlier ones: without
    /// walls it needs none, and with no hooks it could not be told of them.
    pub fn gives_earlier(&self) -> bool {
        self.confine && self.allow_recall && !self.strict.is_whole()
    }

    pub fn get(&self, key: Key, home: &Path) -> String {
        match key {
            Key::Base => self
                .base
                .as_ref()
                .map_or("none".into(), |path| tilde(path, home)),
            Key::Channel => self.channel.to_string(),
            Key::Confine => on_off(self.confine).into(),
            Key::Strict => self.strict.to_string(),
            Key::SandboxCommands => on_off(self.sandbox_commands).into(),
            Key::AllowRead => join(self.allow_read.iter().map(|path| tilde(path, home))),
            Key::AllowEdit => join(self.allow_edit.iter().map(|path| tilde(path, home))),
            Key::AllowNet => named::show(&self.allow_net),
            Key::AllowMcp => named::show(&self.allow_mcp),
            Key::AllowRecall => on_off(self.allow_recall).into(),
            Key::Judge => Only::shown(self.judge),
            Key::Inherit => on_off(self.inherit).into(),
            Key::Env => join(
                self.env
                    .iter()
                    .map(|(name, value)| format!("{name}={value}")),
            ),
            Key::EnvKeep => join(self.env_keep.iter().cloned()),
            Key::Args => join(masked_args(&self.args).into_iter()),
            Key::GhConfig => self
                .gh_config
                .as_ref()
                .map_or("none".into(), |path| tilde(path, home)),
        }
    }

    /// The same for a screen somebody may be looking over: the variables by
    /// their names, for a value can be a token. Asked for by name it is told.
    pub fn shown(&self, key: Key, home: &Path) -> String {
        match key {
            Key::Env if !self.env.is_empty() => {
                format!("{} (values hidden)", join(self.env.keys().cloned()))
            }
            key => self.get(key, home),
        }
    }

    /// What a script may be given, without the values of the variables
    /// and with the secrets of the arguments masked.
    pub fn without_values(&self) -> Self {
        let hidden = |name: &String| (name.clone(), HIDDEN.to_owned());
        Self {
            env: self.env.keys().map(hidden).collect(),
            args: masked_args(&self.args),
            ..self.clone()
        }
    }

    pub fn set(&mut self, key: Key, raw: &str, home: &Path) -> Result<()> {
        match key {
            Key::Base if matches!(raw, "none" | "") => self.base = None,
            Key::Base => self.base = Some(existing_dir(raw, home)?),
            Key::Channel => self.channel = raw.parse()?,
            Key::Confine => self.confine = parse_bool(raw)?,
            Key::Strict => self.strict = raw.parse()?,
            Key::SandboxCommands => self.sandbox_commands = parse_bool(raw)?,
            Key::AllowRead => {
                self.allow_read = split(raw)
                    .map(|item| existing_dir(item, home))
                    .collect::<Result<_>>()?;
            }
            Key::AllowEdit => {
                self.allow_edit = split(raw)
                    .map(|item| editable_dir(item, home))
                    .collect::<Result<_>>()?;
            }
            Key::AllowNet => self.allow_net = named::parse(raw, sites::checked)?,
            Key::AllowMcp => self.allow_mcp = named::parse(raw, servers::checked)?,
            Key::AllowRecall => self.allow_recall = parse_bool(raw)?,
            Key::Judge => self.judge = Only::typed(raw.trim())?,
            Key::Inherit => self.inherit = parse_bool(raw)?,
            Key::Env => self.env = split(raw).map(parse_env).collect::<Result<_>>()?,
            Key::EnvKeep => {
                self.env_keep = split(raw)
                    .map(|name| checked_name(name).map(str::to_owned))
                    .collect::<Result<_>>()?;
            }
            Key::Args => self.args = split(raw).map(str::to_owned).collect(),
            Key::GhConfig if matches!(raw, "none" | "") => self.gh_config = None,
            Key::GhConfig => self.gh_config = Some(gh_dir(raw, home)?),
        }
        Ok(())
    }
}

/// The arguments as they may be shown: what recall's masker takes for a
/// secret is masked, each argument read after the one before it, so a flag
/// tells what its value is (`--password`, then the password). The rest stays
/// as it is, for the setting to be read at all. An argument with a tab in it
/// would blur where one ends, so then every one is hidden.
fn masked_args(args: &[String]) -> Vec<String> {
    let masked = mask(&args.join("\t"));
    let pieces: Vec<String> = masked.split('\t').map(str::to_owned).collect();
    match pieces.len() == args.len() {
        true => pieces,
        false => vec![HIDDEN.to_owned(); args.len()],
    }
}

fn on_off(value: bool) -> &'static str {
    if value { "on" } else { "off" }
}

fn join(items: impl Iterator<Item = String>) -> String {
    let joined = items.collect::<Vec<_>>().join(",");
    if joined.is_empty() {
        "none".into()
    } else {
        joined
    }
}

fn split(raw: &str) -> impl Iterator<Item = &str> {
    let raw = if raw == "none" { "" } else { raw };
    raw.split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
}

fn parse_bool(raw: &str) -> Result<bool> {
    match raw {
        "on" | "true" | "yes" | "1" => Ok(true),
        "off" | "false" | "no" | "0" => Ok(false),
        _ => bail!("expected on or off, got '{raw}'"),
    }
}

fn parse_env(raw: &str) -> Result<(String, String)> {
    let Some((name, value)) = raw.split_once('=') else {
        bail!("expected NAME=value, got '{raw}'")
    };
    Ok((checked_name(name)?.to_owned(), value.to_owned()))
}

fn checked_name(name: &str) -> Result<&str> {
    let valid = !name.is_empty()
        && !name.starts_with(|c: char| c.is_ascii_digit())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !valid {
        bail!("'{name}' is not a variable name")
    }
    // The variable that places a profile. Setting it by hand would point the
    // folder at another login, which is the one thing this tool prevents.
    if AgentKind::ALL
        .iter()
        .any(|kind| kind.agent().home_var() == Some(name))
    {
        bail!("{name} is set by envai: it is what keeps the login in this folder")
    }
    Ok(name)
}

/// A folder for gh to keep a login in: one gh has not made yet is fine, as
/// `gh auth login` makes it, but whatever is there must be a folder.
fn gh_dir(raw: &str, home: &Path) -> Result<PathBuf> {
    let path = expand_home(raw, home);
    if !path.is_absolute() {
        bail!("{raw} is not a full path. Name it from / or ~")
    }
    match path.canonicalize() {
        Ok(real) if real.is_dir() => Ok(real),
        Ok(_) => bail!("{raw} is not a folder"),
        Err(_) if path.symlink_metadata().is_ok() => bail!("{raw} links to nothing"),
        Err(_) => Ok(path),
    }
}

pub fn editable_dir(raw: &str, home: &Path) -> Result<PathBuf> {
    let dir = existing_dir(raw, home)?;
    if !can_hold(&dir, home) {
        bail!("{raw} holds everything you have. Name the folders Claude works in")
    }
    Ok(dir)
}

pub fn existing_dir(raw: &str, home: &Path) -> Result<PathBuf> {
    let path = expand_home(raw, home);
    match path.canonicalize() {
        Ok(real) if real.is_dir() => Ok(real),
        Ok(_) => bail!("{raw} is not a folder"),
        Err(_) => bail!("there is no folder {raw}"),
    }
}
