use std::fs;

use serde_json::json;

use super::*;
use crate::core::scan::{hash_now, sha256};

/// A profile that knows the marketplace `m`, whose list is `list`.
struct Here(tempfile::TempDir);

impl Here {
    fn new(list: &Value) -> Self {
        let here = Self(tempfile::tempdir().unwrap());
        here.write("m.json", list);
        let known = json!({"m": {"installLocation": here.at("m.json")}});
        here.write("plugins/known_marketplaces.json", &known);
        fs::create_dir_all(here.at("plugins/cache/m/p/1")).unwrap();
        fs::create_dir_all(here.at("plugins/cache/m/p/2")).unwrap();
        here
    }

    fn at(&self, name: &str) -> PathBuf {
        self.0.path().canonicalize().unwrap().join(name)
    }

    fn write(&self, name: &str, value: &Value) {
        let path = self.at(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, value.to_string()).unwrap();
    }

    fn installs(&self, id: &str, version: &str) {
        let copy = json!([{"installPath": self.at(version)}]);
        self.write(
            "plugins/installed_plugins.json",
            &json!({"plugins": {id: copy}}),
        );
    }

    /// The names of the entries of a version.
    fn of(&self, version: &str) -> Vec<String> {
        let plugins = self.at("plugins");
        let entries = Lists::default().entries_of(&plugins, &self.at(version));
        let names = entries
            .into_iter()
            .map(|it| it.unwrap().value["name"].clone());
        names.map(|it| it.as_str().unwrap().to_owned()).collect()
    }
}

const FIRST: &str = "plugins/cache/m/p/1";
const NEXT: &str = "plugins/cache/m/p/2";

#[test]
fn an_entry_is_of_the_version_that_is_installed_by_the_name_it_is_installed_by() {
    let here = Here::new(&json!({"plugins": [{"name": "p"}, {"name": "p.x"}]}));
    assert_eq!(here.of(FIRST), ["p"], "nothing is known to be installed");
    here.installs("q@m", "plugins/cache/m/q/1");
    assert_eq!(here.of(FIRST), ["p"], "what is installed is not there");
    here.installs("p@m", NEXT);
    assert!(here.of(FIRST).is_empty(), "left by an update");
    assert_eq!(here.of(NEXT), ["p"]);
    here.installs("p.x@m", FIRST);
    assert_eq!(here.of(FIRST), ["p.x"], "its folder is named otherwise");
    here.installs("p@other", FIRST);
    assert!(here.of(FIRST).is_empty(), "its marketplace is not known");
}

#[test]
fn an_entry_is_hashed_alone_and_the_same_by_its_name() {
    let list = |p: Value, other: &str| json!({"name": other, "plugins": [p, {"name": other}]});
    let here = Here::new(&list(json!({"name": "p", "hooks": {}, "a": 1}), "q"));
    let entry = || Lists::default().entry(&here.at("plugins"), "m", "p");
    let first = entry().unwrap().unwrap();
    let name = format!("{}!p", here.at("m.json").display());
    assert_eq!(first.file, Path::new(&name));
    let now = || hash_now(&first.file);
    let trusted = now().unwrap();
    assert_eq!(trusted, sha256(first.text().as_bytes()));
    here.write(
        "m.json",
        &list(json!({"a": 1, "hooks": {}, "name": "p"}), "r"),
    );
    assert_eq!(now().as_ref(), Some(&trusted), "others changed");
    here.write(
        "m.json",
        &list(json!({"name": "p", "hooks": {}, "a": 2}), "r"),
    );
    assert_ne!(now(), Some(trusted));
    here.write("m.json", &list(json!({"name": "gone"}), "r"));
    assert_eq!(now(), None, "it is gone");
    here.write("m.json", &list(json!({"name": "p"}), "p"));
    assert_eq!(now(), None, "which one counts cannot be told");
    here.write("m.json", &json!({"name": "no list"}));
    let whole = fs::read(here.at("m.json")).unwrap();
    assert_eq!(now(), Some(sha256(&whole)), "as any other file");
}

#[test]
fn what_an_entry_gives_is_told_from_what_it_says_about_the_plugin() {
    let given = |value: Value| {
        let file = PathBuf::new();
        Entry { file, value }.given_sha256()
    };
    assert_eq!(given(json!({"name": "p", "source": "./p"})), None);
    let hooks = given(json!({"name": "p", "hooks": {"a": 1}}));
    assert!(hooks.is_some());
    assert_eq!(given(json!({"version": "2", "hooks": {"a": 1}})), hooks);
    assert_ne!(given(json!({"name": "p", "hooks": {"a": 2}})), hooks);
}
