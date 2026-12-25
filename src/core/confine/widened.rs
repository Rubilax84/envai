//! What opens the walls from outside envai's own settings for them: a flag of
//! the start, and the settings files Claude reads beside envai's, whose lists
//! gather with it.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::outside::is_flag;
use super::settings_files::{self, Read};
use super::{opens_elsewhere, reaches_out};
use crate::core::config::NestConfig;
use crate::core::nest::Nest;

const ADD_DIR: &str = "--add-dir";

/// Keys that open files, or let a command out of the sandbox.
const OPEN_FILES: [&str; 4] = [
    "/permissions/additionalDirectories",
    "/sandbox/filesystem/allowRead",
    "/sandbox/filesystem/allowWrite",
    "/sandbox/excludedCommands",
];
/// Keys that open a way to other programs of the computer, wherever they are
/// set: what listens there may do what the walls keep from commands.
const OPEN_SOCKETS: [&str; 3] = [
    "/sandbox/network/allowUnixSockets",
    "/sandbox/network/allowAllUnixSockets",
    "/sandbox/network/allowMachLookup",
];
/// Keys that open a way out beside the sites, wherever they are set.
const OPEN_NETWORK: [&str; 2] = [
    "/sandbox/network/httpProxyPort",
    "/sandbox/network/socksProxyPort",
];
/// Sites count where the profile's own settings name them, and only there.
const SITES: &str = "/sandbox/network/allowedDomains";

/// What widens each wall, in words; nothing where the walls are envai's alone.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Widened {
    pub files: Vec<String>,
    pub network: Vec<String>,
    pub sockets: Vec<String>,
}

impl Widened {
    /// For a start with `args` after those of the settings, which reads the
    /// settings files `project` of its project.
    pub fn of(nest: &Nest, config: &NestConfig, project: &[PathBuf], args: &[OsString]) -> Self {
        let mut widened = Self::default();
        let set = config.args.iter().map(|arg| arg.as_bytes());
        let typed = args.iter().map(|arg| arg.as_encoded_bytes());
        if set.chain(typed).any(|arg| is_flag(arg, ADD_DIR)) {
            let why = format!("{ADD_DIR} opens more folders; allow-read and allow-edit give them");
            widened.files.push(why);
        }
        for file in project {
            widened.read(file, false);
        }
        widened.read(&nest.profile().join("settings.json"), true);
        widened
    }

    fn read(&mut self, file: &Path, of_profile: bool) {
        let settings = match settings_files::read(file) {
            Read::Nothing => return,
            Read::Settings(settings) => settings,
            Read::Unreadable => return self.files.push(unreadable(file)),
        };
        let says = |key: &&str| settings.pointer(key).is_some_and(is_said);
        let named = |key: &str| format!("{} sets {}", file.display(), dotted(key));
        let allowed = |opens: fn(&str) -> bool| {
            let rules = settings.pointer("/permissions/allow");
            let rules = rules.and_then(Value::as_array).into_iter().flatten();
            let mut rules = rules.filter_map(Value::as_str);
            rules
                .find(|rule| opens(rule))
                .map(|rule| format!("{} allows {rule}", file.display()))
        };
        let files = OPEN_FILES.into_iter().filter(|key| says(key));
        self.files.extend(files.map(named));
        self.files.extend(allowed(opens_elsewhere));
        let network = OPEN_NETWORK.into_iter().filter(|key| says(key));
        self.network.extend(network.map(named));
        let sockets = OPEN_SOCKETS.into_iter().filter(|key| says(key));
        self.sockets.extend(sockets.map(named));
        if of_profile {
            self.network.extend(says(&SITES).then(|| named(SITES)));
            self.network.extend(allowed(reaches_out));
        }
    }
}

/// Set to something that opens: not an empty list, `false` or `null`.
fn is_said(value: &Value) -> bool {
    match value {
        Value::Null | Value::Bool(false) => false,
        Value::Array(list) => !list.is_empty(),
        _ => true,
    }
}

fn dotted(pointer: &str) -> String {
    pointer.trim_start_matches('/').replace('/', ".")
}

