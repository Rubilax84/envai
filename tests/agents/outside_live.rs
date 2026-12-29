//! The agents envai only starts, at work: told from what their processes
//! hold, never from what they write.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::os::unix::fs::symlink;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use envai::core::agent::Outside;
use envai::core::antigravity::Antigravity;
use envai::core::codex::Codex;
use envai::core::outside_live::{
    Opened, Processes, Running, Watched, lasted, live, opened, running, servers,
};
use envai::core::sessions::Session;

#[test]
fn ps_names_the_codexes_somebody_works_in() {
    let said = "\
  101       05:00 codex
  102    01:00:00 /opt/homebrew/bin/codex resume --last
  103  2-00:00:01 /x/vendor/codex/codex exec fix the login page
  104       00:09 /x/packages/bin/codex app-server --listen unix:///s
  105       00:09 codex mcp-server
  106       00:09 codex login --with-api-key
  107       00:09 codex logout
  108       00:09 node /x/@openai/codex/bin/codex.js
  109       00:09 /bin/zsh
  110       00:09 /x/codex-helper
  113       00:09 /Users/x/Application Support/bin/codex resume --last
  114       00:09 vim /tmp/codex
  115       00:09 /x/codex-helper --path /y/codex
  116       00:09 /x/My Tools/codex mcp-server
  117       00:09 /x/My Tools/codex
  118       00:09 sh -c bin/codex
  bad       00:09 codex
  111        soon codex
  112       00:09
";
    let told = |number, lasted| Running { number, lasted };
    assert_eq!(
        running(said, &Codex.watched()),
        [
            told(101, 300),
            told(102, 3600),
            told(103, 172_801),
            told(113, 9),
            told(117, 9)
        ],
        "the daemon, servers, sign-ins and other programs are nobody at work"
    );
    assert_eq!(servers(said, &Codex.watched()), [104]);
}

#[test]
fn how_long_a_process_ran_is_read_in_every_shape_ps_writes() {
    assert_eq!(lasted("00:05"), Some(5));
    assert_eq!(lasted("12:34"), Some(754));
    assert_eq!(lasted("01:02:03"), Some(3723));
    assert_eq!(lasted("3-01:02:03"), Some(3 * 86_400 + 3723));
    for strange in ["", "5", "1:2:3:4", "x:05", "a-01:02:03", "1-", "01:-2"] {
        assert_eq!(lasted(strange), None, "{strange:?}");
    }
}

#[test]
fn lsof_names_where_each_process_works_and_what_it_holds() {
    let said = "n/before/any/process\np7\nfcwd\nn/w/app\nftxt\nn/bin/codex\nf3\nn/h/.codex-work/state_5.sqlite\nt\n\néé\np8\nf4\nn/h/.codex/logs_2.sqlite\n";
    let told = opened(said);
    let seven = Opened {
        folder: Some("/w/app".into()),
        files: vec!["/bin/codex".into(), "/h/.codex-work/state_5.sqlite".into()],
    };
    let eight = Opened {
        folder: None,
        files: vec!["/h/.codex/logs_2.sqlite".into()],
    };
    assert_eq!(told, BTreeMap::from([(7, seven), (8, eight)]));
}

/// What a fake system says, and whether `ps`, of which agent, and `lsof` were
/// asked at all.
struct Fake {
    running: Vec<Running>,
    opened: BTreeMap<u32, Opened>,
    listed: Cell<Option<Watched>>,
    asked: Cell<bool>,
    servers: Vec<u32>,
}

impl Fake {
    fn new(running: &[(u32, u64)], opened: &[(u32, Option<&str>, &[&str])]) -> Self {
        let running = running
            .iter()
            .map(|(number, lasted)| Running {
                number: *number,
                lasted: *lasted,
            })
            .collect();
        let opened = opened
            .iter()
            .map(|(number, folder, files)| {
                let files = files.iter().map(PathBuf::from).collect();
                (
                    *number,
                    Opened {
                        folder: folder.map(PathBuf::from),
                        files,
                    },
                )
            })
            .collect();
        Self {
            running,
            opened,
            listed: Cell::new(None),
            asked: Cell::new(false),
            servers: Vec::new(),
        }
    }
}

