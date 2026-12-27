use std::fs;
use std::os::unix::fs::symlink;

use super::*;

/// A plugin in a folder of its own, and a file beside it.
fn plugin() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap().join("plugin");
    for file in [
        "plugin/.claude-plugin/plugin.json",
        "plugin/parts/run/a.md",
        "plugin/parts/on.json",
        "plugin/parts/tools.json",
        "plugin/node_modules/kit/skills/x/SKILL.md",
        "beside/a.md",
    ] {
        let file = dir.path().join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, "{}").unwrap();
    }
    (dir, root)
}

fn of(root: &Path, sort: Sort) -> Plugin {
    Plugin {
        root: root.to_path_buf(),
        sort,
    }
}

fn read_in(root: &Path, manifest: &str) -> Parts {
    read(&[of(root, Sort::Claude)], manifest).parts
}

fn as_named(parts: &Parts, path: &Path) -> Named {
    parts.of(std::iter::once(path))
}

#[test]
fn a_part_is_named_by_a_path_or_by_a_list_of_them() {
    let (_dir, root) = plugin();
    let manifest = r#"{"commands": ["./parts/run", 7, "./gone"], "hooks": "parts/on.json",
        "mcpServers": ["./parts/../parts/tools.json", {"x": {"command": "y"}}]}"#;
    for manifest in [manifest.to_owned(), format!("\u{FEFF}{manifest}")] {
        let parts = read_in(&root, &manifest);
        let commands = Named {
            commands: true,
            ..Named::default()
        };
        assert_eq!(as_named(&parts, &root.join("parts/run/a.md")), commands);
        assert_eq!(as_named(&parts, &root.join("parts/run")), commands);
        let on = as_named(&parts, &root.join("parts/on.json"));
        assert!(on.runs && !on.commands && !on.servers);
        let tools = as_named(&parts, &root.join("parts/tools.json"));
        assert!(tools.servers && !tools.commands && !tools.runs);
        assert_eq!(as_named(&parts, &root.join("parts")), Named::default());
        assert!(!parts.too_many);
        assert!(parts.unwalked.is_empty(), "the walk comes to them all");
    }
}

#[test]
fn a_path_that_leads_out_of_the_plugin_is_not_followed() {
    let (_dir, root) = plugin();
    let beside = root.parent().unwrap().join("beside");
    symlink(&beside, root.join("link")).unwrap();
    let inside = root.join("parts/run");
    for out in [
        "../beside",
        "./link",
        "./link/a.md",
        beside.to_str().unwrap(),
        inside.to_str().unwrap(),
        "./parts/run\u{0}",
    ] {
        let manifest = serde_json::json!({ "commands": out }).to_string();
        assert_eq!(read_in(&root, &manifest), Parts::default(), "{out}");
    }
}

#[test]
fn what_is_no_manifest_names_nothing() {
    let (_dir, root) = plugin();
    for manifest in [
        "",
        "{",
        "[]",
        "\"x\"",
        r#"{"commands": 1}"#,
        r#"{"name": "./parts/run"}"#,
    ] {
        assert_eq!(read_in(&root, manifest), Parts::default(), "{manifest}");
    }
}

#[test]
fn a_part_in_a_folder_the_walk_passes_by_is_walked_once() {
    let (_dir, root) = plugin();
    let kit = root.join("node_modules/kit/skills");
    let manifest = r#"{"skills": ["./node_modules/kit/skills", "node_modules/kit/skills/"]}"#;
    let mut all = Parts::default();
    all.add(read_in(&root, manifest));
    assert_eq!(all.unwalked.take(), [(root.clone(), kit.clone())]);
    assert!(all.unwalked.is_empty(), "already given");
    assert_eq!(
        as_named(&all, &kit),
        Named::default(),
        "read by its own names"
    );
}

#[test]
fn past_the_most_paths_the_rest_are_told_of_and_not_followed() {
    let (_dir, root) = plugin();
    let named = |before: usize| {
        let mut paths = vec!["./gone"; before];
        paths.push("./parts/run");
        let manifest = serde_json::json!({ "commands": paths }).to_string();
        let parts = read_in(&root, &manifest);
        (
            as_named(&parts, &root.join("parts/run/a.md")).commands,
            parts.too_many,
        )
    };
    assert_eq!(named(MOST - 1), (true, false));
    assert_eq!(named(MOST), (false, true));
}

