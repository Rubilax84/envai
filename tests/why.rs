mod support;

use std::path::{Path, PathBuf};

use envai::core::config::NestConfig;
use envai::core::confine::passing;
use envai::core::nest::Nest;
use envai::core::recall::earlier::place;
use envai::core::why::{Answer, Reason, covers, explain};
use support::*;

const PATTERNS: [(&str, &str, bool); 15] = [
    ("/a/b", "/a/b", true),
    ("/a/b", "/a/b/c/d", true),
    ("/a/b", "/a/bc", false),
    ("/a/b", "/a", false),
    ("/a/b*", "/a/bc/d", true),
    ("/a/b*", "/a/b", true),
    ("/a/b*", "/a/cb", false),
    ("/a/*/c", "/a/b/c", true),
    ("/a/*/c", "/a/c", false),
    ("/a/**/c", "/a/c", true),
    ("/a/**/c", "/a/x/y/c/d", true),
    ("/a/**/c", "/a/x/y/cd", false),
    ("/a/**/c/d", "/a/c/x/c/d", true),
    ("/a/**/c/**/d", "/a/c/d", true),
    ("/a/**", "/a", true),
];

#[test]
fn a_pattern_covers_what_is_inside_what_it_names() {
    for (pattern, path, expected) in PATTERNS {
        assert_eq!(
            covers(pattern, Path::new(path)),
            expected,
            "{pattern} {path}"
        );
    }
}

/// A profile of the list, confined, in `~/work/app`: it was given `~/api` to
/// edit, `~/docs` to read, and a base.
struct Session {
    world: World,
    nest: Nest,
    config: NestConfig,
}

impl Session {
    fn new() -> Self {
        let world = World::new();
        let home = world.paths.profiles_dir().join("work/home");
        let nest = Nest::on_profile(&world.root(), &home, &world.paths);
        let config = NestConfig {
            confine: true,
            base: Some(world.home.join("team")),
            allow_edit: vec![world.home.join("api")],
            allow_read: vec![world.home.join("docs")],
            ..Default::default()
        };
        Self {
            world,
            nest,
            config,
        }
    }

    fn of(&self, path: &Path) -> Answer {
        self.in_folder(path, self.nest.root())
    }

    fn in_folder(&self, path: &Path, cwd: &Path) -> Answer {
        explain(path, &self.nest, &self.config, &self.world.paths, cwd)
    }

    fn home(&self, path: &str) -> PathBuf {
        self.world.home.join(path)
    }
}

/// May the tools read and change it, may the commands.
fn rights(answer: &Answer) -> [bool; 4] {
    let verdicts = [
        &answer.tools_read,
        &answer.tools_change,
        &answer.commands_read,
        &answer.commands_change,
    ];
    verdicts.map(|verdict| verdict.may)
}

fn reasons(answer: Answer) -> [Reason; 4] {
    [
        answer.tools_read.why,
        answer.tools_change.why,
        answer.commands_read.why,
        answer.commands_change.why,
    ]
}

const ALL: [bool; 4] = [true; 4];
const NOTHING: [bool; 4] = [false; 4];
const ONLY_READ: [bool; 4] = [true, false, true, false];
const COMMANDS_READ: [bool; 4] = [false, false, true, false];
const NOT_BY_COMMANDS: [bool; 4] = [true, true, true, false];

