//! What an agent is given besides its own tools: the MCP servers it starts
//! with, told by what they could do with a text that turns the agent: drive
//! a browser, act in an issue tracker, run commands. Told by the names the
//! servers and their programs go by, so most cannot be told, and that is
//! said: none is called safe. Servers the agent learns of elsewhere (its
//! account's connectors) are not in any file, and that is said too.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::Result;
use serde_json::Value;

use super::marketplace::Lists;
use super::{Place, codex_config, manifest, plugin_of, read, servers, sha256, store};
use crate::core::plain_file;

/// What a server lets a turned agent do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Browser,
    Tracker,
    Commands,
}

/// Words servers and their programs go by. The first kind with one of its
/// words in the name is the one told.
const WORDS: [(Kind, &[&str]); 3] = [
    (
        Kind::Browser,
        &[
            "playwright",
            "puppeteer",
            "chrome",
            "chromium",
            "browser",
            "browserbase",
            "browserless",
            "firefox",
            "selenium",
            "stagehand",
            "webdriver",
        ],
    ),
    (
        Kind::Tracker,
        &[
            "github",
            "gitlab",
            "bitbucket",
            "gitea",
            "jira",
            "atlassian",
            "linear",
            "asana",
            "trello",
            "youtrack",
            "redmine",
            "sentry",
        ],
    ),
    (
        Kind::Commands,
        &[
            "shell",
            "terminal",
            "iterm",
            "bash",
            "ssh",
            "exec",
            "command",
            "commander",
            "docker",
            "kubernetes",
            "kubectl",
        ],
    ),
];

/// The servers found, each under what it could do; those that cannot be
/// told under none. Names as the files write them: not safe to print.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Exposed {
    pub by_kind: BTreeMap<Kind, BTreeSet<String>>,
    pub unknown: BTreeSet<String>,
    /// Files of servers that could not be read.
    pub unread: BTreeSet<PathBuf>,
}

impl Exposed {
    pub fn is_empty(&self) -> bool {
        self.by_kind.is_empty() && self.unknown.is_empty() && self.unread.is_empty()
    }

    fn add(&mut self, name: String, server: &Value) {
        match kind(&name, server) {
            Some(kind) => self.by_kind.entry(kind).or_default().insert(name),
            None => self.unknown.insert(name),
        };
    }
}

/// Of `places`, the files that name MCP servers.
pub fn among(places: Vec<Place>) -> Vec<PathBuf> {
    let files = places.into_iter().filter_map(|place| match place {
        Place::File(file) => Some(file),
        Place::Tree(_) => None,
    });
    files
        .filter(|file| servers::is_config(file) || codex_config::is_config(file))
        .collect()
}

/// The servers the files of `files` give an agent started in `cwd`; of
/// them only those `only` names, where the agent is given no others.
pub fn exposed(files: &[PathBuf], cwd: &Path, only: Option<&[String]>) -> Exposed {
    let mut exposed = Exposed::default();
    for file in files {
        match listed(file, cwd) {
            Ok(listed) => {
                let taken = |name: &String| only.is_none_or(|only| only.contains(name));
                let listed = listed.into_iter().filter(|(name, _)| taken(name));
                listed.for_each(|(name, server)| exposed.add(name, &server));
            }
            Err(()) => {
                exposed.unread.insert(file.clone());
            }
        }
    }
    // An agent given only those named takes none of a plugin.
    if only.is_none() {
        of_entries(files, &mut exposed);
    }
    exposed
}

/// The MCP servers marketplaces give of the plugins `files` are of, beside
/// what is in those.
fn of_entries(files: &[PathBuf], exposed: &mut Exposed) {
    let plugins: BTreeSet<PathBuf> = files.iter().filter_map(|file| plugin_of(file)).collect();
    let mut lists = Lists::default();
    for root in &plugins {
        // <profile>/plugins/cache/<marketplace>/<plugin>/<version>
        let Some(profile) = root.ancestors().nth(4) else {
            continue;
        };
        for entry in lists.entries_of(profile, root) {
            match entry {
                Ok(entry) => given(root, &entry.value, exposed),
                Err(untold) => drop(exposed.unread.insert(untold.file)),
            }
        }
    }
}