impl Processes for Fake {
    fn running(&self, watched: &Watched) -> Vec<Running> {
        self.listed.set(Some(*watched));
        self.running.clone()
    }

    fn servers(&self, _: &Watched) -> Vec<u32> {
        self.servers.clone()
    }

    fn opened(&self, numbers: &[u32]) -> BTreeMap<u32, Opened> {
        self.asked.set(true);
        let mut opened = self.opened.clone();
        opened.retain(|number, _| numbers.contains(number));
        opened
    }
}

const NOW: u64 = 10_000_000;

fn at() -> SystemTime {
    UNIX_EPOCH + Duration::from_millis(NOW)
}

fn homes(paths: &[&str]) -> Vec<PathBuf> {
    paths.iter().map(PathBuf::from).collect()
}

fn folders(sessions: &[Session]) -> Vec<String> {
    sessions
        .iter()
        .map(|s| s.folder.display().to_string())
        .collect()
}

#[test]
fn a_codex_is_told_in_the_profile_whose_files_it_holds() {
    let fake = Fake::new(
        &[(1, 60), (2, 5)],
        &[
            (
                1,
                Some("/w/shop"),
                &["/bin/codex", "/h/.codex-work/state_5.sqlite"],
            ),
            (2, Some("/w/blog"), &["/h/.codex/state_5.sqlite"]),
        ],
    );
    let live = live(
        &homes(&["/h/.codex", "/h/.codex-work"]),
        &Codex.watched(),
        &fake,
        at(),
    );
    let work = &live[&PathBuf::from("/h/.codex-work")];
    assert_eq!(
        work,
        &[Session {
            id: String::new(),
            folder: "/w/shop".into(),
            since: NOW - 60_000,
            status: None,
            from: None,
            version: None,
            restarts_into: None,
        }]
    );
    assert_eq!(folders(&live[&PathBuf::from("/h/.codex")]), ["/w/blog"]);
}

#[test]
fn a_profile_whose_name_begins_like_another_s_is_not_mistaken_for_it() {
    let fake = Fake::new(
        &[(1, 1)],
        &[(1, Some("/w"), &["/h/.codex-work/state_5.sqlite"])],
    );
    let live = live(&homes(&["/h/.codex"]), &Codex.watched(), &fake, at());
    assert!(live.is_empty(), "{live:?}");
}

#[test]
fn a_profile_inside_another_s_folder_is_told_by_the_deepest() {
    let inner = "/h/.codex/inner";
    let fake = Fake::new(
        &[(1, 1), (2, 1)],
        &[
            (1, Some("/w/a"), &["/h/.codex/inner/state_5.sqlite"]),
            (2, Some("/w/b"), &["/h/.codex/state_5.sqlite"]),
        ],
    );
    for order in [["/h/.codex", inner], [inner, "/h/.codex"]] {
        let live = live(&homes(&order), &Codex.watched(), &fake, at());
        assert_eq!(folders(&live[&PathBuf::from(inner)]), ["/w/a"], "{order:?}");
        assert_eq!(
            folders(&live[&PathBuf::from("/h/.codex")]),
            ["/w/b"],
            "{order:?}"
        );
    }
}

#[test]
fn a_profile_reached_through_a_link_is_known_by_its_real_folder() {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().canonicalize().unwrap().join("real");
    std::fs::create_dir(&real).unwrap();
    let link = dir.path().join("link");
    symlink(&real, &link).unwrap();
    let held = real.join("state_5.sqlite");
    let held = held.to_str().unwrap();
    let fake = Fake::new(&[(1, 1)], &[(1, Some("/w"), &[held])]);
    let live = live(std::slice::from_ref(&link), &Codex.watched(), &fake, at());
    assert_eq!(
        folders(&live[&link]),
        ["/w"],
        "told by the name it was given"
    );
}

