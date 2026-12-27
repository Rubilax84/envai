//! What a plugin's manifest says of its parts, where they do not lie under
//! their usual names: a folder of commands, a file of hooks or of servers
//! called anything, or what the manifest holds itself. Each is read as what
//! it is named to be. A path is taken only as the agent takes it, from the
//! plugin's own folder: an absolute one, or one that leads out of the
//! plugin, by `..` or through a link, is not followed.

mod inline;
mod known;

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use super::servers;
use super::walk::{self, Together};
pub use inline::Inline;
use known::Sort;
pub use known::{Manifests, Plugin, above, holds};

/// The keys Claude reads the parts of a plugin from, and what it does with
/// what is there.
const CLAUDE: [(&str, Part); 10] = [
    ("/commands", Part::Commands),
    ("/hooks", Part::Runs),
    ("/monitors", Part::Runs),
    ("/experimental/monitors", Part::Runs),
    ("/mcpServers", Part::Servers),
    ("/lspServers", Part::Languages),
    ("/skills", Part::Pages),
    ("/agents", Part::Pages),
    ("/outputStyles", Part::Pages),
    ("/workflows", Part::Pages),
];
/// Those of them Codex reads from its own manifest.
const CODEX: [(&str, Part); 2] = [("/hooks", Part::Runs), ("/skills", Part::Pages)];
/// Where Claude looks for a part no manifest needs to name.
const LANGUAGES: &str = ".lsp.json";
const MONITORS: &str = "monitors/monitors.json";
/// The parts under their usual names, any of which may be a link.
const USUAL: [(&str, Part); 5] = [
    ("commands", Part::Commands),
    ("hooks/hooks.json", Part::Runs),
    (MONITORS, Part::Runs),
    (".mcp.json", Part::Servers),
    (LANGUAGES, Part::Languages),
];
/// The most paths taken from one manifest: far more than a plugin names.
pub const MOST: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Part {
    /// Pages whose on-load commands run, one or a folder of them.
    Commands,
    /// Hooks or monitors, whose commands run.
    Runs,
    /// MCP servers, which are started.
    Servers,
    /// The servers of languages, which are started.
    Languages,
    /// What is read by its own name and kind wherever it lies.
    Pages,
}

/// How a file is read because a manifest names it, whatever its own name.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Named {
    pub commands: bool,
    pub runs: bool,
    pub servers: bool,
    pub languages: bool,
}

/// What manifests name: real paths, each in its plugin.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Parts {
    named: HashSet<(Part, PathBuf)>,
    /// Those of them in a folder a walk does not go into, not read yet.
    pub unwalked: Together,
    /// A manifest names more than is taken from one.
    pub too_many: bool,
}

/// What one manifest says of the plugins it is read for.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Manifest {
    pub parts: Parts,
    /// What it holds itself, by the folder of the plugin.
    pub inline: Vec<(PathBuf, Inline)>,
    /// It holds servers, and a key twice: which one counts, and which key.
    pub twice: Option<String>,
}

/// What the manifest of `plugins` says; nothing where it is not JSON, as no
/// agent loads such a plugin.
pub fn read(plugins: &[Plugin], text: &str) -> Manifest {
    let mut read = Manifest::default();
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let Ok(manifest) = serde_json::from_str::<Value>(text) else {
        return read;
    };
    let most = plugins.first().map_or(0, |plugin| plugin.sort.most());
    read.parts.too_many = plugins.len() > most;
    for plugin in plugins.iter().take(most) {
        let mut inline = Inline::default();
        read.parts.usual(plugin);
        read.parts.named_in(plugin, &manifest, &mut inline);
        if !inline.is_empty() {
            read.inline.push((plugin.root.clone(), inline));
        }
    }
    let starts = |(_, inline): &(PathBuf, Inline)| !inline.servers.shown.is_empty();
    if read.inline.iter().any(starts) {
        read.twice = servers::twice(text);
    }
    read
}

/// The real paths of the parts `entry` names for the plugin in `root`.
pub fn named(root: &Path, entry: &Value) -> impl Iterator<Item = PathBuf> {
    let keys = CLAUDE.iter();
    let named = keys.filter_map(|(key, part)| Some(paths(*part, entry.pointer(key)?)));
    named.flatten().filter_map(|named| within(root, named))
}

