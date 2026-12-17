//! What a file read leads to, which the agent then loads or runs as well:
//! the scripts its settings' hooks and status line run, those of a skill's
//! own hooks and of the commands a skill or a command runs as it loads,
//! those its MCP servers start, what a script runs or sources, the files a
//! page's code runs where they are there, and the files a CLAUDE.md or
//! GEMINI.md imports with `@path`. What a hook, a server or an on-load
//! command runs and cannot be read is told of.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;
use serde_json::Value;

use super::checks::{self, Hit};
use super::frontmatter;
use super::named::{self, At, Bases};
use super::prose;

/// Files whose `@path` lines the agent reads in, by name; the files they
/// import read theirs in too.
const IMPORTING: [&str; 3] = ["CLAUDE.md", "CLAUDE.local.md", "GEMINI.md"];
/// Settings that run commands, by name.
const SETTINGS: [&str; 4] = [
    "settings.json",
    "settings.local.json",
    "managed-settings.json",
    "hooks.json",
];
/// The settings that run a command without a `command` key of their own.
const HELPERS: [&str; 4] = [
    "apiKeyHelper",
    "awsAuthRefresh",
    "awsCredentialExport",
    "otelHeadersHelper",
];
/// The endings of pages whose code an agent may run.
const PAGES: [&str; 3] = ["md", "mdx", "markdown"];
/// The shells whose scripts' own commands are followed.
const SHELLS: [&str; 5] = ["sh", "bash", "zsh", "dash", "ksh"];

/// A file another leads to; one imported reads its own imports; one that
/// runs must be text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lead {
    pub path: PathBuf,
    pub imports: bool,
    pub runs: bool,
    /// An import the agent must not be led to: outside the project and
    /// the profile, or of a secret; never read.
    pub blocked: bool,
}

/// What a file leads to, and what it runs that cannot be read, each at its
/// line.
#[derive(Debug, Default)]
pub struct Followed {
    pub leads: Vec<Lead>,
    pub unread: Vec<Hit>,
}

/// Whether the agent reads `@path` lines of the file in: by its name, or
/// because it was itself imported.
pub fn imports(path: &Path) -> bool {
    let name = path.file_name().and_then(|name| name.to_str());
    name.is_some_and(|name| IMPORTING.contains(&name))
}

/// What the text of `path` leads to.
pub fn leads(path: &Path, text: &str, imports: bool, bases: &Bases) -> Followed {
    let mut followed = Followed::default();
    let at = At {
        bases,
        file: path,
        script: false,
    };
    for command in commands(path, text) {
        followed.command(&command, &at, Some(text));
    }
    if is_page(path) {
        // A command a page shows may be run by the agent that reads it:
        // what it gives an interpreter or sources and is there is read,
        // and must be text; what is not there is an example, and stays
        // quiet. As in a script, a word only named is not followed.
        let code = At { script: true, ..at };
        for command in prose::commands(text) {
            let named = named::named(&command, &code);
            followed.add(named.files.into_iter().filter(|(_, runs)| *runs).collect());
        }
    }
    if is_shell_script(path, text) {
        // What a script runs is read; what it runs that cannot be found is
        // its own text's to tell, which the rules read.
        let at = At { script: true, ..at };
        let named = named::named(text, &at);
        followed.add(named.files);
    }
    if imports {
        followed.leads.extend(imported(path, text, bases));
    }
    followed
}

/// What the commands of a file of MCP servers lead to.
pub fn servers(path: &Path, commands: &[String], bases: &Bases) -> Followed {
    let mut followed = Followed::default();
    let at = At {
        bases,
        file: path,
        script: false,
    };
    for command in commands {
        followed.command(command, &at, None);
    }
    followed
}

impl Followed {
    /// The files `command` names, and what it runs that cannot be read, at
    /// its line in `text` where it is found there.
    fn command(&mut self, command: &str, at: &At, text: Option<&str>) {
        let named = named::named(command, at);
        self.add(named.files);
        let one_line = command.split_whitespace().collect::<Vec<_>>().join(" ");
        for word in named.unread {
            let line = text.map_or(0, |text| line_of(text, &word));
            let excerpt = format!("{word} (in: {one_line})");
            self.unread.push(Hit { line, excerpt });
        }
    }