#[test]
fn a_command_by_its_name_is_named_by_its_source() {
    let (_dir, root) = plugin();
    let manifest = r#"{"commands": {
        "a": {"source": "./parts/run/a.md"}, "b": {"source": "../beside/a.md"},
        "c": {"content": "Now !`sh ./c.sh`"}, "d": 1},
        "skills": {"x": {"source": "./node_modules/kit/skills"}}}"#;
    let parts = read_in(&root, manifest);
    assert!(as_named(&parts, &root.join("parts/run/a.md")).commands);
    assert_eq!(parts.named.len(), 1, "{parts:?}");
    assert!(
        parts.unwalked.is_empty(),
        "no other key has an object of them"
    );
}

#[test]
fn a_part_under_its_usual_name_is_known_through_a_link() {
    let (_dir, root) = plugin();
    let beside = root.parent().unwrap().join("beside");
    fs::create_dir_all(root.join("monitors")).unwrap();
    for (name, to) in [
        ("commands", root.join("parts/run")),
        ("monitors/monitors.json", root.join("parts/on.json")),
        (".lsp.json", root.join("parts/tools.json")),
        ("hooks", beside),
    ] {
        symlink(to, root.join(name)).unwrap();
    }
    let parts = read_in(&root, "{}");
    let tools = as_named(&parts, &root.join("parts/tools.json"));
    assert!(tools.languages && !tools.servers);
    assert!(as_named(&parts, &root.join("parts/on.json")).runs);
    assert!(as_named(&parts, &root.join("parts/run/a.md")).commands);
    assert_eq!(parts.named.len(), 3, "none out of the plugin: {parts:?}");
    let codex = read(&[of(&root, Sort::Codex)], "{}");
    assert_eq!(codex, Manifest::default(), "they are Claude's names");
}

#[test]
fn a_usual_name_says_what_a_file_is_with_no_manifest() {
    let parts = Parts::default();
    assert!(as_named(&parts, Path::new("/x/.lsp.json")).languages);
    assert!(as_named(&parts, Path::new("/x/monitors/monitors.json")).runs);
    for path in ["/x/x.lsp.json", "/x/monitors.json", "/x/hooks/hooks.json"] {
        assert_eq!(
            as_named(&parts, Path::new(path)),
            Named::default(),
            "{path}"
        );
    }
}

#[test]
fn codex_reads_only_its_own_keys() {
    let (_dir, root) = plugin();
    let manifest = r#"{"hooks": ["./parts/on.json", {"Stop": [{"command": "a"}]}],
        "skills": "./node_modules/kit/skills", "commands": "./parts/run",
        "mcpServers": {"x": {"command": "b"}}}"#;
    let read = read(&[of(&root, Sort::Codex)], manifest);
    let named = [(Part::Runs, root.join("parts/on.json"))];
    assert_eq!(read.parts.named, HashSet::from(named));
    assert!(!read.parts.unwalked.is_empty());
    let inline = Inline {
        commands: vec!["a".into()],
        ..Inline::default()
    };
    assert_eq!(read.inline, [(root, inline)]);
}

#[test]
fn a_manifest_of_several_plugins_is_read_for_each_up_to_the_most() {
    let (dir, root) = plugin();
    let manifest = r#"{"commands": "./parts/run", "hooks": {"Stop": [{"command": "a"}]}}"#;
    let other = dir.path().canonicalize().unwrap().join("other");
    fs::create_dir_all(other.join("parts/run")).unwrap();
    let both = [&root, &other].map(|root| of(root, Sort::Claude));
    let read_both = read(&both, manifest);
    assert!(as_named(&read_both.parts, &root.join("parts/run")).commands);
    assert!(as_named(&read_both.parts, &other.join("parts/run")).commands);
    assert_eq!(read_both.inline.len(), 2);
    assert_eq!(read_both.inline[1].0, other);
    let most = Sort::Claude.most();
    for (count, too_many) in [(most, false), (most + 1, true)] {
        let read = read(&vec![both[0].clone(); count], manifest);
        assert_eq!(read.parts.too_many, too_many);
        assert_eq!(read.inline.len(), most);
    }
}

#[test]
fn a_key_twice_is_told_of_only_where_the_manifest_holds_servers() {
    let (_dir, root) = plugin();
    let twice = |manifest: &str| read(&[of(&root, Sort::Claude)], manifest).twice;
    let server = r#""mcpServers": {"x": {"command": "a", "command": "b"}}"#;
    let said = twice(&format!("\u{FEFF}{{{server}}}")).unwrap();
    assert!(said.contains("\"command\" is written twice"), "{said}");
    assert!(twice(r#"{"lspServers": {"x": {"command": "a"}}, "name": 1, "name": 2}"#).is_some());
    assert_eq!(twice(r#"{"mcpServers": {"x": {"command": "a"}}}"#), None);
    assert_eq!(twice(r#"{"name": 1, "name": 2, "hooks": {}}"#), None);
}
