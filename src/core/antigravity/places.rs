//! Where Antigravity finds what it loads: the four names a folder of its
//! customizations may have in a project, its folder for every project, and
//! the lists there (`skills.json`, `plugins.json`) that name other folders.
//! By the documentation the program itself carries (1.6.4).

use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

use serde_json::Value;

use crate::core::plain_file;
use crate::core::scan::Place;

/// A project's own, in the folder it works in and in those above.
const PROJECT: [&str; 4] = [".agents", "_agents", ".agent", "_agent"];
/// For every project, below the home.
const GLOBAL: &str = ".gemini/config";
const TREES: [&str; 6] = [
    "rules",
    "workflows",
    "global_workflows",
    "skills",
    "agents",
    "plugins",
];
const FILES: [&str; 2] = ["hooks.json", "mcp_config.json"];
/// Each names folders to look in, and other lists like it.
const LISTS: [&str; 4] = [
    "skills.json",
    "plugins.json",
    "rules.json",
    "workflows.json",
];
/// What makes a folder a skill or a plugin.
const HEADS: [&str; 2] = ["SKILL.md", "plugin.json"];
/// The most taken one by one of a folder a list names, and the most lists
/// read for one folder of customizations: far more than anybody keeps.
const MOST: usize = 200;
/// Longer than any such list.
const LIST_BYTES: u64 = 1024 * 1024;

/// What it loads for every project.
pub fn global(home: &Path) -> Vec<Place> {
    of(
        &home.join(GLOBAL),
        home,
        &|named| match named.strip_prefix("~") {
            Ok(below) => Some(home.join(below)),
            Err(_) => Some(home.join(GLOBAL).join(named)),
        },
    )
}

/// What it loads because `folder`, a project's or one above, has it.
pub fn in_folder(folder: &Path) -> Vec<Place> {
    // From elsewhere it takes nothing a project names.
    let inside = |named: &Path| within(named).map(|path| folder.join(path));
    let roots = PROJECT.iter().map(|name| folder.join(name));
    roots.flat_map(|root| of(&root, folder, &inside)).collect()
}

/// The files that have it start programs (hooks, MCP servers) because
/// `folder` has them, its plugins' among them.
pub fn starting(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for place in in_folder(folder) {
        let Place::Tree(tree) = place else { continue };
        let below = fs::read_dir(&tree).into_iter().flatten().flatten();
        let dirs = below.map(|item| item.path()).chain([tree]);
        found.extend(dirs.flat_map(|dir| FILES.map(|name| dir.join(name))));
    }
    let own = PROJECT.map(|root| FILES.map(|name| folder.join(root).join(name)));
    found.extend(own.into_iter().flatten());
    found.retain(|file| file.exists());
    found.sort();
    found.dedup();
    found
}

/// The customizations in `root`, whose lists name paths that `meant` finds.
/// `whole` is a folder never taken whole for what a list says.
fn of(root: &Path, whole: &Path, meant: &dyn Fn(&Path) -> Option<PathBuf>) -> Vec<Place> {
    let mut places: Vec<Place> = FILES
        .iter()
        .chain(&LISTS)
        .map(|name| Place::File(root.join(name)))
        .collect();
    places.extend(TREES.iter().map(|name| Place::Tree(root.join(name))));
    let mut lists: Vec<PathBuf> = LISTS.iter().map(|name| root.join(name)).collect();
    let mut read = HashSet::new();
    while let Some(list) = lists.pop() {
        if read.len() == MOST || !read.insert(list.clone()) {
            continue;
        }
        let Some(said) = said(&list) else { continue };
        let paths = |key: &str| -> Vec<PathBuf> {
            let named = said
                .get(key)
                .and_then(Value::as_array)
                .into_iter()
                .flatten();
            let named = named.filter_map(|each| each.get("path")?.as_str());
            named.filter_map(|path| meant(Path::new(path))).collect()
        };
        for inherited in paths("inherits") {
            places.push(Place::File(inherited.clone()));
            lists.push(inherited);
        }
        for entry in paths("entries") {
            places.extend(entered(&entry, whole));
        }
    }
    places
}

fn said(list: &Path) -> Option<Value> {
    let bytes = plain_file::bytes_up_to(list, LIST_BYTES).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// What it takes of `folder`, which a list names: that skill or plugin, or
/// those one level below, and the pages in it. It is not read whole, as it
/// may be the project itself.
fn entered(folder: &Path, whole: &Path) -> Vec<Place> {
    let is_one = |dir: &Path| HEADS.iter().any(|head| dir.join(head).exists());
    if folder != whole && is_one(folder) {
        return vec![Place::Tree(folder.into())];
    }
    let mut places = Vec::new();
    for item in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = item.path();
        if is_one(&path) {
            places.push(Place::Tree(path));
        } else if path.extension().is_some_and(|ending| ending == "md") {
            places.push(Place::File(path));
        }
        // Walked whole, where the walk's own bound tells that it was cut.
        if places.len() > MOST {
            return vec![Place::Tree(folder.into())];
        }
    }
    places
}

