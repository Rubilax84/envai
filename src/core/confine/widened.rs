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

/// Opens whole folders to Claude's own tools and to its commands.
const DIRECTORIES: &str = "/permissions/additionalDirectories";
/// Keys that open files, or let a command out of the sandbox.
const OPEN_FILES: [&str; 4] = [
    DIRECTORIES,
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
        let settings = Said { file, settings };
        let named = |key: &str| settings.named(key);
        self.files.extend(OPEN_FILES.into_iter().filter_map(named));
        self.files.extend(settings.allowed(opens_elsewhere));
        self.network
            .extend(OPEN_NETWORK.into_iter().filter_map(named));
        self.sockets
            .extend(OPEN_SOCKETS.into_iter().filter_map(named));
        if of_profile {
            self.network.extend(named(SITES));
            self.network.extend(settings.allowed(reaches_out));
        }
    }
}

/// What opens other folders to Claude's own tools, where it starts with no
/// command to run and with the settings `files`, each in words: those files,
/// and what the person set for its profile, if envai started it with one.
pub fn open_to_tools(files: &[PathBuf], config: Option<&NestConfig>) -> Vec<String> {
    let mut open = Vec::new();
    for file in files {
        match settings_files::read(file) {
            Read::Nothing => {}
            Read::Unreadable => open.push(unreadable(file)),
            Read::Settings(settings) => {
                let settings = Said { file, settings };
                open.extend(settings.named(DIRECTORIES));
                open.extend(settings.allowed(opens_elsewhere));
            }
        }
    }
    let Some(config) = config else {
        return open;
    };
    let mut args = config.args.iter().map(|arg| arg.as_bytes());
    if args.any(|arg| is_flag(arg, ADD_DIR)) {
        open.push(format!(
            "{ADD_DIR} in the profile's args opens more folders"
        ));
    }
    // Those a confined Claude is given; without walls they are not used.
    if config.confine {
        let set = |name: &str, dir: &PathBuf| format!("{name} opens {}", dir.display());
        open.extend(config.base.iter().map(|dir| set("base", dir)));
        open.extend(config.allow_read.iter().map(|dir| set("allow-read", dir)));
        open.extend(config.allow_edit.iter().map(|dir| set("allow-edit", dir)));
        let recall = config.gives_earlier();
        open.extend(recall.then(|| "allow-recall opens the earlier sessions".to_owned()));
    }
    open
}

/// A settings file and what it says.
struct Said<'a> {
    file: &'a Path,
    settings: Value,
}

impl Said<'_> {
    /// That it sets `key`, if it does.
    fn named(&self, key: &str) -> Option<String> {
        let is_set = self.settings.pointer(key).is_some_and(is_said);
        is_set.then(|| format!("{} sets {}", self.file.display(), dotted(key)))
    }

    /// The first rule it allows that `opens`.
    fn allowed(&self, opens: fn(&str) -> bool) -> Option<String> {
        let rules = self.settings.pointer("/permissions/allow");
        let mut rules = rules.and_then(Value::as_array).into_iter().flatten();
        let rule = rules.find_map(|rule| rule.as_str().filter(|rule| opens(rule)))?;
        Some(format!("{} allows {rule}", self.file.display()))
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

    #[test]
    fn what_opens_folders_to_tools_is_named_and_what_opens_them_to_commands_is_not() {
        let place = place();
        let open = |text: &str| {
            place.write(place.nest.root().join("s.json"), text);
            open_to_tools(&[place.nest.root().join("s.json")], None)
        };
        let sets = open(r#"{"permissions":{"additionalDirectories":["/x"]}}"#);
        assert!(sets[0].ends_with("s.json sets permissions.additionalDirectories"));
        let both =
            open(r#"{"permissions":{"additionalDirectories":["/x"],"allow":["Read(~/a)"]}}"#);
        assert!(
            both.len() == 2 && both[1].ends_with("s.json allows Read(~/a)"),
            "{both:?}"
        );
        assert!(open("{ not json")[0].ends_with("cannot be read as settings"));
        for text in [
            "",
            r#"{"permissions":{"additionalDirectories":[],"allow":["Read(src/**)","Bash(ls)"]}}"#,
            r#"{"sandbox":{"filesystem":{"allowRead":["/"]},"excludedCommands":["x"]}}"#,
        ] {
            assert!(open(text).is_empty(), "{text}");
        }
        assert!(open_to_tools(&[place.nest.root().join("none.json")], None).is_empty());
    }

    #[test]
    fn what_the_person_gave_a_confined_profile_is_open_to_tools() {
        let given = NestConfig {
            confine: true,
            base: Some("/b".into()),
            allow_read: vec!["/r".into()],
            allow_edit: vec!["/e".into()],
            allow_recall: true,
            args: vec!["--add-dir=/x".into()],
            ..NestConfig::default()
        };
        let open = open_to_tools(&[], Some(&given)).join("\n");
        for said in ["--add-dir in", "base opens /b", "allow-read opens /r"] {
            assert!(open.contains(said), "{open}");
        }
        assert!(
            open.contains("allow-edit opens /e") && open.contains("allow-recall"),
            "{open}"
        );
        let apart = NestConfig {
            confine: false,
            ..given
        };
        assert_eq!(
            open_to_tools(&[], Some(&apart)).len(),
            1,
            "without walls none is used"
        );
        assert!(open_to_tools(&[], Some(&NestConfig::default())).is_empty());
    }
}
