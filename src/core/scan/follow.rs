//! What a file read leads to, which the agent then loads or runs as well:
//! the scripts its settings' hooks and status line run, those of a skill's
//! own hooks and of the commands a skill or a command runs as it loads,
//! those its MCP servers start, what a script runs or sources, the files a
//! page's code runs where they are there, and the files a CLAUDE.md or
//! GEMINI.md imports with `@path`. What a hook, a server or an on-load
//! command runs and cannot be read is told of; a secret any of them leads
//! to is told of and never read.

mod gathered;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;
use serde_json::Value;

use super::checks::{self, Hit};
use super::codex_config;
use super::disk::Disk;
use super::frontmatter::{self, HookCommands};
use super::named::{self, At, Bases};
use super::names::{Folders, Link};
use super::prose;
use super::rules::Rule;
use super::script::Script;
use super::servers;
use super::walk::Taken;
use gathered::Gathered;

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
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Lead {
    pub path: PathBuf,
    pub imports: bool,
    pub runs: bool,
    /// A shell runs its lines so, whatever its name.
    pub script: Option<Script>,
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
    /// The links it leads to them by.
    pub links: Vec<Link>,
    /// The first of them, as many as are told of.
    pub unread: Vec<Hit>,
    /// It may lead to more files than were looked for.
    pub more: bool,
}

/// How the agent reads a file: by any of its names, or because of what led
/// to it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Reads {
    /// Its `@path` lines are read in.
    pub imports: bool,
    /// Its commands run, as those of settings do.
    pub settings: bool,
    /// The commands of a page run as it loads.
    pub on_load: bool,
    /// A shell runs its lines so.
    pub script: Option<Script>,
}

impl Reads {
    /// These, and what each of `names` says.
    pub fn by<'a>(mut self, names: impl Iterator<Item = &'a Path>) -> Self {
        let named = std::mem::take(&mut self.on_load);
        for name in names {
            self.imports |= imports(name);
            self.settings |= settings(name);
            self.on_load |= runs_on_load(name, named);
        }
        self
    }
}

/// Whether the agent reads `@path` lines of the file in, by its name.
fn imports(path: &Path) -> bool {
    let name = path.file_name().and_then(|name| name.to_str());
    name.is_some_and(|name| IMPORTING.contains(&name))
}

/// What the text of a file, read as `reads` say, leads to from each of the
/// `folders` its paths start from.
pub fn leads(
    taken: &Taken,
    text: &str,
    reads: Reads,
    folders: &Folders,
    bases: &Bases,
) -> Followed {
    let written = Written::of(taken, text, reads);
    let disk = Disk::default();
    let gathered = from_each(folders, bases, &disk, |at, gathered| {
        written.gather(at, gathered);
    });
    let followed = gathered.told(Some(text), &disk);
    Followed {
        codex_servers: written.codex.map(|codex| codex.servers),
        ..followed
    }
}

/// What is gathered from each of the `folders`, put together.
fn from_each<'t>(
    folders: &Folders,
    bases: &Bases,
    disk: &Disk,
    gather: impl Fn(&At, &mut Gathered<'t>),
) -> Gathered<'t> {
    let mut all: Option<Gathered> = None;
    for from in folders.iter() {
        let mut each = Gathered::default();
        gather(&At::written(from.name, from.plugin, bases, disk), &mut each);
        match &mut all {
            None => all = Some(each),
            Some(all) => all.or(each),
        }
    }
    all.unwrap_or_default()
}

/// What a text says to follow, whatever folder its paths start from.
struct Written<'a> {
    text: &'a str,
    codex: Option<Codex>,
    /// What runs because the agent loads the file.
    commands: Vec<String>,
    /// The commands of its header's hooks, which run too.
    hooks: HookCommands,
    /// The code a page shows, which the agent that reads it may run.
    shown: Vec<String>,
    /// All of it is a shell's script, given to it so.
    script: Option<Script>,
    mentions: Vec<String>,
}

/// What Codex's config starts, and the files it names to read as
/// instructions.
struct Codex {
    notify: Option<String>,
    servers: Vec<String>,
    instructions: Vec<String>,
}

impl Codex {
    fn of(text: &str) -> Option<Self> {
        let config = codex_config::read(text)?;
        let instructions = codex_config::instruction_files(&config).into_iter();
        Some(Self {
            notify: codex_config::notify(&config),
            servers: codex_config::servers(&config),
            instructions: instructions.map(str::to_owned).collect(),
        })
    }
}