#[test]
fn every_kind_of_place_has_its_answer_and_its_reason() {
    use Reason::*;
    let session = Session::new();
    let api = || AllowEdit(session.home("api"));
    let docs = || AllowRead(session.home("docs"));
    let far = || NotAmongFolders;
    for (path, may, why) in [
        ("work/app", ALL, [Here, Here, Here, Here]),
        ("work/app/src/a.rs", ALL, [Here, Here, Here, Here]),
        ("api/src", ALL, [api(), api(), api(), api()]),
        ("docs/a/b.md", ONLY_READ, [docs(), docs(), docs(), docs()]),
        ("team/skills", ONLY_READ, [Base, Base, Base, Base]),
        ("work/other", NOTHING, [far(), far(), Home, far()]),
        (".ssh/id", NOTHING, [far(), far(), Home, far()]),
        (".cargo/bin", COMMANDS_READ, [far(), far(), Builds, far()]),
        (".gitconfig", COMMANDS_READ, [far(), far(), Builds, far()]),
        (
            ".config/git/ignore",
            COMMANDS_READ,
            [far(), far(), Builds, far()],
        ),
        (
            ".cargo/credentials.toml",
            NOTHING,
            [far(), far(), Credentials, far()],
        ),
        (
            "work/app/.git/hooks/pre-commit",
            ONLY_READ,
            [Here, Started, Here, Started],
        ),
        (
            "api/lib/.git/config",
            ONLY_READ,
            [api(), Started, api(), Started],
        ),
        (
            "api/.git/modules/one/two/hooks",
            ONLY_READ,
            [api(), Started, api(), Started],
        ),
        (
            "work/app/.claude/settings.local.json",
            ONLY_READ,
            [Here, Started, Here, Started],
        ),
        (
            "api/lib/.mcp.json",
            ONLY_READ,
            [api(), Started, api(), Started],
        ),
        (
            "work/app/.claude/skills/one",
            NOT_BY_COMMANDS,
            [Here, Here, Here, Started],
        ),
        (
            "work/app/.vscode/tasks.json",
            NOT_BY_COMMANDS,
            [Here, Here, Here, Started],
        ),
        (
            "work/app/sub/.gitmodules",
            NOT_BY_COMMANDS,
            [Here, Here, Here, Started],
        ),
        ("api/.gitmodules", ALL, [api(), api(), api(), api()]),
        ("api/.git/info", ALL, [api(), api(), api(), api()]),
        (
            "work/app/lib/.envai/home/x",
            ONLY_READ,
            [Here, Profile, Here, Profile],
        ),
        (
            ".config/envai/profiles/work/home/x",
            NOTHING,
            [far(), far(), Home, Profile],
        ),
        (
            ".config/envai/profiles/work/settings/x",
            NOTHING,
            [far(), Profile, Home, Profile],
        ),
        (
            ".config/envai/profiles/work/home/.credentials.json",
            NOTHING,
            [Profile, far(), Profile, Profile],
        ),
    ] {
        let answer = session.of(&session.home(path));
        assert_eq!(rights(&answer), may, "{path}");
        assert_eq!(reasons(answer), why, "{path}");
    }
}

#[test]
fn outside_the_home_commands_read_all_but_the_places_of_other_sessions() {
    use Reason::*;
    let session = Session::new();
    let far = || NotAmongFolders;
    let own = passing(&session.nest);
    let others = own.with_file_name("envai-0000000");
    let temp = own.with_file_name("notes.txt");
    for (path, may, why) in [
        (
            Path::new("/etc/hosts"),
            COMMANDS_READ,
            [far(), far(), OutsideHome, far()],
        ),
        (&temp, COMMANDS_READ, [far(), far(), OutsideHome, far()]),
        (&others, NOTHING, [far(), far(), Shared, far()]),
        (
            &own,
            [false, false, true, true],
            [far(), far(), Passing, Passing],
        ),
    ] {
        let answer = session.of(path);
        assert_eq!(rights(&answer), may, "{path:?}");
        assert_eq!(reasons(answer), why, "{path:?}");
    }
}

/// A cache builds read is told as theirs, like a toolchain.
#[test]
fn a_cache_of_builds_is_told_as_builds() {
    let session = Session::new();
    let pip = session.world.paths.places.caches.join("pip/wheels");
    let answer = session.of(&pip);
    assert_eq!(rights(&answer), COMMANDS_READ);
    assert_eq!(answer.commands_read.why, Reason::Builds);
}

/// The profile of the folder itself lies inside what is open.
#[test]
fn a_login_of_the_folders_own_is_not_read() {
    let session = Session::new();
    let nest = session.world.nest();
    let may = |path: &str| {
        let path = nest.profile().join(path);
        let cwd = nest.root();
        let (config, paths) = (&session.config, &session.world.paths);
        explain(&path, &nest, config, paths, cwd)
    };
    let login = may(".credentials.json");
    assert_eq!(rights(&login), NOTHING);
    assert_eq!(login.tools_read.why, Reason::Profile);
    let notes = may("notes");
    assert_eq!(rights(&notes), ONLY_READ);
    assert_eq!(notes.tools_change.why, Reason::Profile);
}

