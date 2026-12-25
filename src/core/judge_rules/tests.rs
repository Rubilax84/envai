use std::fs;

use super::*;
use crate::core::copies::Order;
use crate::core::registry::Record;

const CLAUDE: AgentKind = AgentKind::Claude;
const CODEX: AgentKind = AgentKind::Codex;

/// A home with folders in it, and the list of profiles for them.
struct Here {
    _dir: tempfile::TempDir,
    paths: Paths,
    registry: Registry,
    terminal: Vec<(AgentKind, PathBuf)>,
}

impl Here {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().canonicalize().unwrap().join("home");
        for folder in ["client", "oss", ".claude", ".codex", ".gemini"] {
            fs::create_dir_all(home.join(folder)).unwrap();
        }
        Self {
            paths: Paths::new(&home, None),
            registry: Registry::default(),
            terminal: Vec::new(),
            _dir: dir,
        }
    }

    fn at(&self, path: &str) -> PathBuf {
        self.paths.home.join(path)
    }

    /// The profile `name` of `agent`, made in the home folder, whose files
    /// only `judge` may be sent.
    fn profile(&mut self, agent: AgentKind, name: &str, judge: &str) -> PathBuf {
        let home = self.at(name);
        fs::create_dir_all(&home).unwrap();
        let mut record = Record {
            agent,
            ..Record::default()
        };
        record.config.judge = Only::typed(judge).unwrap();
        self.registry.profiles.insert(home.clone(), record);
        self.registry.names.insert(home.clone(), name.into());
        home
    }

    fn uses(&mut self, agent: AgentKind, folder: &str, home: &Path) {
        let folder = self.at(folder);
        let folders = self.registry.folders_of_mut(agent);
        folders.insert(folder, home.into());
    }

    fn named(&self, agent: AgentKind) -> Option<PathBuf> {
        let mut named = self.terminal.iter();
        named.find(|it| it.0 == agent).map(|it| it.1.clone())
    }

    fn with<T>(&self, asked: impl FnOnce(&JudgeRules) -> T) -> T {
        let terminal = |agent| self.named(agent);
        asked(&JudgeRules::of(&self.registry, &self.paths, &terminal).unwrap())
    }

    /// For a start of `agent` with `profile` in `folder`, which reads `files`.
    fn start(&self, agent: AgentKind, profile: &Path, folder: &str, files: &[&str]) -> Allowed {
        self.start_with(agent, profile, folder, &[], files)
    }

    fn start_with(
        &self,
        agent: AgentKind,
        profile: &Path,
        folder: &str,
        projects: &[PathBuf],
        files: &[&str],
    ) -> Allowed {
        let files: Vec<PathBuf> = files.iter().map(|file| self.at(file)).collect();
        let reader = Reader { agent, profile };
        self.with(|rules| rules.at_start(reader, &self.at(folder), projects, &files))
    }
}

fn why(allowed: Allowed) -> String {
    match allowed {
        Allowed::Nobody(why) | Allowed::Agent(_, Err(why)) => why,
        other => panic!("somebody may be sent them: {other:?}"),
    }
}

#[test]
fn a_list_where_no_profile_says_anything_has_no_rules() {
    let mut here = Here::new();
    here.profile(CLAUDE, "plain", "unset");
    let terminal = |_| None;
    assert!(JudgeRules::of(&here.registry, &here.paths, &terminal).is_none());
}

#[test]
fn the_folder_s_word_holds_for_every_agent_and_no_other_folder() {
    let mut here = Here::new();
    let own = here.profile(CLAUDE, "own", "local");
    let plain = here.profile(CLAUDE, "plain", "unset");
    here.uses(CLAUDE, "client", &own);
    here.uses(CLAUDE, "oss", &plain);
    let usual = [
        (CLAUDE, own.clone()),
        (CODEX, here.at(".codex")),
        (AgentKind::Antigravity, here.at(".gemini/antigravity-cli")),
        // Another profile named for the start does not lift it.
        (CLAUDE, plain.clone()),
    ];
    for (agent, profile) in &usual {
        let said = here.start(*agent, profile, "client/sub", &["client/AGENTS.md"]);
        assert_eq!(said, Allowed::Local, "{agent:?} with {profile:?}");
    }
    for (agent, profile) in [(CLAUDE, &plain), (CODEX, &here.at(".codex"))] {
        let files = ["oss/AGENTS.md", "plain/CLAUDE.md", ".codex/AGENTS.md"];
        assert_eq!(here.start(agent, profile, "oss", &files), Allowed::Anybody);
    }
    // The one started brings its own along.
    assert_eq!(here.start(CLAUDE, &own, "oss", &[]), Allowed::Local);
    // Nobody's folder, with no default.
    assert_eq!(here.start(CODEX, &plain, "", &[]), Allowed::Anybody);
}