/// The servers `entry` gives of the plugin in `root`, by itself and in the
/// files it names.
fn given(root: &Path, entry: &Value, exposed: &mut Exposed) {
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let (held, named) = manifest::servers_of(&root, entry);
    for (name, server) in held.into_iter().flatten() {
        exposed.add(name.clone(), server);
    }
    for file in named {
        let bytes = plain_file::bytes_up_to(&file, servers::LARGEST).ok();
        match bytes.and_then(|bytes| servers::listed_in_plugin(&bytes).ok()) {
            Some(listed) => listed
                .iter()
                .for_each(|(name, it)| exposed.add(name.clone(), it)),
            None => drop(exposed.unread.insert(file)),
        }
    }
}

/// The servers of one file; none where it is not there.
fn listed(path: &Path, cwd: &Path) -> Result<Vec<(String, Value)>, ()> {
    let bytes = match plain_file::bytes_up_to(path, servers::LARGEST) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        read => read.map_err(drop)?,
    };
    if codex_config::is_config(path) {
        let config = codex_config::read(&read::decoded(&bytes)).ok_or(())?;
        return Ok(codex_config::listed(&config));
    }
    servers::listed(path, &bytes, cwd).map_err(drop)
}

/// What `server`, called `name`, could do: told by its name, then by the
/// program it starts or the site it connects to.
fn kind(name: &str, server: &Value) -> Option<Kind> {
    let text = |key: &str| server.get(key).and_then(Value::as_str);
    let args = server.get("args").and_then(Value::as_array);
    let args = args.into_iter().flatten().filter_map(Value::as_str);
    let program: Vec<&str> = text("command").into_iter().chain(args).collect();
    let host = servers::URLS.iter().find_map(|key| text(key)).map(host);
    of_text(name)
        .or_else(|| kind_of_words(&program))
        .or_else(|| of_text(host?))
}

/// What the program a command line starts could do: told by its words that
/// are no flags, of a path only its last part.
pub(super) fn kind_of_words(words: &[&str]) -> Option<Kind> {
    let mut named = words.iter().filter(|word| !word.starts_with('-'));
    named.find_map(|word| of_text(word.rsplit('/').next().unwrap_or(word)).or_else(|| scoped(word)))
}

/// Of a package `@scope/name`, what its scope says: `@playwright/mcp`.
fn scoped(word: &str) -> Option<Kind> {
    of_text(word.strip_prefix('@')?.split('/').next()?)
}

fn of_text(text: &str) -> Option<Kind> {
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric()).collect();
    let has = |known: &[&str]| words.iter().any(|word| known.contains(word));
    let found = WORDS.iter().find(|(_, known)| has(known));
    found.map(|(kind, _)| *kind)
}

/// Where a URL leads, without who signs in, its path and its query.
fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    authority.rsplit('@').next().unwrap_or(authority)
}

/// What was last told of each start, so that only a change is told again.
const TOLD: &str = "servers-told.json";