/// Started deeper, Claude works there and its commands read the rest.
#[test]
fn a_session_deeper_in_the_folder_has_only_that_part_to_change() {
    let session = Session::new();
    let cwd = session.home("work/app/sub");
    let of = |path: &str| session.in_folder(&session.home(path), &cwd);
    assert_eq!(rights(&of("work/app/sub/a")), ALL);
    assert_eq!(rights(&of("work/app/a")), COMMANDS_READ);
    assert_eq!(of("work/app/a").commands_read.why, Reason::Here);
    let above = of("work/app/.gitmodules").commands_change;
    assert_eq!(above.why, Reason::NotAmongFolders);
    assert_eq!(of("work/app/sub/a").tools_read.why, Reason::Here);
}

/// The folders beside it stand for a folder that holds the session's.
#[test]
fn of_a_folder_above_the_one_beside_is_open_by_its_word() {
    let mut session = Session::new();
    session.config.allow_read = vec![session.home("work")];
    for dir in ["work/app", "work/lib"] {
        std::fs::create_dir_all(session.home(dir)).unwrap();
    }
    let answer = session.of(&session.home("work/lib/a"));
    assert_eq!(rights(&answer), ONLY_READ);
    let work = || Reason::AllowRead(session.home("work"));
    assert_eq!(reasons(answer), [work(), work(), work(), work()]);
    let own = session.of(&session.home("work/app/.git/config"));
    assert_eq!(own.commands_change.why, Reason::Started);
}

/// A name with signs in it is a name, though the rules write it otherwise.
#[test]
fn a_folder_with_signs_in_its_name_is_told_too() {
    let mut session = Session::new();
    session.config.allow_read = vec![session.home("docs [a] (2)")];
    let answer = session.of(&session.home("docs [a] (2)/x"));
    assert_eq!(rights(&answer), ONLY_READ);
}

#[test]
fn a_git_that_is_a_file_is_told_as_what_git_starts() {
    let session = Session::new();
    let file = session.world.write("work/app/.git", "gitdir: elsewhere");
    let answer = session.of(&file);
    assert_eq!(rights(&answer), ONLY_READ);
    assert_eq!(answer.tools_change.why, Reason::Started);
    assert_eq!(answer.commands_change.why, Reason::Started);
}

/// Its commands read the profile's GitHub login, and nothing changes it.
#[test]
fn the_profiles_github_login_is_named() {
    use Reason::*;
    let session = Session::new();
    let gh = envai::core::github::dir(&session.nest);
    std::fs::create_dir_all(&gh).unwrap();
    let file = gh.join("hosts.yml");
    assert_eq!(rights(&session.of(&file)), NOTHING, "no login yet");
    std::fs::write(&file, "user: octo\n").unwrap();
    let answer = session.of(&file);
    assert_eq!(rights(&answer), COMMANDS_READ);
    assert_eq!(reasons(answer)[2..], [GitHub, GitHub]);
}

#[test]
fn the_copies_of_earlier_sessions_are_read_only_where_they_were_given() {
    let mut session = Session::new();
    let place = place(
        &session.world.paths,
        session.nest.root(),
        &session.nest.profile(),
    );
    let copy = place.join("1a2b3c4d.md");
    let may = |session: &Session| {
        let of = session.of(&copy);
        [
            of.tools_read,
            of.tools_change,
            of.commands_read,
            of.commands_change,
        ]
        .map(|verdict| verdict.may)
    };
    assert_eq!(may(&session), NOTHING);
    session.config.allow_recall = true;
    assert_eq!(may(&session), ONLY_READ);
    assert_eq!(session.of(&copy).tools_read.why, Reason::Earlier);
    let beside = place.with_file_name("another").join("1a2b3c4d.md");
    assert!(!session.of(&beside).tools_read.may);
    assert!(!session.of(&beside).commands_read.may);
}
