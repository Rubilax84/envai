use std::os::unix::fs::{PermissionsExt, symlink};

use serde_json::json;

use super::*;

fn folder() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    (dir, root)
}

fn write(path: &Path) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, "{}").unwrap();
}

fn plugin(root: PathBuf, sort: Sort) -> Plugin {
    Plugin { root, sort }
}

#[test]
fn a_folder_of_a_manifest_is_known_by_its_name_in_any_case() {
    for name in [".claude-plugin", ".Claude-Plugin", ".codex-plugin"] {
        assert!(holds(OsStr::new(name)), "{name}");
    }
    for name in ["claude-plugin", ".claude", "plugin.json"] {
        assert!(!holds(OsStr::new(name)), "{name}");
    }
}

#[test]
fn a_manifest_is_of_the_plugin_its_name_stands_in() {
    let (_dir, root) = folder();
    let (deck, kit) = (root.join("deck"), root.join("kit"));
    // The folder is a link, and then the file.
    write(&deck.join("meta/plugin.json"));
    symlink(deck.join("meta"), deck.join(".claude-plugin")).unwrap();
    fs::create_dir_all(kit.join(".claude-plugin")).unwrap();
    symlink(
        deck.join("meta/plugin.json"),
        kit.join(".claude-plugin/plugin.json"),
    )
    .unwrap();
    write(&kit.join(".claude-plugin/marketplace.json"));
    write(&kit.join(".codex-plugin/plugin.json"));
    let mut known = Manifests::default();
    for folder in [
        deck.join(".claude-plugin"),
        kit.join(".claude-plugin"),
        kit.join(".codex-plugin"),
        kit.join(".codex-plugin"),
        root.join("gone/.claude-plugin"),
        deck.join("meta"),
        PathBuf::from("/"),
    ] {
        known.note(&folder);
    }
    assert_eq!(
        known.of(&deck.join("meta/plugin.json")),
        [
            plugin(deck, Sort::Claude),
            plugin(kit.clone(), Sort::Claude)
        ]
    );
    let market = known.of(&kit.join(".claude-plugin/marketplace.json"));
    assert_eq!(market, [plugin(kit.clone(), Sort::Marketplace)]);
    let codex = known.of(&kit.join(".codex-plugin/plugin.json"));
    assert_eq!(codex, [plugin(kit.clone(), Sort::Codex)], "once");
    assert!(known.of(&kit.join("plugin.json")).is_empty());
    assert_eq!(known.plugins.len(), 3);
}

#[test]
fn no_more_plugins_of_a_manifest_are_kept_than_show_there_are_too_many() {
    let (_dir, root) = folder();
    write(&root.join("meta/plugin.json"));
    let mut known = Manifests::default();
    for n in 0..SHARED + 3 {
        let deck = root.join(n.to_string());
        fs::create_dir_all(&deck).unwrap();
        symlink(root.join("meta"), deck.join(".claude-plugin")).unwrap();
        known.note(&deck.join(".claude-plugin"));
    }
    assert_eq!(known.of(&root.join("meta/plugin.json")).len(), SHARED + 1);
}

#[test]
fn a_marketplace_tells_of_the_plugin_that_is_its_own_folder() {
    let sources = [
        json!("./"),
        json!("."),
        json!("./."),
        json!("./deck"),
        json!(".."),
        json!("/"),
        json!(""),
        json!({"source": "github"}),
    ];
    let entries: Vec<_> = sources
        .iter()
        .map(|source| json!({ "source": source }))
        .collect();
    let manifest = json!({ "plugins": entries });
    let own: Vec<&Value> = Sort::Marketplace.entries(&manifest);
    assert_eq!(own, entries[..3].iter().collect::<Vec<_>>());
    assert!(Sort::Marketplace.entries(&json!({"plugins": 1})).is_empty());
    assert_eq!(Sort::Claude.entries(&manifest), [&manifest]);
    assert_eq!(Sort::Codex.entries(&manifest), [&manifest]);
}

#[test]
fn the_manifests_above_a_file_are_those_there_and_those_that_cannot_be_seen() {
    let (_dir, root) = folder();
    let deck = root.join("in/deck");
    let far = root.join(".claude-plugin/plugin.json");
    let near = deck.join(".claude-plugin/plugin.json");
    write(&far);
    write(&near);
    write(&deck.join("skills/x/.claude-plugin/plugin.json"));
    let unit = deck.join("skills/x");
    assert_eq!(above(&unit, &root), [near.clone(), far.clone()]);
    assert_eq!(above(&unit, &root.join("in")), std::slice::from_ref(&near));
    assert!(above(&unit, &root.join("other")).is_empty());
    let shut = |mode| fs::set_permissions(near.parent().unwrap(), fs::Permissions::from_mode(mode));
    shut(0o000).unwrap();
    let found = above(&unit, &root.join("in"));
    shut(0o700).unwrap();
    let market = near.with_file_name("marketplace.json");
    assert_eq!(found, [near, market], "it may be there");
}

#[test]
fn a_folder_named_in_other_letter_case_holds_the_manifest_of_its_plugin() {
    // Known by the name it has, so on a disk that tells the case apart too.
    let (_dir, root) = folder();
    let mut known = Manifests::default();
    for (name, sort) in [
        (".Claude-Plugin", Sort::Claude),
        (".CODEX-plugin", Sort::Codex),
    ] {
        let deck = root.join(name.trim_start_matches('.'));
        write(&deck.join(name).join("plugin.json"));
        known.note(&deck.join(name));
        let of = known.of(&deck.join(name).join("plugin.json"));
        assert_eq!(of, [plugin(deck, sort)], "{name}");
    }
    assert_eq!(known.count(), 2);
}
