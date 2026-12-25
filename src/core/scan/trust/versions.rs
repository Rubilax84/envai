//! A file of a plugin, whichever version of the plugin it is in. Agents keep
//! each version in a folder of its own, `plugins/cache/<marketplace>/<plugin>/
//! <version>`, so an update moves every file, the unchanged ones too.

use std::ffi::{OsStr, OsString};
use std::path::{Component, Path, PathBuf};

const CACHE: [&str; 2] = ["plugins", "cache"];

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct InPlugin {
    /// The plugin's folder, which holds its versions.
    plugin: PathBuf,
    /// Its path in a version.
    file: PathBuf,
}

impl InPlugin {
    /// None for a file that is in no version of a plugin, or whose path is
    /// not plain.
    pub fn of(file: &Path) -> Option<Self> {
        let parts: Option<Vec<OsString>> = file
            .strip_prefix("/")
            .ok()?
            .components()
            .map(|part| match part {
                Component::Normal(name) => Some(name.to_owned()),
                _ => None,
            })
            .collect();
        let parts = parts?;
        let cache = (1..parts.len()).find(|at| {
            let is_cache = parts[*at..].iter().take(2).eq(CACHE.iter());
            is_cache && (is_profile(&parts[at - 1]) || keeps_plugins(&parts[..=*at]))
        })?;
        // The marketplace and the plugin; then the version, which is left out.
        let version = cache + CACHE.len() + 2;
        let file: PathBuf = parts.get(version + 1..)?.iter().collect();
        let plugin = Path::new("/").join(parts[..version].iter().collect::<PathBuf>());
        (file != Path::new("")).then_some(Self { plugin, file })
    }
}

/// Whether a folder of this name is one an agent keeps its things in: its
/// usual one, one beside that (`.claude-work`), or one envai made. A project
/// may have a `plugins/cache` of its own.
fn is_profile(name: &OsStr) -> bool {
    let is_agents = |name: &str| {
        let beside = [".claude", ".codex"].map(|agent| name.strip_prefix(agent));
        let mut beside = beside.into_iter().flatten();
        beside.any(|rest| rest.is_empty() || rest.starts_with('-'))
    };
    name.to_str()
        .is_some_and(|name| name == "home" || is_agents(name))
}

/// Whether the `plugins` folder at these `parts` is an agent's by what it
/// holds: a profile may have any name, or be a link to a folder with one.
fn keeps_plugins(parts: &[OsString]) -> bool {
    let plugins = Path::new("/").join(parts.iter().collect::<PathBuf>());
    let lists = ["installed_plugins.json", "known_marketplaces.json"];
    lists.iter().any(|list| plugins.join(list).is_file())
}

#[cfg(test)]
mod tests {
    use super::super::Trusted;
    use super::*;

    const HOME: &str = "/h/.claude/plugins/cache";

    fn same(one: &str, other: &str) -> bool {
        let of = |path: &str| InPlugin::of(&Path::new(HOME).join(path));
        of(one).is_some() && of(one) == of(other)
    }

    #[test]
    fn only_the_version_may_differ() {
        assert!(same("m/p/1.0/a/b.sh", "m/p/2.0/a/b.sh"));
        for other in [
            "m/p/2.0/a/c.sh",
            "m/p/2.0/b.sh",
            "m/q/2.0/a/b.sh",
            "n/p/2.0/a/b.sh",
            "m/p/2.0/x/../a/b.sh",
            "/h/.claude-work/plugins/cache/m/p/2.0/a/b.sh",
        ] {
            assert!(!same("m/p/1.0/a/b.sh", other), "{other}");
        }
        for none in [
            "m/p/1.0",
            "m/p",
            "/h/.claude/skills/p/1.0/a/b.sh",
            "/h/plugins/x/cache/m/p/1.0/a.sh",
            "/h/.claude/plugins/cache/m/p/1.0/a.sh/..",
            "/repo/plugins/cache/m/p/1.0/a.sh",
            "/repo/.claudeish/plugins/cache/m/p/1.0/a.sh",
        ] {
            assert_eq!(InPlugin::of(&Path::new(HOME).join(none)), None, "{none}");
        }
        assert_eq!(
            InPlugin::of(Path::new(".claude/plugins/cache/m/p/1/a")),
            None
        );
        // Of a home folder that lies in such a place itself, the profile's.
        let deep = |profile: &str| {
            let file = format!("/x/plugins/cache/a/b/{profile}/plugins/cache/m/p/1/a");
            InPlugin::of(Path::new(&file)).unwrap()
        };
        assert_ne!(deep(".claude"), deep(".claude-work"));
        assert!(InPlugin::of(Path::new("/e/profiles/w/home/plugins/cache/m/p/1/a")).is_some());
    }

    #[test]
    fn a_profile_of_any_name_is_known_by_what_it_holds() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("dotfiles/claude/plugins/cache/m/p/1/a");
        assert_eq!(InPlugin::of(&file), None);
        let list = dir
            .path()
            .join("dotfiles/claude/plugins/installed_plugins.json");
        std::fs::create_dir_all(list.parent().unwrap()).unwrap();
        std::fs::write(list, "{}").unwrap();
        assert!(InPlugin::of(&file).is_some());
    }

    #[test]
    fn an_update_is_trusted_where_its_bytes_are_those_trusted() {
        let dir = tempfile::tempdir().unwrap();
        let at = |path: &str| Path::new(HOME).join(path);
        Trusted::trust(dir.path(), &at("m/p/1.0/run.sh"), "aa").unwrap();
        Trusted::trust(
            dir.path(),
            Path::new("/h/.claude/skills/p/1.0/run.sh"),
            "aa",
        )
        .unwrap();
        let trusts = |path: &str, sha256: &str| {
            Trusted::load(dir.path()).trusts_bytes(&at(path), Some(sha256))
        };
        assert!(trusts("m/p/1.1/run.sh", "aa"));
        assert!(!trusts("m/p/1.1/run.sh", "bb"), "changed in the update");
        assert!(!trusts("m/p/1.1/hooks/run.sh", "aa"), "moved in it");
        assert!(!trusts("m/evil/1.0/run.sh", "aa"));
        assert!(!trusts("/h/.claude/skills/p/1.1/run.sh", "aa"), "no plugin");
        let trusted = Trusted::load(dir.path());
        assert!(!trusted.trusts_bytes(&at("m/p/1.1/run.sh"), None));
        assert!(!trusted.trusts(&at("m/p/1.1/run.sh"), Some("aa")));
        // What a file leads to may be another there.
        for (rule, carried) in [
            ("fetch-run", true),
            ("judge-suspicious", true),
            ("secret-import", false),
            ("secret-file", false),
            ("runs-unread", false),
            ("opaque-file", true),
        ] {
            let now = |path: &str| trusted.trusts_found(rule, &at(path), Some("aa"));
            assert_eq!(now("m/p/1.1/run.sh"), carried, "{rule}");
            assert!(now("m/p/1.0/run.sh"), "{rule}");
        }
        // What a person said last of a version goes before the others.
        Trusted::trust(dir.path(), &at("m/p/1.1/run.sh"), "bb").unwrap();
        assert!(trusts("m/p/1.1/run.sh", "bb") && !trusts("m/p/1.1/run.sh", "aa"));
        assert!(trusts("m/p/2.0/run.sh", "aa") && trusts("m/p/2.0/run.sh", "bb"));
    }
}
