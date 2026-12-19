//! Codex's sandbox and its asking, as its `config.toml` sets them.

use std::path::Path;

use toml::{Table, Value};

use super::{CONFIG_FILE, Codex};
use crate::core::holding::{Held, Holding, Setting};
use crate::core::scan::{Place, codex_config, in_folders};

const SANDBOX: &str = "sandbox_mode";
const ASKS: &str = "approval_policy";
/// Keys that put other values over the two.
const OVER: [&str; 2] = ["profile", "default_permissions"];

impl Holding for Codex {
    fn held(&self, profile: &Path, home: &Path, cwd: &Path) -> Held {
        let own = codex_config::load(&profile.join(CONFIG_FILE));
        let projects = in_folders(cwd, home, &[".codex/config.toml"], &[]);
        let projects: Vec<_> = projects
            .iter()
            .map(|(Place::File(path) | Place::Tree(path))| codex_config::load(path))
            .collect();
        let of = |key| setting(key, &own, &projects);
        Held::AsSet {
            sandbox: of(SANDBOX),
            asks: of(ASKS),
        }
    }
}

/// `key` of the profile's `own` config, unless something envai does not
/// resolve may put another value over it.
fn setting(key: &str, own: &Loaded, projects: &[Loaded]) -> Setting {
    let Ok(own) = own else {
        return Setting::Unknown("its config.toml cannot be read");
    };
    let sets = |config: &Table| OVER.iter().any(|over| config.contains_key(*over));
    if own.as_ref().is_some_and(sets) {
        return Setting::Unknown("its config.toml takes it from a profile or a set of permissions");
    }
    let over = |project: &Loaded| match project {
        Ok(None) => false,
        Ok(Some(config)) => sets(config) || config.contains_key(key),
        Err(_) => true,
    };
    if projects.iter().any(over) {
        return Setting::Unknown("a .codex/config.toml of the project may set it");
    }
    match own.as_ref().and_then(|config| config.get(key)) {
        None => Setting::NotSet,
        Some(Value::String(value)) => Setting::Is(value.clone()),
        Some(_) => Setting::Unknown("it is set in parts"),
    }
}

/// A config, or none where there is no such file.
type Loaded = std::io::Result<Option<Table>>;

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    /// What is told with `own` in the profile and `project` above the folder.
    fn held(own: Option<&str>, project: Option<&str>) -> (Setting, Setting) {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let (profile, app) = (home.join(".codex"), home.join("w/app"));
        fs::create_dir_all(&profile).unwrap();
        fs::create_dir_all(home.join("w/.codex")).unwrap();
        if let Some(own) = own {
            fs::write(profile.join(CONFIG_FILE), own).unwrap();
        }
        if let Some(project) = project {
            fs::write(home.join("w/.codex/config.toml"), project).unwrap();
        }
        match Codex.held(&profile, home, &app) {
            Held::AsSet { sandbox, asks } => (sandbox, asks),
            Held::Untold => panic!("Codex has both"),
        }
    }

    fn is(value: &str) -> Setting {
        Setting::Is(value.into())
    }

    fn unknown(told: &Setting, why: &str) -> bool {
        matches!(told, Setting::Unknown(said) if said.contains(why))
    }

    #[test]
    fn the_sandbox_and_the_asking_are_told_apart() {
        let both = "approval_policy = \"never\"\nsandbox_mode = \"read-only\"";
        assert_eq!(held(Some(both), None), (is("read-only"), is("never")));
        let one = "approval_policy = \"never\"";
        assert_eq!(held(Some(one), None), (Setting::NotSet, is("never")));
        assert_eq!(held(None, None), (Setting::NotSet, Setting::NotSet));
        let elsewhere = "[other]\nsandbox_mode = \"read-only\"";
        assert_eq!(held(Some(elsewhere), None).0, Setting::NotSet);
    }

    #[test]
    fn what_may_put_another_value_over_it_makes_it_unknown() {
        let own = "sandbox_mode = \"read-only\"\napproval_policy = \"never\"";
        for over in ["profile = \"x\"", "default_permissions = \"x\""] {
            let (sandbox, asks) = held(Some(&format!("{over}\n{own}")), None);
            assert!(unknown(&sandbox, "permissions") && unknown(&asks, "permissions"));
            let (sandbox, asks) = held(Some(own), Some(over));
            assert!(unknown(&sandbox, "project") && unknown(&asks, "project"));
        }
        let project = "sandbox_mode = \"danger-full-access\"";
        let (sandbox, asks) = held(Some(own), Some(project));
        assert!(unknown(&sandbox, "project"), "{sandbox:?}");
        assert_eq!(asks, is("never"), "the project sets the other alone");
        assert_eq!(held(Some(own), Some("model = \"m\"")).0, is("read-only"));
        assert!(unknown(&held(Some(own), Some("not toml")).0, "project"));
    }

    #[test]
    fn what_cannot_be_read_is_never_told_as_not_set() {
        assert!(unknown(&held(Some("not toml"), None).0, "cannot be read"));
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join(CONFIG_FILE)).unwrap();
        let Held::AsSet { sandbox, .. } = Codex.held(dir.path(), dir.path(), dir.path()) else {
            panic!("Codex has both")
        };
        assert!(unknown(&sandbox, "cannot be read"), "a folder of its name");
        let parts = "approval_policy = { granular = { rules = true } }";
        assert!(unknown(&held(Some(parts), None).1, "in parts"));
    }
}
