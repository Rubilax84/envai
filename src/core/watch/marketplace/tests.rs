use std::fs;

use super::*;

/// A profile `profile` in a folder of its own, whose marketplace `m` is
/// `list` where it knows it at `known`.
struct Here(tempfile::TempDir);

impl Here {
    fn new(list: &str) -> Self {
        let here = Self(tempfile::tempdir().unwrap());
        fs::create_dir_all(here.root()).unwrap();
        here.write("market/.claude-plugin/marketplace.json", list);
        here.knows("profile", "market");
        here
    }

    fn at(&self, name: &str) -> PathBuf {
        self.0.path().canonicalize().unwrap().join(name)
    }

    fn root(&self) -> PathBuf {
        self.at("profile/plugins/cache/m/p/1.0.0")
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.at(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn knows(&self, profile: &str, market: &str) {
        let known = serde_json::json!({"m": {"installLocation": self.at(market)}});
        let file = format!("{profile}/plugins/known_marketplaces.json");
        self.write(&file, &known.to_string());
    }

    fn gives_nothing(&self) -> bool {
        gives_nothing(&[self.at("profile"), self.at("other")], &self.root())
    }
}

const PLAIN: &str = r#"{"plugins": [{"name": "q", "commands": "./"}, {"name": "p"}]}"#;

#[test]
fn a_plain_entry_gives_nothing_and_one_with_parts_does() {
    assert!(Here::new(PLAIN).gives_nothing());
    for list in [
        r#"{"plugins": [{"name": "p", "commands": "./README.md"}]}"#,
        r#"{"plugins": [{"name": "p"}, {"name": "p"}]}"#,
        r#"{"plugins": [{"name": "P"}]}"#,
        r#"{"plugins": {}}"#,
        r#"[]"#,
        "{",
    ] {
        assert!(!Here::new(list).gives_nothing(), "{list}");
    }
}

#[test]
fn a_marketplace_that_cannot_be_read_may_give_anything() {
    let here = Here::new(PLAIN);
    here.knows("profile", "gone");
    assert!(!here.gives_nothing(), "its list is gone");
    here.knows("profile", "market/.claude-plugin/marketplace.json");
    assert!(here.gives_nothing(), "known by its file");
    here.write("profile/plugins/known_marketplaces.json", "{}");
    assert!(!here.gives_nothing(), "not known");
    fs::remove_file(here.at("profile/plugins/known_marketplaces.json")).unwrap();
    assert!(!here.gives_nothing(), "none known");
    assert!(!gives_nothing(&[], &here.root()), "no profile reads it");
    assert!(!gives_nothing(&[here.at("profile")], Path::new("/p")));
}

#[test]
fn every_profile_that_reads_the_plugin_has_a_say() {
    let here = Here::new(PLAIN);
    fs::create_dir_all(here.at("other/plugins")).unwrap();
    let cache = here.at("other/plugins/cache");
    std::os::unix::fs::symlink(here.at("profile/plugins/cache"), &cache).unwrap();
    assert!(!here.gives_nothing(), "the other knows no marketplace");
    here.knows("other", "market");
    assert!(here.gives_nothing());
    let more = r#"{"plugins": [{"name": "p", "agents": "./"}]}"#;
    here.write("more/.claude-plugin/marketplace.json", more);
    here.knows("other", "more");
    assert!(!here.gives_nothing(), "the other's gives more");
    fs::remove_file(&cache).unwrap();
    fs::create_dir_all(&cache).unwrap();
    assert!(here.gives_nothing(), "the other reads plugins of its own");
}