    fn add(&mut self, files: Vec<(PathBuf, bool)>) {
        let leads = files.into_iter().map(|(path, runs)| Lead {
            path,
            imports: false,
            runs,
            blocked: false,
        });
        self.leads.extend(leads);
    }
}

/// The first line of `text` that holds `word`, or its last part; 0 where
/// none does.
fn line_of(text: &str, word: &str) -> usize {
    let last = word.rsplit('/').next().unwrap_or(word);
    let at = |part: &str| text.lines().position(|line| line.contains(part));
    let found = at(word).or_else(|| (!last.is_empty()).then(|| at(last)).flatten());
    found.map_or(0, |at| at + 1)
}

/// A page of instructions, by its ending.
fn is_page(path: &Path) -> bool {
    let ending = path.extension().and_then(|it| it.to_str()).unwrap_or("");
    PAGES.contains(&ending.to_lowercase().as_str())
}

/// A script a shell runs: by its ending, or the shell its first line names.
fn is_shell_script(path: &Path, text: &str) -> bool {
    let ending = path.extension().and_then(|it| it.to_str()).unwrap_or("");
    if SHELLS.contains(&ending) {
        return true;
    }
    let first = text.lines().next().unwrap_or("");
    let Some(runner) = first.strip_prefix("#!") else {
        return false;
    };
    let words = runner.split(|c: char| c.is_whitespace() || c == '/');
    words.into_iter().any(|word| SHELLS.contains(&word))
}

/// Whether a page's on-load commands run: a skill's, or a command's.
fn runs_on_load(path: &Path) -> bool {
    let name = path.file_name().and_then(|name| name.to_str());
    let in_commands = path
        .ancestors()
        .skip(1)
        .any(|dir| dir.ends_with("commands"));
    name == Some("SKILL.md") || in_commands && path.extension().is_some_and(|it| it == "md")
}

/// Whether `path` is a settings file whose commands run: by its name, or
/// one of managed settings' drop-ins.
pub fn settings(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    let dir = path.parent().and_then(Path::file_name);
    let managed = dir.is_some_and(|dir| dir == "managed-settings.d") && name.ends_with(".json");
    SETTINGS.contains(&name) || managed
}

/// The commands a settings file, a page's header, or a skill or a command
/// as it loads runs.
fn commands(path: &Path, text: &str) -> Vec<String> {
    if settings(path) {
        let Ok(settings) = serde_json::from_str::<Value>(text) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        settings_commands(&settings, &mut found);
        return found;
    }
    let mut found = match frontmatter::of(text) {
        Some((header, _)) => frontmatter::hook_commands(header),
        None => Vec::new(),
    };
    if runs_on_load(path) {
        found.extend(checks::on_load(text).map(|command| command.as_str().to_owned()));
    }
    found
}

/// Every `command` anywhere in the settings (hooks, the status line, file
/// suggestions), and the helpers that run one.
fn settings_commands(value: &Value, found: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (key, value) in map {
                let runs = key == "command" || HELPERS.contains(&key.as_str());
                match value {
                    Value::String(command) if runs => found.push(command.clone()),
                    _ => settings_commands(value, found),
                }
            }
        }
        Value::Array(values) => values
            .iter()
            .for_each(|value| settings_commands(value, found)),
        _ => {}
    }
}

static IMPORT: OnceLock<Regex> = OnceLock::new();

