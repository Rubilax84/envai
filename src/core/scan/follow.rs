//! What a file read leads to, which the agent then loads or runs as well:
//! the scripts its settings' hooks and status line run, those of a skill's
//! own hooks and of the commands a skill or a command runs as it loads,
//! those its MCP servers start, what a script runs or sources, the files a
//! page's code runs where they are there, and the files a CLAUDE.md or
//! GEMINI.md imports with `@path`. What a hook, a server or an on-load
//! command runs and cannot be read is told of; a secret any of them leads
//! to is told of and never read.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;
use serde_json::Value;

use super::checks::{self, Hit};
use super::codex_config;
use super::frontmatter;
use super::named::{self, At, Bases};
use super::prose;
use super::rules::{Rule, SECRET_FILE, SECRET_IMPORT, SECRET_NEAR};
use super::secrets::{Secret, secret, sensitive};
use super::servers;
use super::shells::Shells;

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
    /// Why the agent must not be led to it, never read: a secret, or an
    /// import outside the project and the profile.
    pub blocked: Option<&'static Rule>,
}

/// What a file leads to, and what it runs that cannot be read, each at its
/// line.
#[derive(Debug, Default)]
pub struct Followed {
    pub codex_servers: Option<Vec<String>>,
    pub server_scripts: Vec<PathBuf>,
    pub leads: Vec<Lead>,
    pub unread: Vec<Hit>,
}

/// How the agent reads a file beyond what its name says: because of what
/// led to it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Reads {
    /// Its `@path` lines are read in.
    pub imports: bool,
    /// Its commands run, as those of settings do.
    pub settings: bool,
    /// The commands of a page run as it loads.
    pub on_load: bool,
}

/// Whether the agent reads `@path` lines of the file in, by its name.
pub fn imports(path: &Path) -> bool {
    let name = path.file_name().and_then(|name| name.to_str());
    name.is_some_and(|name| IMPORTING.contains(&name))
}

/// What the text of `path`, read as its name and `reads` say, leads to.
pub fn leads(path: &Path, text: &str, reads: Reads, bases: &Bases) -> Followed {
    let mut followed = Followed::default();
    let at = At {
        bases,
        file: path,
        script: false,
        shells: Shells::here(),
    };
    if codex_config::is_config(path) {
        followed.codex(text, &at);
    } else {
        for command in commands(path, text, reads) {
            followed.command(&command, &at, Some(text));
        }
    }
    if is_page(path) {
        // A command a page shows may be run by the agent that reads it:
        // what it gives an interpreter or sources and is there is read,
        // and must be text; what is not there is an example, and stays
        // quiet. As in a script, a word only named is not followed.
        let code = At { script: true, ..at };
        for command in prose::commands(text) {
            let named = named::named(&command, &code);
            let runs = named.files.into_iter().filter(|(_, runs)| *runs);
            followed.add(runs.collect(), bases);
        }
    }
    if is_shell_script(path, text) {
        // What a script runs is read; what it runs that cannot be found is
        // its own text's to tell, which the rules read.
        let at = At { script: true, ..at };
        let named = named::named(text, &at);
        followed.add(named.files, bases);
    }
    if reads.imports {
        followed
            .leads
            .extend(imported(path, &mentions(text), bases));
    }
    followed
}

/// What `commands`, which run as those of settings do, lead to; written in
/// `text`, and run as from a file at `path`.
pub fn run(path: &Path, text: &str, commands: &[String], bases: &Bases) -> Followed {
    let mut followed = Followed::default();
    let at = At {
        bases,
        file: path,
        script: false,
        shells: Shells::here(),
    };
    for command in commands {
        followed.command(command, &at, Some(text));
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
        shells: Shells::here(),
    };
    followed.start_servers(&at, commands, None);
    followed
}

impl Followed {
    /// Adds what the same file leads to when read in another way.
    pub fn also(&mut self, other: Self) {
        self.server_scripts.extend(other.server_scripts);
        self.leads.extend(other.leads);
        self.unread.extend(other.unread);
    }

    /// What Codex's config starts, and the files it names to read as
    /// instructions.
    fn codex(&mut self, text: &str, at: &At) {
        let Some(config) = codex_config::read(text) else {
            return;
        };
        if let Some(notify) = codex_config::notify(&config) {
            self.command(&notify, at, Some(text));
        }
        let servers = codex_config::servers(&config);
        self.start_servers(at, &servers, Some(text));
        self.codex_servers = Some(servers);
        let instructions = codex_instructions(at.file, &config, at.bases);
        self.leads.extend(instructions);
    }

    fn start_servers(&mut self, at: &At, commands: &[String], text: Option<&str>) {
        let first = self.leads.len();
        for command in commands {
            self.command(command, at, text);
        }
        self.server_scripts.extend(
            self.leads[first..]
                .iter()
                .filter(|l| l.runs && l.blocked.is_none())
                .map(|l| l.path.clone()),
        );
    }

    /// The files `command` names, and what it runs that cannot be read, at
    /// its line in `text` where it is found there.
    fn command(&mut self, command: &str, at: &At, text: Option<&str>) {
        let named = named::named(command, at);
        self.add(named.files, at.bases);
        let one_line = command.split_whitespace().collect::<Vec<_>>().join(" ");
        for word in named.unread {
            let line = text.map_or(0, |text| line_of(text, &word));
            let excerpt = format!("{word} (in: {one_line})");
            self.unread.push(Hit { line, excerpt });
        }
    }

