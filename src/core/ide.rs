//! The IDEs that start Claude by themselves, past the terminal. VS Code and
//! its kin take a program to start in place of their own Claude; those of
//! JetBrains type `claude` into their terminal, where envai is asked anyway.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use super::fsutil::{expand_home, private_dir, write_atomic};
use super::jsonc;

const SETTING: &str = "claudeCode.claudeProcessWrapper";
const EXTENSION: &str = "anthropic.claude-code-";
/// What it is called, where its settings are, where its extensions are.
const EDITORS: [(&str, &str, &str); 5] = [
    ("VS Code", "Code", ".vscode"),
    ("VS Code Insiders", "Code - Insiders", ".vscode-insiders"),
    ("VSCodium", "VSCodium", ".vscode-oss"),
    ("Cursor", "Cursor", ".cursor"),
    ("Windsurf", "Windsurf", ".windsurf"),
];
const PLUGIN: &str = "claude-code-jetbrains-plugin";
const PLUGIN_SETTINGS: &str = "options/claude-code-plugin-settings.xml";

/// What the extension tells its Claude of itself. A profile's one is told the
/// same; a key or an address is not among it.
pub const TOLD: [&str; 3] = [
    "CLAUDE_CODE_ENTRYPOINT",
    "CLAUDE_AGENT_SDK_VERSION",
    "CLAUDE_CODE_ENABLE_SDK_FILE_CHECKPOINTING",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    /// Every folder gets its own profile there.
    Ready,
    /// It can be set up.
    Unset,
    /// The person has named another program.
    Taken(String),
    Unreadable(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ide {
    pub name: String,
    pub state: State,
    /// Where envai writes itself in; an IDE that asks the terminal has none.
    settings: Option<PathBuf>,
}

/// Those on this Mac that have Claude in them.
pub fn found(home: &Path, wrapper: &Path) -> Vec<Ide> {
    let mut found = editors(home, wrapper);
    found.extend(jetbrains(home));
    found
}

fn editors(home: &Path, wrapper: &Path) -> Vec<Ide> {
    let known = EDITORS.iter();
    let known = known.filter(|(_, _, own)| has_extension(&home.join(own)));
    known
        .map(|(name, support, _)| {
            let dir = home.join("Library/Application Support").join(support);
            let settings = dir.join("User/settings.json");
            Ide {
                name: (*name).into(),
                state: state_of(&settings, home, wrapper),
                settings: Some(settings),
            }
        })
        .collect()
}

fn has_extension(own: &Path) -> bool {
    names_in(&own.join("extensions")).any(|name| name.starts_with(EXTENSION))
}

fn names_in(dir: &Path) -> impl Iterator<Item = String> {
    let entries = fs::read_dir(dir).into_iter().flatten().flatten();
    entries.filter_map(|entry| entry.file_name().into_string().ok())
}

fn state_of(settings: &Path, home: &Path, wrapper: &Path) -> State {
    let said = read(settings).and_then(|text| jsonc::text_of(&text, SETTING));
    match said {
        Err(error) => State::Unreadable(format!("{error:#}")),
        Ok(None) => State::Unset,
        Ok(Some(said)) if said.is_empty() || said == "null" => State::Unset,
        Ok(Some(said)) if expand_home(&said, home) == wrapper => State::Ready,
        Ok(Some(said)) => State::Taken(said),
    }
}

/// A file that is not there yet says nothing.
fn read(settings: &Path) -> Result<String> {
    match fs::read_to_string(settings) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(String::new()),
        read => read.context("its settings cannot be read"),
    }
}

/// The newest of each kind: an update leaves the settings of the one before.
fn jetbrains(home: &Path) -> Vec<Ide> {
    let dir = home.join("Library/Application Support/JetBrains");
    let mut newest = BTreeMap::new();
    let mut names: Vec<_> = names_in(&dir).collect();
    names.sort();
    for name in names {
        let at = name.find(|c: char| c.is_ascii_digit());
        let has_plugin = dir.join(&name).join("plugins").join(PLUGIN).is_dir();
        if let Some((product, version)) = at.map(|at| name.split_at(at)).filter(|_| has_plugin) {
            newest.insert(product.to_owned(), version.to_owned());
        }
    }
    let ides = newest.into_iter().map(|(product, version)| Ide {
        state: plugin_state(&dir.join(format!("{product}{version}"))),
        name: format!("{product} {version}"),
        settings: None,
    });
    ides.collect()
}

fn plugin_state(ide: &Path) -> State {
    let text = match read(&ide.join(PLUGIN_SETTINGS)) {
        Ok(text) => text,
        Err(error) => return State::Unreadable(format!("{error:#}")),
    };
    match command_in(&text) {
        None | Some("" | "claude") => State::Ready,
        Some(command) if command.starts_with("envai run") => State::Ready,
        Some(command) => State::Taken(command.into()),
    }
}

/// `<option name="claudeCommand" value="…" />`; the usual command is left out.
fn command_in(xml: &str) -> Option<&str> {
    let after = xml.split_once("name=\"claudeCommand\"")?.1;
    let value = after.split_once("value=\"")?.1;
    Some(value.split_once('"')?.0.trim())
}

impl Ide {
    pub fn can_be_set_up(&self) -> bool {
        self.state == State::Unset && self.settings.is_some()
    }

    pub fn is_set_up(&self) -> bool {
        self.state == State::Ready && self.settings.is_some()
    }

    pub fn set_up(&self, wrapper: &Path) -> Result<()> {
        let wrapper = wrapper.to_str().context("the path is not text")?;
        self.change(|text| jsonc::with_text(text, SETTING, wrapper))
    }

    pub fn take_back(&self) -> Result<()> {
        self.change(|text| jsonc::without(text, SETTING))
    }

    /// Through a link, as those who keep their settings in a repository have
    /// it, and for whom it could be read before.
    fn change(&self, how: impl FnOnce(&str) -> Result<String>) -> Result<()> {
        let Some(settings) = &self.settings else {
            return Ok(());
        };
        let changed = how(&read(settings)?)?;
        let file = settings.canonicalize().unwrap_or(settings.clone());
        let mode = fs::metadata(&file).ok().map(|found| found.permissions());
        if let Some(dir) = file.parent() {
            fs::create_dir_all(dir)?;
        }
        write_atomic(&file, changed.as_bytes())?;
        if let Some(mode) = mode {
            fs::set_permissions(&file, mode)?;
        }
        Ok(())
    }
}

/// What an editor is told to start: the profile of the folder where one is
/// used, and where none is, or envai is gone, the Claude the editor came with.
pub fn wrapper_file(config_dir: &Path) -> PathBuf {
    config_dir.join("ide/claude")
}

pub fn write_wrapper(file: &Path, envai: &Path) -> Result<()> {
    if let Some(dir) = file.parent() {
        private_dir(dir)?;
    }
    write_atomic(file, wrapper(envai).as_bytes())?;
    Ok(fs::set_permissions(
        file,
        fs::Permissions::from_mode(0o700),
    )?)
}

fn wrapper(envai: &Path) -> String {
    let quoted = envai.display().to_string().replace('\'', r"'\''");
    format!(
        r#"#!/bin/sh
# envai: an editor starts this in place of its own Claude, which it names first.
envai='{quoted}'
answer=0
"$envai" which --quiet 2>/dev/null || answer=$?
case $answer in
  0) exec "$envai" run --ide -- "$@" ;;
  1|126|127)
    case $1 in
      /*) exec "$@" ;;
      *) exec claude "$@" ;;
    esac
    ;;
  *) exec "$envai" which ;;
esac
"#
    )
}

/// Apart from its arguments, the Claude an editor names first.
pub fn named_first(args: &[OsString]) -> (Option<&Path>, &[OsString]) {
    match args.split_first() {
        Some((first, rest)) if is_program(Path::new(first)) => (Some(Path::new(first)), rest),
        _ => (None, args),
    }
}

fn is_program(path: &Path) -> bool {
    path.is_absolute() && path.is_file()
}