impl<'a> Written<'a> {
    fn of(taken: &Taken, text: &'a str, reads: Reads) -> Self {
        let any = |is: &dyn Fn(&Path) -> bool| taken.names().any(is);
        Self {
            text,
            codex: any(&codex_config::is_config)
                .then(|| Codex::of(text))
                .flatten(),
            commands: commands(text, reads),
            hooks: header_hooks(text),
            shown: match any(&is_page) {
                true => prose::commands(text),
                false => Vec::new(),
            },
            script: reads
                .script
                .or_else(|| any(&|name| is_shell_script(name, text)).then_some(Script::Shell)),
            mentions: match reads.imports {
                true => mentions(text),
                false => Vec::new(),
            },
        }
    }

    fn gather<'t>(&'t self, at: &At, gathered: &mut Gathered<'t>) {
        if let Some(codex) = &self.codex {
            if let Some(notify) = &codex.notify {
                gathered.command(notify, at);
            }
            gathered.servers(&codex.servers, at);
            gathered.instructions(&codex.instructions, false, at);
        }
        for command in self.commands.iter().chain(&self.hooks.commands) {
            gathered.command(command, at);
        }
        if self.hooks.cut {
            gathered.cut();
        }
        let of = |lines| At { lines, ..*at };
        let shown = of(named::Lines::Shown);
        for command in &self.shown {
            // What it gives an interpreter or sources and is there is read,
            // and must be text; what is not there is an example, and stays
            // quiet. As in a script, a word only named is not followed.
            let mut named = named::named(command, &shown);
            named.files.retain(|(_, runs)| *runs);
            gathered.add(named, at);
        }
        if let Some(script) = self.script {
            // What a script runs is read; what it runs that cannot be found
            // is its own text's to tell, which the rules read.
            let lines = script.lines(self.text);
            gathered.add(named::named(&lines, &of(named::Lines::Script)), at);
        }
        gathered.instructions(&self.mentions, true, at);
    }
}

/// What `commands`, which run as those of settings do, lead to; written in
/// `text`, and run as from a file at `path`.
pub fn run(path: &Path, text: &str, commands: &[String], bases: &Bases) -> Followed {
    let disk = Disk::default();
    let gathered = from_each(&Folders::alone(path), bases, &disk, |at, gathered| {
        for command in commands {
            gathered.command(command, at);
        }
    });
    gathered.told(Some(text), &disk)
}

/// What the commands of a file of MCP servers lead to, from each of its
/// `folders`.
pub fn servers(folders: &Folders, commands: &[String], bases: &Bases) -> Followed {
    let disk = Disk::default();
    let gathered = from_each(folders, bases, &disk, |at, gathered| {
        gathered.servers(commands, at);
    });
    gathered.told(None, &disk)
}

/// What a file imports from each of its `folders` by these `names`.
pub fn imported(folders: &Folders, names: &[String], bases: &Bases) -> Followed {
    let disk = Disk::default();
    let gathered = from_each(folders, bases, &disk, |at, gathered| {
        gathered.instructions(names, true, at);
    });
    gathered.told(None, &disk)
}

impl Followed {
    /// Adds what the same file leads to when read in another way.
    pub fn also(&mut self, other: Self) {
        self.server_scripts.extend(other.server_scripts);
        self.leads.extend(other.leads);
        self.links.extend(other.links);
        self.unread.extend(other.unread);
        self.more |= other.more;
    }
}

/// A page of instructions, by its ending.
fn is_page(path: &Path) -> bool {
    let ending = path.extension().and_then(|it| it.to_str()).unwrap_or("");
    PAGES.contains(&ending.to_lowercase().as_str())
}

/// A script a shell runs, by its ending.
pub fn is_named_script(path: &Path) -> bool {
    let ending = path.extension().and_then(|it| it.to_str()).unwrap_or("");
    SHELLS.contains(&ending)
}

/// A script a shell runs: by its ending, or the shell its first line names.
fn is_shell_script(path: &Path, text: &str) -> bool {
    if is_named_script(path) {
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

/// The commands the hooks of a page's header run.
fn header_hooks(text: &str) -> HookCommands {
    let header = frontmatter::of(text).map(|(header, _)| header);
    header.map(frontmatter::hook_commands).unwrap_or_default()
}

/// The commands a settings file, or a skill or a command as it loads, runs.
fn commands(text: &str, reads: Reads) -> Vec<String> {
    let mut found = Vec::new();
    if reads.settings {
        let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
        if let Ok(settings) = serde_json::from_str::<Value>(text) {
            settings_commands(&settings, &mut found);
        }
    }
    if reads.on_load {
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