fn unreadable(file: &Path) -> String {
    format!("{} cannot be read as settings", file.display())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::core::confine::of_project;

    struct Place {
        _dir: tempfile::TempDir,
        nest: Nest,
    }

    fn place() -> Place {
        let dir = tempfile::tempdir().unwrap();
        let nest = Nest::at(&dir.path().canonicalize().unwrap());
        Place { _dir: dir, nest }
    }

    impl Place {
        fn write(&self, file: PathBuf, text: &str) {
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }

        fn project(&self, text: &str) -> Widened {
            self.write(self.nest.root().join(".claude/settings.json"), text);
            self.widened(&[])
        }

        fn profile(&self, text: &str) -> Widened {
            self.write(self.nest.profile().join("settings.json"), text);
            self.widened(&[])
        }

        fn widened(&self, args: &[&str]) -> Widened {
            let args: Vec<OsString> = args.iter().map(OsString::from).collect();
            let config = NestConfig::default();
            let project = of_project(&self.nest, self.nest.root());
            Widened::of(&self.nest, &config, &project, &args)
        }
    }

    #[test]
    fn nothing_widens_where_nothing_is_set() {
        assert_eq!(place().widened(&["--model", "x"]), Widened::default());
        assert_eq!(place().project(""), Widened::default());
    }

    #[test]
    fn add_dir_widens_typed_or_set_in_either_spelling() {
        for args in [["--add-dir", "/x"], ["-p", "--add-dir=/x"]] {
            assert_eq!(place().widened(&args).files.len(), 1, "{args:?}");
        }
        assert!(place().widened(&["--add-directory"]).files.is_empty());
        let place = place();
        let config = NestConfig {
            args: vec!["--add-dir".into(), "/x".into()],
            ..NestConfig::default()
        };
        let widened = Widened::of(&place.nest, &config, &[], &[]);
        assert_eq!(widened.files.len(), 1);
    }

    #[test]
    fn each_key_that_opens_files_is_named() {
        for key in OPEN_FILES {
            let mut parts: Vec<&str> = key.trim_start_matches('/').split('/').collect();
            let mut settings = serde_json::json!(["x"]);
            while let Some(part) = parts.pop() {
                settings = serde_json::json!({ part: settings });
            }
            let widened = place().project(&settings.to_string());
            assert_eq!(widened.files.len(), 1, "{key}");
            assert!(widened.files[0].ends_with(&dotted(key)), "{widened:?}");
            assert!(widened.network.is_empty(), "{key}");
        }
    }

    #[test]
    fn each_key_that_opens_the_network_is_named() {
        for key in OPEN_NETWORK {
            let name = key.rsplit('/').next().unwrap();
            let settings = serde_json::json!({ "sandbox": { "network": { name: true } } });
            let widened = place().project(&settings.to_string());
            assert_eq!(widened.network.len(), 1, "{key}");
            assert!(widened.files.is_empty(), "{key}");
            assert!(widened.sockets.is_empty(), "{key}");
        }
    }

    #[test]
    fn each_key_that_opens_a_socket_is_named_apart_from_the_network() {
        for key in OPEN_SOCKETS {
            let name = key.rsplit('/').next().unwrap();
            let settings = serde_json::json!({ "sandbox": { "network": { name: ["x"] } } });
            let widened = place().project(&settings.to_string());
            assert_eq!(widened.sockets.len(), 1, "{key}");
            assert!(widened.sockets[0].ends_with(&dotted(key)), "{widened:?}");
            assert!(widened.files.is_empty() && widened.network.is_empty());
        }
    }

    #[test]
    fn a_rule_that_leaves_the_folder_widens_and_one_inside_does_not() {
        let widened = place().project(r#"{"permissions":{"allow":["Bash(ls)","Read(~/**)"]}}"#);
        assert_eq!(widened.files.len(), 1);
        let inside = place().project(r#"{"permissions":{"allow":["Bash(ls)","Read(src/**)"]}}"#);
        assert_eq!(inside, Widened::default());
    }

    #[test]
    fn sites_count_in_the_profile_and_not_in_the_project() {
        for text in [
            r#"{"sandbox":{"network":{"allowedDomains":["example.com"]}}}"#,
            r#"{"permissions":{"allow":["WebFetch(domain:example.com)"]}}"#,
        ] {
            assert_eq!(place().project(text), Widened::default());
            assert_eq!(place().profile(text).network.len(), 1, "{text}");
        }
    }

    #[test]
    fn what_is_empty_or_off_opens_nothing() {
        let text = r#"{"sandbox":{"enabled":true,"excludedCommands":[],
            "network":{"allowAllUnixSockets":false,"httpProxyPort":null}}}"#;
        assert_eq!(place().project(text), Widened::default());
    }

    #[test]
    fn settings_that_cannot_be_read_are_not_taken_for_closed() {
        assert_eq!(place().project("{ not json").files.len(), 1);
        let place = place();
        fs::create_dir_all(place.nest.root().join(".claude/settings.json")).unwrap();
        assert_eq!(place.widened(&[]).files.len(), 1);
    }

    #[test]
    fn a_folder_below_reads_those_above_it_up_to_the_root() {
        let place = place();
        let text = r#"{"sandbox":{"excludedCommands":["x"]}}"#;
        place.write(place.nest.root().join(".claude/settings.local.json"), text);
        let below = place.nest.root().join("a/b");
        let project = of_project(&place.nest, &below);
        let widened = Widened::of(&place.nest, &NestConfig::default(), &project, &[]);
        assert_eq!(widened.files.len(), 1);
    }
}