/// The MCP servers `manifest` gives of the plugin in `root`: those it holds
/// itself, and the files it names for more.
pub fn servers_of<'a>(
    root: &Path,
    manifest: &'a Value,
) -> (Vec<&'a Map<String, Value>>, Vec<PathBuf>) {
    let keys = CLAUDE.iter().filter(|(_, part)| *part == Part::Servers);
    let given: Vec<&Value> = keys.filter_map(|(key, _)| manifest.pointer(key)).collect();
    let each = given.iter().flat_map(|given| match given {
        Value::Array(all) => all.iter().collect(),
        one => vec![*one],
    });
    let held = each.filter_map(Value::as_object).collect();
    let named = given.iter().flat_map(|given| paths(Part::Servers, given));
    (
        held,
        named.filter_map(|named| within(root, named)).collect(),
    )
}

/// The paths a key names: one, each of a list, or the `source` of each
/// command listed by its name.
fn paths(part: Part, value: &Value) -> Vec<&str> {
    match value {
        Value::String(path) => vec![path],
        Value::Array(all) => all.iter().filter_map(Value::as_str).collect(),
        Value::Object(all) if part == Part::Commands => {
            let sources = all.values().filter_map(|command| command.get("source"));
            sources.filter_map(Value::as_str).collect()
        }
        _ => Vec::new(),
    }
}

/// The real path of what a manifest names, where it is there and in the
/// plugin at the real path `root`.
fn within(root: &Path, named: &str) -> Option<PathBuf> {
    if Path::new(named).is_absolute() {
        return None;
    }
    let real = root.join(named).canonicalize().ok()?;
    real.starts_with(root).then_some(real)
}

impl Parts {
    /// The parts of `plugin` under their usual names.
    fn usual(&mut self, plugin: &Plugin) {
        if plugin.sort == Sort::Codex {
            return;
        }
        for (name, part) in USUAL {
            if let Some(real) = within(&plugin.root, name) {
                self.take(part, real, &plugin.root);
            }
        }
    }

    /// The parts `manifest` names for `plugin`, up to `MOST`; what it holds
    /// itself goes to `inline`.
    fn named_in(&mut self, plugin: &Plugin, manifest: &Value, inline: &mut Inline) {
        let keys: &[(&str, Part)] = match plugin.sort {
            Sort::Codex => &CODEX,
            Sort::Claude | Sort::Marketplace | Sort::Entry => &CLAUDE,
        };
        let mut left = MOST;
        for entry in plugin.sort.entries(manifest) {
            for (key, part) in keys {
                let Some(value) = entry.pointer(key) else {
                    continue;
                };
                inline.add(*part, value);
                for named in paths(*part, value) {
                    if left == 0 {
                        self.too_many = true;
                        return;
                    }
                    left -= 1;
                    if let Some(real) = within(&plugin.root, named) {
                        self.take(*part, real, &plugin.root);
                    }
                }
            }
        }
    }

    fn take(&mut self, part: Part, real: PathBuf, root: &Path) {
        let below = real.strip_prefix(root).unwrap_or(&real);
        if below.iter().any(walk::skips) {
            self.unwalked.add(root, &real);
        }
        if part != Part::Pages {
            self.named.insert((part, real));
        }
    }

    /// Adds what another manifest names.
    pub fn add(&mut self, other: Self) {
        self.named.extend(other.named);
        self.unwalked.append(other.unwalked);
    }

    /// How the file of these `names`, its real path first, is read because
    /// it is named, is a page in a folder of commands that is, or has the
    /// usual name of a part.
    pub fn of<'a>(&self, names: impl Iterator<Item = &'a Path>) -> Named {
        let is = |part, path: &Path| self.named.contains(&(part, path.to_path_buf()));
        let any = !self.named.is_empty();
        let mut found = Named::default();
        for path in names {
            found.commands |= any && path.ancestors().any(|at| is(Part::Commands, at));
            found.runs |= path.ends_with(MONITORS) || any && is(Part::Runs, path);
            found.servers |= any && is(Part::Servers, path);
            found.languages |= path.ends_with(LANGUAGES) || any && is(Part::Languages, path);
        }
        found
    }

    /// How many parts are named: more, once another manifest names more.
    pub fn count(&self) -> usize {
        self.named.len()
    }
}

#[cfg(test)]
mod tests;