#[test]
fn a_codex_holding_nothing_of_a_profile_or_nowhere_to_work_is_not_told() {
    let fake = Fake::new(
        &[(1, 1), (2, 1), (3, 1)],
        &[
            (1, Some("/w"), &["/elsewhere/state_5.sqlite"]),
            (2, None, &["/h/.codex/state_5.sqlite"]),
        ],
    );
    let live = live(&homes(&["/h/.codex"]), &Codex.watched(), &fake, at());
    assert!(live.is_empty(), "3 is gone before lsof looked: {live:?}");
}

#[test]
fn the_sessions_of_a_profile_are_in_the_order_they_began() {
    let fake = Fake::new(
        &[(1, 5), (2, 500), (3, 50)],
        &[
            (1, Some("/w/new"), &["/h/.codex/a"]),
            (2, Some("/w/old"), &["/h/.codex/a"]),
            (3, Some("/w/mid"), &["/h/.codex/a"]),
        ],
    );
    let live = live(&homes(&["/h/.codex"]), &Codex.watched(), &fake, at());
    assert_eq!(
        folders(&live[&PathBuf::from("/h/.codex")]),
        ["/w/old", "/w/mid", "/w/new"]
    );
}

#[test]
fn a_session_older_than_the_clock_began_with_the_clock() {
    let sessions_at = |fake: &Fake, now| {
        live(&homes(&["/h/.codex"]), &Codex.watched(), fake, now)[&PathBuf::from("/h/.codex")]
            .clone()
    };
    let ancient = Fake::new(&[(1, u64::MAX)], &[(1, Some("/w"), &["/h/.codex/a"])]);
    assert_eq!(sessions_at(&ancient, at())[0].since, 0);
    let fresh = Fake::new(&[(1, 0)], &[(1, Some("/w"), &["/h/.codex/a"])]);
    let before = UNIX_EPOCH - Duration::from_secs(1);
    assert_eq!(
        sessions_at(&fresh, before)[0].since,
        0,
        "a clock set before 1970"
    );
}

#[test]
fn the_system_is_asked_only_when_there_is_a_profile_and_a_codex() {
    let none_running = Fake::new(&[], &[]);
    assert!(
        live(
            &homes(&["/h/.codex"]),
            &Codex.watched(),
            &none_running,
            at()
        )
        .is_empty()
    );
    assert_eq!(none_running.listed.get(), Some(Codex.watched()));
    assert!(!none_running.asked.get(), "no Codex runs");
    let running = Fake::new(&[(1, 1)], &[(1, Some("/w"), &["/h/.codex/a"])]);
    assert!(live(&[], &Codex.watched(), &running, at()).is_empty());
    assert_eq!(running.listed.get(), None, "no Codex profile: not even ps");
    assert!(!running.asked.get(), "no Codex profile");
    assert!(!live(&homes(&["/h/.codex"]), &Codex.watched(), &running, at()).is_empty());
    assert!(running.asked.get());
}

#[test]
fn which_thread_a_codex_is_goes_unsaid_where_a_claude_s_is_said() {
    let session = |id: &str| Session {
        id: id.into(),
        folder: "/w".into(),
        since: 1,
        status: None,
        from: None,
        version: None,
        restarts_into: None,
    };
    let codex = serde_json::to_value(session("")).unwrap();
    assert!(codex.get("id").is_none(), "{codex}");
    let claude = serde_json::to_value(session("s1")).unwrap();
    assert_eq!(claude["id"], "s1");
}