#[test]
fn the_folder_s_word_is_that_of_a_profile_inside_it_too() {
    let mut here = Here::new();
    let mut record = Record::default();
    record.config.judge = Only::typed("off").unwrap();
    here.registry.nests.insert(here.at("client"), record);
    let codex = here.at(".codex");
    let said = why(here.start(CODEX, &codex, "client", &[]));
    assert_eq!(
        said,
        "the profile client lets nobody be sent the files here"
    );
}

#[test]
fn the_narrowest_word_on_all_the_files_holds() {
    let mut here = Here::new();
    let local = here.profile(CLAUDE, "own", "local");
    let off = here.profile(CLAUDE, "shut", "off");
    let codex = here.profile(CLAUDE, "other", "codex");
    let plain = here.profile(CLAUDE, "plain", "unset");
    here.uses(CLAUDE, "client", &local);
    here.uses(CLAUDE, "shut-dir", &off);
    here.uses(CLAUDE, "other-dir", &codex);
    here.uses(CLAUDE, "oss", &plain);
    let start = |projects: &[PathBuf], files: &[&str]| {
        here.start_with(CLAUDE, &plain, "oss", projects, files)
    };
    assert_eq!(start(&[], &["oss/a.md"]), Allowed::Anybody);
    assert_eq!(start(&[], &["oss/a.md", "client/b/c.md"]), Allowed::Local);
    // A project named, though what it reads there is a link to elsewhere.
    assert_eq!(start(&[here.at("client")], &["oss/a.md"]), Allowed::Local);
    let two = why(start(&[], &["client/b.md", "other-dir/c.md"]));
    assert!(
        two.contains("other lets only codex") && two.contains("own only local"),
        "{two}"
    );
    let shut = why(start(&[], &["client/b.md", "shut-dir/c.md"]));
    assert!(shut.contains("shut lets nobody"), "{shut}");
    // What lies in another profile goes by that one's word.
    assert_eq!(start(&[], &["own/skills/a.md"]), Allowed::Local);
}

#[test]
fn a_project_named_by_a_link_is_the_folder_it_leads_to() {
    let mut here = Here::new();
    let own = here.profile(CLAUDE, "own", "local");
    here.uses(CLAUDE, "client", &own);
    let link = here.at("link");
    std::os::unix::fs::symlink(here.at("client"), &link).unwrap();
    let codex = here.at(".codex");
    let said = here.start_with(CODEX, &codex, "oss", &[link], &[]);
    assert_eq!(said, Allowed::Local);
    assert_eq!(here.start(CODEX, &codex, "link", &[]), Allowed::Local);
}

#[test]
fn what_an_agent_reads_of_its_own_profile_brings_no_other_folder_s_word() {
    let mut here = Here::new();
    let own = here.profile(CLAUDE, "own", "local");
    let plain = here.profile(CLAUDE, "plain", "unset");
    let work = here.profile(CODEX, ".codex-work", "unset");
    here.uses(CLAUDE, "client", &own);
    here.uses(CLAUDE, "oss", &plain);
    here.uses(CODEX, "client", &work);
    let files = [".codex-work/AGENTS.md"];
    assert_eq!(here.start(CODEX, &work, "oss", &files), Allowed::Anybody);
    // Read by another, it goes by the folder it is for.
    assert_eq!(here.start(CLAUDE, &plain, "oss", &files), Allowed::Local);
}