    /// What is named, each a real path; a secret is blocked: a danger,
    /// but for an `.env` of the project or the profile, a caution.
    fn add(&mut self, files: Vec<(PathBuf, bool)>, bases: &Bases) {
        let blocked = |path: &Path| match secret(path, &bases.home)? {
            Secret::Env if inside(path, bases) => Some(&SECRET_NEAR),
            _ => Some(&SECRET_FILE),
        };
        let leads = files.into_iter().map(|(path, runs)| Lead {
            blocked: blocked(&path),
            path,
            imports: false,
            runs,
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

/// Whether a page's on-load commands run: a skill's, or a command's, in a
/// folder of that name or in one `named` as holding them.
fn runs_on_load(path: &Path, named: bool) -> bool {
    let name = path.file_name().and_then(|name| name.to_str());
    let in_commands = path
        .ancestors()
        .skip(1)
        .any(|dir| dir.ends_with("commands"));
    name == Some("SKILL.md")
        || (named || in_commands) && path.extension().is_some_and(|it| it == "md")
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
fn commands(path: &Path, text: &str, reads: Reads) -> Vec<String> {
    if reads.settings || settings(path) {
        let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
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
    if runs_on_load(path, reads.on_load) {
        found.extend(checks::on_load(text).map(|command| command.as_str().to_owned()));
    }
    found
}

/// Every `command` anywhere in the settings (hooks, the status line, file
/// suggestions), and the helpers that run one.
pub fn settings_commands(value: &Value, found: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (key, value) in map {
                match value {
                    Value::String(command) if key == "command" => {
                        found.push(command.clone());
                        found.extend(with_args(command, map.get("args")));
                    }
                    Value::String(command) if HELPERS.contains(&key.as_str()) => {
                        found.push(command.clone());
                    }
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

/// The program `command` with its list of arguments, where it has one: no
/// shell reads them, so each is one word.
fn with_args(command: &str, args: Option<&Value>) -> Option<String> {
    let args = args?.as_array()?.iter().filter_map(Value::as_str);
    let words = std::iter::once(command).chain(args);
    Some(words.map(servers::quote).collect::<Vec<_>>().join(" "))
}

static IMPORT: OnceLock<Regex> = OnceLock::new();

/// What `text` imports, each once as it is named: `@path` at the start of
/// a line or after a space, outside code.
pub fn mentions(text: &str) -> Vec<String> {
    if !may_mention(text) {
        return Vec::new();
    }
    let import = IMPORT.get_or_init(|| Regex::new(r"(?:^|\s)@((?:[^\s\\]|\\ )+)").unwrap());
    let prose = outside_code(text);
    let mut met = HashSet::new();
    let named = import.captures_iter(&prose).map(|each| {
        let named = each[1].replace("\\ ", " ");
        named.trim_end_matches(['.', ',', ';', ':', ')']).to_owned()
    });
    named.filter(|named| met.insert(named.clone())).collect()
}

/// Whether an `@` stands where an import may start; a code span before it
/// is read as a space. Most files have none, and are looked at no further.
fn may_mention(text: &str) -> bool {
    text.match_indices('@').any(|(at, _)| {
        let before = text[..at].chars().next_back();
        before.is_none_or(|c| c.is_whitespace() || c == '`')
    })
}

/// The files `path` imports by these names that are there, as real paths:
/// relative to it, or to the home folder from `~/`.
pub fn imported(path: &Path, names: &[String], bases: &Bases) -> Vec<Lead> {
    let dir = path.parent().unwrap_or(Path::new("/"));
    let mut found: Vec<Lead> = Vec::new();
    for named in names {
        let target = resolved(named, dir, bases);
        let Some(lead) = instruction(&target, true, bases) else {
            continue;
        };
        if !found.contains(&lead) {
            found.push(lead);
        }
    }
    found
}

/// The files Codex's config names to read as its instructions: from its
/// own folder, or the home folder from `~/`.
fn codex_instructions(path: &Path, config: &toml::Table, bases: &Bases) -> Vec<Lead> {
    let dir = path.parent().unwrap_or(Path::new("/"));
    let named = codex_config::instruction_files(config).into_iter();
    let targets = named.map(|named| resolved(named, dir, bases));
    let leads = targets.filter_map(|target| instruction(&target, false, bases));
    leads.collect()
}

/// A path as written beside a file in `dir`: from there, or from the home
/// folder with `~/`.
fn resolved(named: &str, dir: &Path, bases: &Bases) -> PathBuf {
    match named.strip_prefix("~/") {
        Some(rest) => bases.home.join(rest),
        None => dir.join(named),
    }
}

/// A file read as instructions, where it is there: blocked when it is a
/// secret or outside the project and the profile, never read then.
fn instruction(target: &Path, imports: bool, bases: &Bases) -> Option<Lead> {
    let real = target.canonicalize().ok().filter(|real| real.is_file())?;
    let secret = sensitive(target, &bases.home) || sensitive(&real, &bases.home);
    let blocked = (!inside(&real, bases) || secret).then_some(&SECRET_IMPORT);
    Some(Lead {
        path: real,
        imports,
        runs: false,
        blocked,
    })
}

/// Whether the real path `path` is in the project or the profile.
fn inside(path: &Path, bases: &Bases) -> bool {
    let roots = bases.project.iter().chain(&bases.dirs);
    roots
        .into_iter()
        .any(|root| root.canonicalize().is_ok_and(|base| path.starts_with(base)))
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