#[test]
fn ps_names_the_antigravity_sessions_and_not_its_servers_or_quick_answers() {
    let said = "\
  201       05:00 agy
  202       01:00 /h/.local/bin/agy --continue
  300       00:09 agy acp
  301       00:09 agy agent list
  302       00:09 agy agents
  303       00:09 agy changelog
  304       00:09 agy conversations
  305       00:09 agy help
  306       00:09 agy install
  307       00:09 agy mcp list
  308       00:09 agy mic-serve
  309       00:09 agy models
  310       00:09 agy plugin add x
  311       00:09 agy plugins
  312       00:09 agy remote-control start
  313       00:09 agy update
  314       00:09 agy usage
  209       00:09 codex
  210       00:09 /x/agy-helper
";
    let told = |number, lasted| Running { number, lasted };
    assert_eq!(
        running(said, &Antigravity.watched()),
        [told(201, 300), told(202, 60)],
        "its servers, daemon and commands that only answer are nobody at work"
    );
    assert_eq!(running(said, &Codex.watched()), [told(209, 9)]);
    assert!(servers(said, &Antigravity.watched()).is_empty());
}

#[test]
fn an_antigravity_session_is_told_in_its_one_profile() {
    let fake = Fake::new(
        &[(1, 60), (2, 5)],
        &[
            (
                1,
                Some("/w/app"),
                &["/h/.gemini/antigravity-cli/history.jsonl"],
            ),
            (2, Some("/w/other"), &["/h/.gemini/config/mcp_config.json"]),
        ],
    );
    let usual = PathBuf::from("/h/.gemini/antigravity-cli");
    let live = live(
        std::slice::from_ref(&usual),
        &Antigravity.watched(),
        &fake,
        at(),
    );
    assert_eq!(fake.listed.get(), Some(Antigravity.watched()));
    assert_eq!(live.len(), 1);
    assert_eq!(
        folders(&live[&usual]),
        ["/w/app"],
        "the shared servers' file is not its profile"
    );
}

#[test]
fn codex_only_identifies_a_single_thread_in_its_own_profile() {
    let fake = Fake::new(
        &[(1, 1), (2, 2), (3, 3)],
        &[
            (
                1,
                Some("/work"),
                &[
                    "/h/a/thread-writer-locks/red.lock",
                    "/h/b/thread-writer-locks/blue.lock",
                ],
            ),
            (
                2,
                Some("/work"),
                &[
                    "/h/a/thread-writer-locks/red.lock",
                    "/h/a/thread-writer-locks/green.lock",
                ],
            ),
            (
                3,
                Some("/work"),
                &["/h/a/sessions/2026/01/02/rollout-t-12345678-1234-1234-1234-123456789abc.jsonl"],
            ),
        ],
    );
    let found = live(&homes(&["/h/a"]), &Codex.watched(), &fake, at());
    let ids: Vec<_> = found[&PathBuf::from("/h/a")]
        .iter()
        .map(|s| s.id.as_str())
        .collect();
    assert_eq!(ids, ["12345678-1234-1234-1234-123456789abc", "", "red"]);
}

const RED: &str = "11111111-1111-1111-1111-111111111111";
const BLUE: &str = "22222222-2222-2222-2222-222222222222";
const SERVER: u32 = 99;

/// A Codex home whose server holds `threads`: the folder each began in and
/// what began it, or no rollout yet.
struct Served {
    dir: tempfile::TempDir,
    files: Vec<String>,
}