#[test]
fn a_profile_inside_another_s_place_has_the_word_on_its_own_files() {
    let mut here = Here::new();
    here.profile(CLAUDE, "outer", "off");
    let inner = here.profile(CLAUDE, "outer/inner", "local");
    let plain = here.profile(CLAUDE, "plain", "unset");
    let start = |file: &str| here.start(CLAUDE, &plain, "oss", &[file]);
    assert_eq!(start("outer/inner/CLAUDE.md"), Allowed::Local);
    assert!(why(start("outer/CLAUDE.md")).contains("outer lets nobody"));
    assert!(inner.exists());
}

#[test]
fn the_default_s_word_is_for_what_no_folder_and_no_profile_has() {
    let mut here = Here::new();
    let own = here.profile(CLAUDE, "own", "local");
    let plain = here.profile(CLAUDE, "plain", "unset");
    here.registry.default = Some(own);
    here.uses(CLAUDE, "oss", &plain);
    let start = |folder: &str, files: &[&str]| here.start(CLAUDE, &plain, folder, files);
    assert_eq!(start("client", &[]), Allowed::Local);
    // A profile's own files are no folder's.
    let files = ["plain/CLAUDE.md", "oss/CLAUDE.md"];
    assert_eq!(start("oss", &files), Allowed::Anybody);
    assert_eq!(start("oss", &["CLAUDE.md"]), Allowed::Local);
}

#[test]
fn the_profile_the_terminal_names_is_asked_too() {
    let mut here = Here::new();
    let own = here.profile(CLAUDE, "own", "local");
    here.terminal = vec![(CLAUDE, own)];
    let codex = here.at(".codex");
    assert_eq!(here.start(CODEX, &codex, "oss", &[]), Allowed::Local);
}

#[test]
fn an_agent_named_has_the_login_of_the_folder_or_is_not_asked() {
    let mut here = Here::new();
    let own = here.profile(CLAUDE, "own", "codex");
    here.uses(CLAUDE, "client", &own);
    let start = |here: &Here| here.start(CLAUDE, &own, "client", &[]);
    // Its usual one, which nobody said is this folder's.
    let none = why(start(&here));
    assert_eq!(
        none,
        "Codex has no profile for ~/client: give it one with envai use"
    );
    let work = here.profile(CODEX, ".codex-work", "unset");
    let home = here.profile(CODEX, ".codex-home", "unset");
    let codex = |home: &Path| Allowed::Agent(CODEX, Ok(home.into()));
    // The terminal's goes before a default, and what is said before both.
    *here.registry.default_of_mut(CODEX) = Some(work.clone());
    assert_eq!(start(&here), codex(&work));
    here.terminal = vec![(CODEX, home.clone())];
    assert_eq!(start(&here), codex(&home));
    // It is for the folder it starts in alone.
    let plain = here.profile(CLAUDE, "plain", "unset");
    here.uses(CLAUDE, "oss", &plain);
    let elsewhere = here.start(CLAUDE, &plain, "oss", &["client/a.md"]);
    assert_eq!(elsewhere, codex(&work));
    here.uses(CODEX, "client", &work);
    assert_eq!(start(&here), codex(&work));
    // Codex itself: with that one, and with another.
    assert_eq!(here.start(CODEX, &work, "client", &[]), codex(&work));
    let two = why(here.start(CODEX, &home, "client", &[]));
    assert!(two.contains("two profiles"), "{two}");
}

#[test]
fn an_agent_that_starts_where_none_is_said_judges_with_its_own() {
    let mut here = Here::new();
    let own = here.profile(CLAUDE, "own", "codex");
    here.uses(CLAUDE, "client", &own);
    let usual = here.at(".codex");
    let said = here.start(CODEX, &usual, "client", &[]);
    assert_eq!(said, Allowed::Agent(CODEX, Ok(usual)));
}