/// `named` without its dots, where it stays below where it starts.
fn within(named: &Path) -> Option<PathBuf> {
    let mut path = PathBuf::new();
    for part in named.components() {
        match part {
            Component::Normal(name) => path.push(name),
            Component::CurDir => {}
            Component::ParentDir if path.pop() => {}
            _ => return None,
        }
    }
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(at: PathBuf, text: &str) {
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, text).unwrap();
    }

    #[test]
    fn a_project_has_its_customizations_under_each_of_four_names() {
        let places = in_folder(Path::new("/p"));
        for root in PROJECT {
            let at = |name: &str| Path::new("/p").join(root).join(name);
            for file in [
                "hooks.json",
                "mcp_config.json",
                "skills.json",
                "plugins.json",
            ] {
                assert!(places.contains(&Place::File(at(file))), "{root}/{file}");
            }
            for tree in ["rules", "workflows", "skills", "agents", "plugins"] {
                assert!(places.contains(&Place::Tree(at(tree))), "{root}/{tree}");
            }
        }
    }

    #[test]
    fn a_list_brings_the_folders_it_names_and_those_of_the_lists_it_inherits() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("p");
        let list = r#"{"inherits": [{"path": "shared/more.json"}, {"path": "../out.json"}],
            "entries": [{"path": "./tools/../kept"}, {"path": "one"}, {"path": "gone"},
                {"path": "../beside"}, {"path": "/abs"}, {"path": "~/x"}, {"no": 1}, 7]}"#;
        write(p.join(".agents/skills.json"), list);
        // Names itself too: read once.
        let more = r#"{"inherits": [{"path": "shared/more.json"}], "entries": [{"path": "."}]}"#;
        write(p.join("shared/more.json"), more);
        write(
            dir.path().join("out.json"),
            r#"{"entries": [{"path": "never"}]}"#,
        );
        for skill in ["kept/a", "one", "top", "never/n", "../beside/b"] {
            write(p.join(skill).join("SKILL.md"), "x");
        }
        write(p.join("kept/b/plugin.json"), "{}");
        write(p.join("kept/plain/notes.txt"), "x");
        write(p.join("kept/rule.md"), "x");
        write(p.join("SKILL.md"), "x");
        let usual = in_folder(&dir.path().join("empty"));
        let mut found: Vec<Place> = in_folder(&p);
        let own = |place: &Place| match place {
            Place::File(path) | Place::Tree(path) => {
                let below = path.strip_prefix(&p).unwrap();
                !PROJECT.iter().any(|root| below.starts_with(root))
            }
        };
        assert_eq!(
            found.len(),
            usual.len() + found.iter().filter(|p| own(p)).count()
        );
        found.retain(own);
        let tree = |name: &str| Place::Tree(p.join(name));
        let file = |name: &str| Place::File(p.join(name));
        let expected = [
            tree("kept/a"),
            tree("kept/b"),
            file("kept/rule.md"),
            tree("one"),
            file("shared/more.json"),
            tree("top"),
            file("SKILL.md"),
        ];
        for place in &expected {
            assert!(found.contains(place), "{place:?} in {found:?}");
        }
        // `one` twice: named, and one level below the project.
        let all: HashSet<&Place> = found.iter().collect();
        assert_eq!(all.len(), expected.len(), "{found:?}");
    }

    #[test]
    fn what_is_for_every_project_may_name_folders_anywhere() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("h");
        let away = dir.path().join("away");
        let list =
            serde_json::json!({"entries": [{"path": away}, {"path": "~/mine"}, {"path": "near"}]});
        write(home.join(".gemini/config/plugins.json"), &list.to_string());
        for plugin in [
            away.join("a"),
            home.join("mine/b"),
            home.join(".gemini/config/near/c"),
        ] {
            write(plugin.join("plugin.json"), "{}");
        }
        let places = global(&home);
        for tree in [
            away.join("a"),
            home.join("mine/b"),
            home.join(".gemini/config/near/c"),
            home.join(".gemini/config/plugins"),
            home.join(".gemini/config/global_workflows"),
        ] {
            assert!(places.contains(&Place::Tree(tree.clone())), "{tree:?}");
        }
    }

    #[test]
    fn what_starts_programs_is_found_in_the_project_and_in_its_plugins() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        assert!(starting(p).is_empty());
        write(
            p.join(".agents/plugins.json"),
            r#"{"entries": [{"path": "kept/one"}]}"#,
        );
        write(p.join("kept/one/plugin.json"), "{}");
        let files = [
            "_agent/mcp_config.json",
            ".agents/hooks.json",
            ".agents/plugins/a/hooks.json",
            "kept/one/mcp_config.json",
        ];
        for file in files {
            write(p.join(file), "{}");
        }
        write(p.join("kept/two/hooks.json"), "{}");
        let mut expected = files.map(|file| p.join(file));
        expected.sort();
        assert_eq!(starting(p), expected);
    }

    #[test]
    fn a_folder_of_too_many_is_given_whole_and_a_list_that_is_none_brings_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        write(
            p.join(".agent/rules.json"),
            r#"{"entries": [{"path": "many"}]}"#,
        );
        for n in 0..=MOST {
            write(p.join(format!("many/{n}.md")), "x");
        }
        assert!(in_folder(p).contains(&Place::Tree(p.join("many"))));
        fs::remove_file(p.join("many/0.md")).unwrap();
        let places = in_folder(p);
        assert!(!places.contains(&Place::Tree(p.join("many"))));
        assert!(places.contains(&Place::File(p.join("many/1.md"))));
        let bare = in_folder(&p.join("none")).len();
        for none in ["{ not json", "[]", r#"{"entries": {"path": "many"}}"#] {
            write(p.join(".agent/rules.json"), none);
            assert_eq!(in_folder(p).len(), bare, "{none}");
        }
    }
}