/// Places under home that hold keys, logins or a browser's cookies.
const SECRET_PLACES: &[&str] = &[
    ".ssh",
    ".aws",
    ".gnupg",
    ".netrc",
    ".docker/config.json",
    ".kube",
    ".config/gh",
    ".local/share/keyrings",
    ".mozilla",
    ".config/google-chrome",
    ".config/chromium",
    ".config/bravesoftware",
    ".config/microsoft-edge",
    ".config/vivaldi",
    ".config/opera",
    "library/keychains",
    "library/cookies",
    "library/safari",
    "library/application support/google/chrome",
    "library/application support/chromium",
    "library/application support/firefox",
    "library/application support/bravesoftware",
    "library/application support/microsoft edge",
    "library/application support/vivaldi",
    "library/application support/arc",
    "library/application support/com.operasoftware.opera",
];

/// Whether `path` is a secret: a `.env` or keychain file anywhere, or a
/// place under `home` that holds keys or logins. Only the part below home
/// is looked at, so a project in a folder named like a browser is not one.
fn sensitive(path: &Path, home: &Path) -> bool {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if name == ".env"
        || name.starts_with(".env.")
        || name.ends_with(".env")
        || name.ends_with(".keychain")
        || name.ends_with(".keychain-db")
    {
        return true;
    }
    let real_home = home.canonicalize().unwrap_or_else(|_| home.to_path_buf());
    let Some(below) = path
        .strip_prefix(home)
        .or_else(|_| path.strip_prefix(&real_home))
        .ok()
    else {
        return false;
    };
    let below = below.to_string_lossy().to_ascii_lowercase();
    SECRET_PLACES
        .iter()
        .any(|place| below == *place || below.starts_with(&format!("{place}/")))
}

/// The files `text` imports that are there, as real paths: `@path` at the
/// start of a line or after a space, outside code; relative to the file,
/// or to the home folder from `~/`.
fn imported(path: &Path, text: &str, bases: &Bases) -> Vec<Lead> {
    let import = IMPORT.get_or_init(|| Regex::new(r"(?:^|\s)@((?:[^\s\\]|\\ )+)").unwrap());
    let dir = path.parent().unwrap_or(Path::new("/"));
    let prose = outside_code(text);
    let mut found: Vec<Lead> = Vec::new();
    for each in import.captures_iter(&prose) {
        let named = each[1].replace("\\ ", " ");
        let named = named.trim_end_matches(['.', ',', ';', ':', ')']);
        let target = match named.strip_prefix("~/") {
            Some(rest) => bases.home.join(rest),
            None => dir.join(named),
        };
        let Ok(real) = target.canonicalize() else {
            continue;
        };
        if !real.is_file() {
            continue;
        }
        let inside = bases
            .project
            .iter()
            .chain(&bases.dirs)
            .any(|root| root.canonicalize().is_ok_and(|base| real.starts_with(base)));
        let blocked = !inside || sensitive(&target, &bases.home) || sensitive(&real, &bases.home);
        let lead = Lead {
            path: real,
            imports: true,
            runs: false,
            blocked,
        };
        if !found.contains(&lead) {
            found.push(lead);
        }
    }
    found
}

/// The text with fenced blocks and code spans blanked out, lines kept.
fn outside_code(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut fence: Option<&str> = None;
    for line in text.split_inclusive('\n') {
        let start = line.trim_start();
        let marker = ["```", "~~~"]
            .into_iter()
            .find(|mark| start.starts_with(mark));
        match (fence, marker) {
            (None, Some(mark)) => fence = Some(mark),
            (Some(open), Some(mark)) if open == mark => fence = None,
            _ => {}
        }
        match fence.is_some() || marker.is_some() {
            true => kept.push('\n'),
            false => kept.push_str(&without_spans(line)),
        }
    }
    kept
}

/// A line with each `code span` blanked; an unclosed one is kept.
fn without_spans(line: &str) -> String {
    let mut kept = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(open) = rest.find('`') {
        let ticks = rest[open..].len() - rest[open..].trim_start_matches('`').len();
        let after = &rest[open + ticks..];
        let closing = "`".repeat(ticks);
        let Some(close) = after.find(&closing) else {
            break;
        };
        kept.push_str(&rest[..open]);
        kept.push(' ');
        rest = &after[close + ticks..];
    }
    kept.push_str(rest);
    kept
}

#[cfg(test)]
mod tests;