#[test]
fn claude_named_has_the_folder_s_and_antigravity_the_one_it_can_have() {
    let mut here = Here::new();
    let own = here.profile(CLAUDE, "own", "claude");
    let agy = here.profile(CLAUDE, "agy", "antigravity");
    here.uses(CLAUDE, "client", &own);
    here.uses(CLAUDE, "oss", &agy);
    let codex = here.at(".codex");
    let said = here.start(CODEX, &codex, "client", &[]);
    assert_eq!(said, Allowed::Agent(CLAUDE, Ok(own)));
    let usual = AgentKind::Antigravity.agent().usual_profile(&here.at(""));
    let said = here.start(CODEX, &codex, "oss", &[]);
    assert_eq!(said, Allowed::Agent(AgentKind::Antigravity, Ok(usual)));
}

#[test]
fn a_copy_goes_by_the_word_of_its_project() {
    let mut here = Here::new();
    let own = here.profile(CLAUDE, "own", "local");
    here.uses(CLAUDE, "client", &own);
    let git = |args: &[&str]| {
        let run = std::process::Command::new("git")
            .args(["-c", "user.name=a", "-c", "user.email=a@example.com"])
            .args(args)
            .current_dir(here.at("client"))
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", here.at(""))
            .output();
        assert!(run.unwrap().status.success(), "{args:?}");
    };
    git(&["init", "-q"]);
    fs::write(here.at("client/a.md"), "a\n").unwrap();
    git(&["add", "."]);
    git(&["commit", "-qm", "a"]);
    let env = [
        ("PATH".into(), "/usr/bin:/bin".into()),
        ("HOME".into(), here.at("").into_os_string()),
    ];
    let order = Order {
        project: here.at("client"),
        inside: PathBuf::new(),
        agent: CODEX,
        profile: "codex".into(),
        sealed: false,
    };
    let (copy, _) = Copies::of(&here.paths, env).make(order).unwrap();
    let codex = here.at(".codex");
    let reader = Reader {
        agent: CODEX,
        profile: &codex,
    };
    let start =
        |cwd: &Path, files: &[PathBuf]| here.with(|rules| rules.at_start(reader, cwd, &[], files));
    assert_eq!(start(&copy.work, &[]), Allowed::Local);
    let inside = [copy.work.join("a.md")];
    assert_eq!(start(&here.at("oss"), &inside), Allowed::Local, "by a file");
    // One envai knows nothing of could be of any project.
    let stray = here.paths.copies_dir.join("stray");
    fs::create_dir_all(&stray).unwrap();
    let said = why(start(&stray, &[]));
    assert!(
        said.contains("which project the copy stray is of"),
        "{said}"
    );
    assert_eq!(start(&here.paths.copies_dir, &[]), Allowed::Anybody);
}

#[test]
fn a_profile_of_an_agent_without_settings_has_the_words_of_its_folders() {
    let mut here = Here::new();
    let own = here.profile(CLAUDE, "own", "codex");
    let work = here.profile(CODEX, ".codex-work", "unset");
    let words = |here: &Here, agent, profile: &Path| {
        let reader = Reader { agent, profile };
        here.with(|rules| rules.settled(&rules.words_for(reader), reader, None))
    };
    assert_eq!(words(&here, CODEX, &work), Allowed::Anybody);
    here.uses(CLAUDE, "client", &own);
    // Its own profile, whose Codex nobody named.
    assert!(why(words(&here, CLAUDE, &own)).contains("no profile for ~/client"));
    here.uses(CODEX, "client", &work);
    let codex = Allowed::Agent(CODEX, Ok(work.clone()));
    assert_eq!(words(&here, CODEX, &work), codex);
    assert_eq!(words(&here, CLAUDE, &own), codex);
    // A default is for what lies outside the folders.
    here.registry.default = Some(own.clone());
    let none = why(words(&here, CLAUDE, &own));
    assert!(none.contains("no default profile"), "{none}");
    let unknown = here.at("nowhere");
    assert_eq!(words(&here, CODEX, &unknown), Allowed::Anybody);
}

#[test]
fn a_claude_no_folder_uses_has_no_login_to_name() {
    let mut here = Here::new();
    let own = here.profile(CLAUDE, "own", "codex");
    let reader = Reader {
        agent: CLAUDE,
        profile: &own,
    };
    let said = here.with(|rules| rules.settled(&rules.words_for(reader), reader, None));
    assert_eq!(why(said), "no folder says which profile Codex has there");
}