impl Served {
    fn new(threads: &[(&str, Option<(&str, &str)>)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().canonicalize().unwrap();
        let day = home.join("sessions/2026/01/02");
        std::fs::create_dir_all(&day).unwrap();
        let mut files = Vec::new();
        for (id, begun) in threads {
            files.push(format!("{}/thread-writer-locks/{id}.lock", home.display()));
            if let Some((folder, source)) = begun {
                let meta = format!(
                    r#"{{"type":"session_meta","payload":{{"id":"{id}","cwd":"{folder}","source":{source}}}}}"#
                );
                std::fs::write(day.join(format!("rollout-t-{id}.jsonl")), meta + "\n{}").unwrap();
            }
        }
        Self { dir, files }
    }

    /// The folder and the conversation told of each window, oldest first.
    /// A window holds its own lock where one is named.
    fn told(&self, windows: &[(&str, &[&str])]) -> Vec<(String, String)> {
        let home = self.dir.path().canonicalize().unwrap();
        let held = |locks: &[&str]| {
            let locks = locks
                .iter()
                .map(|id| format!("thread-writer-locks/{id}.lock"));
            let all = locks.chain(["state_5.sqlite".into()]);
            all.map(|name| home.join(name)).collect()
        };
        let mut fake = Fake::new(&[], &[]);
        for (at, (folder, locks)) in windows.iter().enumerate() {
            let number = u32::try_from(at).unwrap();
            let lasted = 100 - u64::from(number);
            fake.running.push(Running { number, lasted });
            let folder = Some(PathBuf::from(folder));
            let files = held(locks);
            fake.opened.insert(number, Opened { folder, files });
        }
        fake.servers.push(SERVER);
        let files = self.files.iter().map(PathBuf::from).collect();
        let folder = Some("/".into());
        fake.opened.insert(SERVER, Opened { folder, files });
        let live = live(std::slice::from_ref(&home), &Codex.watched(), &fake, at());
        let told = live[&home].iter();
        told.map(|s| (s.folder.display().to_string(), s.id.clone()))
            .collect()
    }
}

fn pairs(told: &[(&str, &str)]) -> Vec<(String, String)> {
    let owned = told.iter().map(|(a, b)| (a.to_string(), b.to_string()));
    owned.collect()
}

#[test]
fn a_window_is_in_the_one_thread_its_server_holds_in_its_folder() {
    let served = Served::new(&[
        (RED, Some(("/w/fern", "\"vscode\""))),
        (BLUE, Some(("/w/moss", "\"vscode\""))),
    ]);
    assert_eq!(
        served.told(&[("/w/moss", &[]), ("/w/fern", &[]), ("/w/reed", &[])]),
        pairs(&[("/w/moss", BLUE), ("/w/fern", RED), ("/w/reed", "")])
    );
}

#[test]
fn two_windows_or_two_threads_in_a_folder_are_not_guessed_between() {
    let one = Served::new(&[(RED, Some(("/w/fern", "\"vscode\"")))]);
    assert_eq!(
        one.told(&[("/w/fern", &[]), ("/w/fern", &[])]),
        pairs(&[("/w/fern", ""), ("/w/fern", "")])
    );
    let two = Served::new(&[
        (RED, Some(("/w/fern", "\"vscode\""))),
        (BLUE, Some(("/w/fern", "\"vscode\""))),
    ]);
    assert_eq!(two.told(&[("/w/fern", &[])]), pairs(&[("/w/fern", "")]));
}

#[test]
fn a_thread_with_nothing_said_in_it_may_be_any_window_s() {
    let served = Served::new(&[(RED, Some(("/w/fern", "\"vscode\""))), (BLUE, None)]);
    assert_eq!(served.told(&[("/w/fern", &[])]), pairs(&[("/w/fern", "")]));
}

#[test]
fn a_subagent_s_thread_is_no_window_s() {
    let served = Served::new(&[
        (RED, Some(("/w/fern", "\"vscode\""))),
        (BLUE, Some(("/w/fern", r#"{"subagent":{}}"#))),
    ]);
    assert_eq!(served.told(&[("/w/fern", &[])]), pairs(&[("/w/fern", RED)]));
}

#[test]
fn a_window_that_holds_threads_itself_is_not_given_the_server_s() {
    let served = Served::new(&[(RED, Some(("/w/fern", "\"vscode\"")))]);
    assert_eq!(
        served.told(&[
            ("/w/fern", &["own"]),
            ("/w/fern", &["a", "b"]),
            ("/w/fern", &[])
        ]),
        pairs(&[("/w/fern", "own"), ("/w/fern", ""), ("/w/fern", RED)])
    );
}

#[test]
fn a_thread_s_folder_is_compared_by_its_real_path() {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().canonicalize().unwrap().join("real");
    std::fs::create_dir(&real).unwrap();
    let link = dir.path().join("link");
    symlink(&real, &link).unwrap();
    let served = Served::new(&[(RED, Some((link.to_str().unwrap(), "\"vscode\"")))]);
    let real = real.to_str().unwrap();
    assert_eq!(served.told(&[(real, &[])]), pairs(&[(real, RED)]));
}