/// Whether `said` was told last time of the agent `agent` with `profile`
/// in `cwd`; it is kept as told now. Folders that are gone are forgotten.
pub fn already_told(
    config_dir: &Path,
    agent: &str,
    profile: &Path,
    cwd: &Path,
    said: &str,
) -> bool {
    let key = format!("{agent}\n{}\n{}", profile.display(), cwd.display());
    let sha256 = sha256(said.as_bytes());
    let mut told: BTreeMap<String, String> = store::load(config_dir, TOLD);
    if told.get(&key) == Some(&sha256) {
        return true;
    }
    told.retain(|key, _| {
        key.rsplit('\n')
            .next()
            .is_some_and(|dir| Path::new(dir).is_dir())
    });
    told.insert(key, sha256);
    // Where it cannot be kept it is told again: no harm.
    let _ = store::save(config_dir, TOLD, &told);
    false
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn of(name: &str, server: Value) -> Option<Kind> {
        kind(name, &server)
    }

    #[test]
    fn a_server_is_told_by_its_name_its_program_or_its_site() {
        let npx = |package: &str| json!({"command": "npx", "args": ["-y", package]});
        for (name, server, told) in [
            ("playwright", json!({}), Some(Kind::Browser)),
            ("web", npx("@playwright/mcp@latest"), Some(Kind::Browser)),
            ("web", npx("chrome-devtools-mcp"), Some(Kind::Browser)),
            (
                "tasks",
                npx("@modelcontextprotocol/server-github"),
                Some(Kind::Tracker),
            ),
            (
                "tasks",
                json!({"url": "https://u:p@mcp.linear.app/sse?x=shell"}),
                Some(Kind::Tracker),
            ),
            (
                "tasks",
                json!({"serverUrl": "https://mcp.atlassian.com"}),
                Some(Kind::Tracker),
            ),
            (
                "local",
                json!({"command": "/opt/ssh/bin/ssh-mcp"}),
                Some(Kind::Commands),
            ),
            // Neither a folder on the way nor a flag tells what it does.
            ("notes", json!({"command": "/home/me/github/notes"}), None),
            (
                "notes",
                json!({"command": "notes", "args": ["--browser"]}),
                None,
            ),
            ("docs", json!({"url": "https://example.com/github"}), None),
            ("docs", json!("not a server"), None),
        ] {
            assert_eq!(of(name, server.clone()), told, "{name} {server}");
        }
    }

    #[test]
    fn only_the_servers_of_this_folder_and_only_those_named_are_told() {
        let dir = tempfile::tempdir().unwrap();
        let account = dir.path().join(".claude.json");
        let all = json!({
            "mcpServers": {"playwright": {"command": "x"}, "docs": {"command": "y"}},
            "projects": {
                "/w/app": {"mcpServers": {"jira": {"command": "z"}}},
                "/w/other": {"mcpServers": {"ssh": {"command": "z"}}},
            },
        });
        std::fs::write(&account, all.to_string()).unwrap();
        let broken = dir.path().join(".mcp.json");
        std::fs::write(&broken, "{").unwrap();
        let files = [account, broken.clone(), dir.path().join("gone/.mcp.json")];
        let found = exposed(&files, Path::new("/w/app/in"), None);
        let names = |kind| {
            found
                .by_kind
                .get(&kind)
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
        };
        assert_eq!(names(Kind::Browser), ["playwright"]);
        assert_eq!(names(Kind::Tracker), ["jira"]);
        assert_eq!(names(Kind::Commands), [""; 0], "of another folder");
        assert_eq!(found.unknown, ["docs".to_owned()].into());
        assert_eq!(found.unread, [broken].into());

        let only = ["docs".to_owned()];
        let found = exposed(&files[..1], Path::new("/w/app"), Some(&only));
        assert!(found.by_kind.is_empty());
        assert_eq!(found.unknown, ["docs".to_owned()].into());
        assert!(exposed(&files[..1], Path::new("/w"), Some(&[])).is_empty());
    }

    #[test]
    fn a_plugins_bare_list_is_read_and_what_is_no_plain_file_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(".mcp.json");
        let of = || exposed(std::slice::from_ref(&file), Path::new("/w"), None);
        let bare = r#"{"web": {"command": "npx", "args": ["@playwright/mcp"]}, "note": "x"}"#;
        std::fs::write(&file, bare).unwrap();
        assert_eq!(of().by_kind[&Kind::Browser], ["web".to_owned()].into());
        assert!(of().unknown.is_empty(), "a note is no server");
        let large = format!("{bare}{}", " ".repeat(servers::LARGEST as usize));
        std::fs::write(&file, large).unwrap();
        assert_eq!(of().unread, [file.clone()].into());
        std::fs::remove_file(&file).unwrap();
        let made = std::process::Command::new("mkfifo").arg(&file).status();
        assert!(made.unwrap().success());
        assert_eq!(of().unread, [file.clone()].into(), "and nothing waits");
    }

    #[test]
    fn the_servers_a_marketplace_gives_of_a_plugin_are_told_with_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().canonicalize().unwrap();
        let plugins = home.join("plugins");
        let root = plugins.join("cache/m/p/1");
        std::fs::create_dir_all(&root).unwrap();
        let write = |path: &Path, value: Value| std::fs::write(path, value.to_string()).unwrap();
        let list = home.join("m.json");
        write(
            &plugins.join("known_marketplaces.json"),
            json!({"m": {"installLocation": list}}),
        );
        let gives = |servers: Value| {
            let entry = json!({"name": "p", "mcpServers": servers});
            write(&list, json!({"plugins": [entry]}));
        };
        let files = [root.join(".mcp.json"), root.join("plugin.json")];
        let of = |only: Option<&[String]>| exposed(&files, Path::new("/w"), only);
        write(&files[0], json!({"own": {"command": "x"}}));
        write(&root.join("more.json"), json!({"named": {"command": "x"}}));
        let names = |names: &[&str]| names.iter().map(|it| (*it).to_owned()).collect();
        gives(json!({"held": {"command": "x"}, "web": {"command": "playwright"}}));
        assert_eq!(of(None).unknown, names(&["held", "own"]));
        assert_eq!(of(None).by_kind[&Kind::Browser], names(&["web"]));
        gives(json!("./more.json"));
        assert_eq!(of(None).unknown, names(&["named", "own"]));
        gives(json!(["./more.json", "../../m.json", {"held": {"command": "x"}}]));
        assert_eq!(of(None).unknown, names(&["held", "named", "own"]));
        assert!(of(Some(&[])).is_empty(), "it is given none of a plugin");
        std::fs::write(root.join("more.json"), "{").unwrap();
        assert_eq!(of(None).unread, [root.join("more.json")].into());
        std::fs::write(&list, "{").unwrap();
        let found = of(None);
        assert_eq!(found.unknown, names(&["own"]));
        assert_eq!(found.unread, [list.clone()].into());
    }

    #[test]
    fn codex_servers_that_are_on_are_told() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join(".codex/config.toml");
        std::fs::create_dir_all(config.parent().unwrap()).unwrap();
        let text = "[mcp_servers.web]\ncommand='npx'\nargs=['@playwright/mcp']\n\
                    [mcp_servers.gitlab]\ncommand='x'\nenabled=false\n";
        std::fs::write(&config, text).unwrap();
        let found = exposed(std::slice::from_ref(&config), Path::new("/w"), None);
        assert_eq!(found.by_kind.len(), 1);
        assert!(found.by_kind[&Kind::Browser].contains("web"));
        std::fs::write(&config, "= not toml").unwrap();
        assert_eq!(
            exposed(std::slice::from_ref(&config), Path::new("/w"), None).unread,
            [config].into()
        );
    }

    #[test]
    fn the_same_is_told_once_for_each_start_until_it_changes() {
        let dir = tempfile::tempdir().unwrap();
        let (config, cwd) = (dir.path().join("config"), dir.path().join("work"));
        std::fs::create_dir(&cwd).unwrap();
        let told =
            |cwd: &Path, said: &str| already_told(&config, "Claude", Path::new("/p"), cwd, said);
        assert!(!told(&cwd, "a"));
        assert!(told(&cwd, "a"));
        assert!(!told(dir.path(), "a"), "another folder");
        assert!(told(&cwd, "a"), "still kept");
        assert!(!told(&cwd, "b"));
        assert!(!told(&cwd, "a"), "changed back is a change");
        std::fs::remove_dir(&cwd).unwrap();
        told(dir.path(), "c");
        let kept: BTreeMap<String, String> = store::load(&config, TOLD);
        assert_eq!(kept.len(), 1, "a folder that is gone is forgotten");
    }
}
