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

fn read_in(root: &Path, manifest: &str) -> Parts {
    read(&root.join(".claude-plugin/plugin.json"), manifest)
}

#[test]
fn a_manifest_is_known_by_its_folder_and_its_name_in_any_case() {
    for path in [
        "/x/.claude-plugin/plugin.json",
        "/x/.Claude-Plugin/Plugin.JSON",
    ] {
        assert!(is_manifest(Path::new(path)), "{path}");
    }
    for path in [
        "/x/plugin.json",
        "/x/.claude-plugin/marketplace.json",
        "plugin.json",
        "/",
    ] {
        assert!(!is_manifest(Path::new(path)), "{path}");
    }
}

#[test]
fn a_part_is_named_by_a_path_or_by_a_list_of_them() {
    let (_dir, root) = plugin();
    let manifest = r#"{"commands": ["./parts/run", 7, "./gone"], "hooks": "parts/on.json",
        "mcpServers": ["./parts/../parts/tools.json", {"x": {"command": "y"}}]}"#;
    for manifest in [manifest.to_owned(), format!("\u{FEFF}{manifest}")] {
        let mut parts = read_in(&root, &manifest);
        let commands = Named {
            commands: true,
            ..Named::default()
        };
        assert_eq!(parts.of(&root.join("parts/run/a.md")), commands);
        assert_eq!(parts.of(&root.join("parts/run")), commands);
        let on = parts.of(&root.join("parts/on.json"));
        assert!(on.hooks && !on.commands && !on.servers);
        let tools = parts.of(&root.join("parts/tools.json"));
        assert!(tools.servers && !tools.commands && !tools.hooks);
        assert_eq!(parts.of(&root.join("parts")), Named::default());
        assert!(!parts.too_many);
        assert!(parts.unwalked().is_empty(), "the walk comes to them all");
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
    assert_eq!(
        read(Path::new("plugin.json"), r#"{"commands": "x"}"#),
        Parts::default()
    );
}

#[test]
fn a_part_in_a_folder_the_walk_passes_by_is_walked_once() {
    let (_dir, root) = plugin();
    let kit = root.join("node_modules/kit/skills");
    let manifest = r#"{"skills": ["./node_modules/kit/skills", "node_modules/kit/skills/"]}"#;
    let mut all = Parts::default();
    all.add(read_in(&root, manifest));
    assert_eq!(all.unwalked(), [Place::Tree(kit.clone())]);
    assert!(all.unwalked().is_empty(), "already given");
    assert_eq!(all.of(&kit), Named::default(), "read by its own names");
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
            parts.of(&root.join("parts/run/a.md")).commands,
            parts.too_many,
        )
    };
    assert_eq!(named(MOST - 1), (true, false));
    assert_eq!(named(MOST), (false, true));
}
