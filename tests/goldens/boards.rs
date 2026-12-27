//! The dashboards that are drawn, each made anew for every size: drawing
//! holds the scroll to what there is, so one drawn before is not the same.
//! All of them stand at one moment, in a home of their own. The library's own
//! tests draw them in every skin, so its name is asked of the parent.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use super::envai::core::agent::AgentKind;
use super::envai::core::codeglance::week::Week;
use super::envai::core::config::NestConfig;
use super::envai::core::folders::Folders;
use super::envai::core::identity::{Identity, Login};
use super::envai::core::limits::{Limits, Window};
use super::envai::core::profile::{Kind, Link, Profile};
use super::envai::core::registry::Record;
use super::envai::core::release::Version;
use super::envai::core::room::entry::{Entry, Kind as Said, Stance};
use super::envai::core::room::list::{Details, Link as Review, RoomSummary, Snapshot};
use super::envai::core::room::tail::Tail;
use super::envai::core::room::turns::{Ending, State};
use super::envai::core::sessions::Session;
use super::envai::core::talks::Talk;
use super::envai::core::usage::{Reported, Usage};
use super::envai::core::utc;
use super::envai::core::watch::quarantine::{Manifest, Noted};
use super::envai::ui::dashboard::{
    Action, Dashboard, FirstRun, Glance, Here, Item, Mode, RoomAsk, Watching,
};
use super::envai::ui::listing::{Reason, Starts};
use ratatui::crossterm::event::KeyCode::{self, Char, Down, Enter, Home, PageDown};

const NOW: u64 = 1_800_000_000;
const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;

type Size = (u16, u16);
/// Both sides of the width where the details move beside the list, and the
/// smallest and the largest terminal people use.
const EVERY: &[Size] = &[
    (40, 12),
    (80, 24),
    (99, 30),
    (100, 30),
    (128, 40),
    (200, 60),
];
const ONE: &[Size] = &[(100, 30)];
const SMALLEST_TOO: &[Size] = &[(40, 12), (100, 30)];
/// Where the help stands beside the value, and where it goes under it.
const WIDE_TOO: &[Size] = &[(40, 12), (80, 24), (100, 30), (128, 40)];
/// The header of these says more than 40 columns hold.
const SMALL_TOO: &[Size] = &[(80, 24), (100, 30)];

const FROM_SMALL: &[Size] = &[(80, 24), (100, 30), (128, 40), (200, 60)];

pub struct Board {
    pub name: &'static str,
    pub sizes: &'static [Size],
    pub make: fn(&Place) -> Dashboard,
}

const fn board(name: &'static str, sizes: &'static [Size], make: fn(&Place) -> Dashboard) -> Board {
    Board { name, sizes, make }
}

pub const ALL: &[Board] = &[
    board("browse", EVERY, browse),
    board("login-ended", EVERY, login_ended),
    board("not-signed-in", EVERY, not_signed_in),
    board("no-profiles", EVERY, no_profiles),
    board("running", EVERY, running),
    board("long-list", EVERY, long_list),
    board("usual", EVERY, usual),
    board("at-work", FROM_SMALL, at_work),
    board("details", WIDE_TOO, |at| pressed(browse(at), &[Char('i')])),
    board("details-end", SMALLEST_TOO, |at| {
        pressed(running(at), &[&[Char('i')][..], &[PageDown; 9]].concat())
    }),
    board("codex", ONE, codex),
    board("antigravity", ONE, antigravity),
    board("never-started", ONE, never_started),
    board("news", ONE, news),
    board("restart", ONE, restart),
    board("scrolled", ONE, scrolled),
    board("message", ONE, message),
    board("failure", SMALLEST_TOO, failure),
    board("type-name", SMALLEST_TOO, |at| {
        pressed(browse(at), &[Char('r')])
    }),
    board("type-new", ONE, |at| pressed(no_profiles(at), &[Char('n')])),
    board("confirm-remove", ONE, |at| {
        pressed(browse(at), &[Char('x')])
    }),
    board("pick", ONE, |at| setting(browse(at), 10, &[Enter, Down])),
    board("pick-group", ONE, pick_group),
    board("pick-open", ONE, |at| setting(open_to_all(at), 9, &[Enter])),
    board("talks", ONE, talks),
    board("talks-long", ONE, talks_long),
    board("groups", ONE, |at| setting(browse(at), 20, &[Enter])),
    board("groups-open", ONE, |at| {
        setting(open_to_all(at), 20, &[Enter])
    }),
    board("board", ONE, |at| agents_board(at, Some(Ok(BOARD)))),
    board("board-unread", ONE, |at| agents_board(at, None)),
    board("board-failed", ONE, |at| {
        agents_board(at, Some(Err("codeglance did not answer")))
    }),
    board("usage", SMALLEST_TOO, |at| {
        pressed(browse(at), &[Char('L')])
    }),
    board("usage-agents", ONE, |at| {
        pressed(browse(at), &[Char('L'), Down, Down])
    }),
    board("keys", SMALLEST_TOO, |at| pressed(browse(at), &[Char('?')])),
    board("offer", ONE, offer),
    board("quarantine", SMALL_TOO, |at| quarantine(at, &[Down])),
    board("quarantine-restore", ONE, |at| quarantine(at, &[Char('r')])),
    board("quarantine-again", ONE, restore_again),
    board("quarantine-forget", ONE, |at| quarantine(at, &[Char('x')])),
    board("quarantine-empty", ONE, |at| {
        pressed(watched(at, Watching::Off), &[Char('!')])
    }),
    board("watch-off", ONE, |at| {
        setting(watched(at, Watching::On), 1, &[Enter])
    }),
    board("watch-on", ONE, |at| {
        turning_on(at, Watching::Off, Some(Ok(FirstRun { moves: 2, told: 5 })))
    }),
    board("watch-on-unread", ONE, |at| {
        turning_on(at, Watching::Outside, None)
    }),
    board("watch-on-failed", ONE, |at| {
        turning_on(
            at,
            Watching::Outside,
            Some(Err("no list of profiles".into())),
        )
    }),
    board("rooms", SMALL_TOO, rooms),
    board("rooms-decided", WIDE_TOO, rooms_decided),
    board("rooms-none", ONE, |at| rooms_seen(at, Some(Vec::new()))),
    board("rooms-unread", ONE, |at| rooms_seen(at, None)),
    board("rooms-failed", ONE, rooms_failed),
    board("room-opening", ONE, |at| pressed(rooms(at), &[Enter])),
    board("room", SMALL_TOO, room),
    board("room-start", ONE, |at| pressed(room(at), &[Home])),
    board("room-decision", SMALLEST_TOO, |at| {
        answered(
            rooms_decided(at),
            RoomAsk::Decision("naming".into()),
            Ok(DECISION),
        )
    }),
    board("room-reopen", SMALLEST_TOO, |at| {
        let asked = RoomAsk::CanReopen("layout".into());
        let typed = "The arrows are taken".chars().map(Char);
        pressed(
            answered(rooms_decided(at), asked, Ok("")),
            &typed.collect::<Vec<_>>(),
        )
    }),
    board("room-reopened", ONE, |at| {
        let open = answered(
            rooms_decided(at),
            RoomAsk::CanReopen("naming".into()),
            Ok(""),
        );
        let asked = RoomAsk::Reopen {
            name: "naming".into(),
            fact: "It is taken".into(),
        };
        answered(open, asked, Ok("naming.3"))
    }),
    board("skins", SMALLEST_TOO, |at| setting(browse(at), 0, &[Enter])),
    board("settings", WIDE_TOO, |at| setting(set_up(at), 0, &[])),
    board("settings-last", SMALLEST_TOO, |at| {
        setting(set_up(at), 20, &[])
    }),
    board("settings-codex", ONE, |at| setting(codex(at), 3, &[])),
    board("settings-loosens", SMALLEST_TOO, |at| {
        setting(set_up(at), 6, &[Enter])
    }),
    board("settings-secret", SMALLEST_TOO, |at| {
        let typed = "TOKEN=abc,bcd".chars().map(Char);
        let keys: Vec<_> = [Enter].into_iter().chain(typed).collect();
        setting(set_up(at), 16, &keys)
    }),
];

/// A home with folders in it: some panels look at the disk.
pub struct Place {
    dir: tempfile::TempDir,
}

impl Place {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        for folder in ["api/tests", "docs", "notes", "shop/cart", "shop/pages"] {
            std::fs::create_dir_all(dir.path().join(folder)).unwrap();
        }
        Self { dir }
    }

    fn at(&self, path: &str) -> PathBuf {
        self.dir.path().join(path)
    }

    fn here(&self, starts: Vec<Starts>) -> Here {
        Here {
            dir: self.at("shop"),
            starts,
        }
    }

    fn dashboard(&self, profiles: Vec<Profile>, here: Here) -> Dashboard {
        let mut dashboard = Dashboard::new(profiles, here, self.dir.path());
        dashboard.seen.now = ago(0);
        dashboard.seen.utc_offset = Some(2 * HOUR as i64);
        // Looked at, and none there: the header has nothing to say of them.
        dashboard.seen.rooms.rows = Some(Vec::new());
        dashboard
    }
}

fn ago(secs: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(NOW - secs)
}

fn after(secs: u64) -> SystemTime {
    ago(0) + Duration::from_secs(secs)
}

fn version(text: &str) -> Version {
    text.parse().unwrap()
}

fn pressed(mut dashboard: Dashboard, keys: &[KeyCode]) -> Dashboard {
    for key in keys {
        assert_eq!(dashboard.press(*key), None, "{key:?}");
    }
    dashboard
}

fn profile(at: &Place, agent: AgentKind, name: &str, plan: Option<&str>) -> Profile {
    Profile {
        agent,
        name: name.into(),
        kind: Kind::Found,
        home: at.at(&format!(".{name}")),
        identity: Identity {
            login: Login::Held,
            email: Some(format!("{name}@example.com")),
            plan: plan.map(str::to_owned),
            company: None,
        },
        record: Some(Record::default()),
        folders: Default::default(),
        is_default: false,
    }
}

fn window(percent: u8, resets_in: Option<u64>) -> Window {
    Window {
        used: u64::from(percent) * 10_000,
        cap: Some(1_000_000),
        resets: resets_in.map(|secs| (NOW + secs) as i64),
        reached: percent == 100,
        reported: None,
    }
}

fn limits(five_hours: u8, week: u8) -> Limits {
    Limits {
        five_hours: window(five_hours, Some(2 * HOUR + 10 * MINUTE)),
        week: window(week, None),
        observed: None,
    }
}

fn reported(group: Option<&str>, minutes: u64, percent: f64, resets_in: Option<u64>) -> Reported {
    Reported {
        group: group.map(str::to_owned),
        name: "named".into(),
        minutes: Some(minutes),
        percent,
        resets: resets_in.map(|secs| NOW + secs),
    }
}

fn told(windows: Vec<Reported>) -> Usage {
    Usage::Reported {
        observed: utc::written(ago(3 * MINUTE)),
        windows,
    }
}

fn session(id: &str, folder: PathBuf, secs_ago: u64, from: Option<&'static str>) -> Session {
    Session {
        id: id.into(),
        folder,
        since: (NOW - secs_ago) * 1000,
        status: None,
        from,
        version: None,
        restarts_into: None,
    }
}

fn talk(id: &str, title: &str, folder: PathBuf, secs_ago: u64) -> Talk {
    Talk {
        id: id.into(),
        folder,
        title: title.into(),
        when: ago(secs_ago),
    }
}

/// `work`, which starts in the folder the person is in: confined, with
/// folders given, a group, and every setting that is said.
fn work(at: &Place) -> Profile {
    let group = Folders {
        read: vec![at.at("docs")],
        edit: vec![at.at("shop"), at.at("api")],
    };
    let config = NestConfig {
        base: Some(at.at("notes")),
        confine: true,
        allow_read: vec![at.at("docs")],
        allow_edit: vec![at.at("api")],
        groups: [("storefront".to_owned(), group)].into(),
        ..NestConfig::default()
    };
    let mut work = profile(at, AgentKind::Claude, "work", Some("Team"));
    work.kind = Kind::Made;
    work.record = Some(Record {
        config,
        ..Record::default()
    });
    work.identity.company = Some("Example Ltd".into());
    work.folders = [(at.at("shop"), Link::Told), (at.at("api"), Link::Envrc)].into();
    work
}

/// Two profiles of Claude, one of them past 85%, and one each of Codex and
/// Antigravity, which tell their own limits. `work` is selected.
fn browse(at: &Place) -> Dashboard {
    let mut main = profile(at, AgentKind::Claude, "main", Some("Max 5x"));
    main.kind = Kind::Usual;
    main.is_default = true;
    let work = work(at);
    let codex = profile(at, AgentKind::Codex, "codex", None);
    let antigravity = profile(at, AgentKind::Antigravity, "antigravity", None);
    let here = at.here(vec![Starts {
        profile: work.home.clone(),
        reason: Reason::Told(at.at("shop")),
    }]);
    let homes = [&main, &work, &codex, &antigravity].map(|profile| profile.home.clone());
    let mut dashboard = at.dashboard(vec![main, work, codex, antigravity], here);
    let [main, work, codex, antigravity] = homes;
    let seen = &mut dashboard.seen;
    seen.learn(work.clone(), Some(after(18 * DAY + 12 * HOUR)));
    seen.measure(main.clone(), Some(limits(92, 40)));
    seen.measure(work.clone(), Some(limits(30, 65)));
    let usage = told(vec![
        reported(None, 300, 71.0, Some(HOUR)),
        reported(None, 10080, 12.0, Some(3 * DAY)),
    ]);
    seen.usage.insert(codex.clone(), usage);
    let usage = told(vec![
        reported(Some("Gemini"), 300, 12.0, Some(2 * HOUR)),
        reported(Some("Gemini"), 10080, 88.0, Some(4 * DAY)),
        reported(Some("Claude and GPT"), 300, 34.0, None),
        reported(Some("Claude and GPT"), 10080, 0.0, None),
    ]);
    seen.usage.insert(antigravity, usage);
    seen.usage.insert(
        work.clone(),
        Usage::Estimated {
            windows: limits(30, 65),
        },
    );
    seen.codeglance = Glance {
        installed: true,
        on: [work.clone(), codex.clone()].into(),
        waiting: [codex.clone()].into(),
        ..Glance::default()
    };
    let week = Week {
        lookups: 412,
        whole_file_reads: 9,
    };
    seen.count(work.clone(), Some(week));
    let closed = [
        talk("w0", "Translate the help pages", at.at("docs"), 30 * HOUR),
        talk("wz", "Plan the March release", at.at("notes"), 3 * DAY),
    ];
    seen.remember(work, closed.into());
    dashboard
}

fn login_ended(at: &Place) -> Dashboard {
    let mut dashboard = browse(at);
    let homes = |n: usize| dashboard.rows.profiles[n].home.clone();
    let (main, work) = (homes(0), homes(1));
    dashboard.seen.learn(main, Some(after(2 * DAY)));
    dashboard.seen.learn(work, Some(ago(DAY)));
    dashboard
}

fn not_signed_in(at: &Place) -> Dashboard {
    let mut dashboard = browse(at);
    let profiles = &mut dashboard.rows.profiles;
    profiles[1].identity.login = Login::Absent;
    profiles[2].identity.login = Login::Unseen;
    dashboard.seen.limits.clear();
    dashboard.seen.usage.clear();
    dashboard.seen.codeglance = Glance::default();
    dashboard
}

fn no_profiles(at: &Place) -> Dashboard {
    at.dashboard(Vec::new(), at.here(Vec::new()))
}

/// Sessions of one folder, the one envai was started from among them, and
/// one that runs an older Claude; the five hours are used up.
fn running(at: &Place) -> Dashboard {
    let mut dashboard = browse(at);
    let work = dashboard.rows.profiles[1].home.clone();
    let codex = dashboard.rows.profiles[2].home.clone();
    let seen = &mut dashboard.seen;
    seen.this_session = Some("w2".into());
    let mut old = session("w1", at.at("shop"), 4 * HOUR, None);
    old.version = Some(version("2.1.100"));
    old.restarts_into = Some(version("2.1.132"));
    let sessions = vec![
        old,
        session("w2", at.at("shop"), 20 * MINUTE, None),
        session("w3", at.at("shop"), 90, Some("VS Code")),
    ];
    seen.live.insert(work.clone(), sessions);
    let nameless = session("", at.at("api"), 10 * MINUTE, None);
    seen.live.insert(codex, vec![nameless]);
    let talks = vec![
        talk("w3", "Add the storefront cart badge", at.at("shop"), 20),
        talk(
            "w2",
            "Why does the invoice total round twice",
            at.at("shop"),
            300,
        ),
        talk(
            "w1",
            "Review the order board migration",
            at.at("shop"),
            4 * HOUR,
        ),
        talk("w0", "Translate the help pages", at.at("docs"), 30 * HOUR),
    ];
    seen.remember(work.clone(), talks);
    seen.measure(work, Some(limits(100, 65)));
    dashboard
}

/// Sessions at work beside rooms: one open, one that owes its summary, and
/// two that are decided.
fn at_work(at: &Place) -> Dashboard {
    let mut dashboard = running(at);
    let rooms = [rooms(at), rooms_decided(at)];
    let rooms = rooms.map(|rooms| rooms.seen.rooms.rows.unwrap());
    let mut rooms = rooms.concat();
    rooms.sort_by(|a, b| a.name.cmp(&b.name));
    rooms.dedup_by(|a, b| a.name == b.name);
    dashboard.seen.rooms.rows = Some(rooms);
    dashboard
}

fn long_list(at: &Place) -> Dashboard {
    let mut dashboard = browse(at);
    for n in 1..=60 {
        let name = format!("client-{n:02}");
        let client = profile(at, AgentKind::Claude, &name, Some("Pro"));
        dashboard.rows.profiles.push(client);
    }
    dashboard.rows.selected = 40;
    dashboard
}

/// The profile envai did not make, whose login ends soon.
fn usual(at: &Place) -> Dashboard {
    let mut dashboard = login_ended(at);
    dashboard.rows.selected = 0;
    dashboard
}

fn codex(at: &Place) -> Dashboard {
    let mut dashboard = running(at);
    dashboard.rows.selected = 2;
    dashboard
}

fn antigravity(at: &Place) -> Dashboard {
    let mut dashboard = browse(at);
    dashboard.rows.selected = 3;
    dashboard
}

/// Codex is there and has never run, Antigravity is not there. The page of
/// the second names the computer, which is not called the same everywhere.
fn never_started(at: &Place) -> Dashboard {
    let mut dashboard = browse(at);
    dashboard.rows.profiles.truncate(2);
    dashboard.rows.offered = AgentKind::ALL.to_vec();
    dashboard.seen.missing.insert(AgentKind::Antigravity);
    dashboard.rows.selected = 2;
    dashboard
}

/// Everything the header and the keys say only at times.
fn news(at: &Place) -> Dashboard {
    let mut dashboard = browse(at);
    let seen = &mut dashboard.seen;
    seen.newer = Some(version("9.8.7"));
    seen.ides = vec!["VS Code".into()];
    seen.codeglance.version = Some(version("0.15.0"));
    seen.codeglance_newest = Some(version("0.16.0"));
    seen.quarantine.items = moved(at);
    dashboard
}

/// Another envai was put on disk under this one.
fn restart(at: &Place) -> Dashboard {
    let mut dashboard = browse(at);
    dashboard.seen.installed = Some(version("9.8.7"));
    dashboard
}

fn scrolled(at: &Place) -> Dashboard {
    pressed(browse(at), &[PageDown])
}

fn message(at: &Place) -> Dashboard {
    let mut dashboard = browse(at);
    dashboard.message = Some(Ok("work is renamed\nIts folders stay".into()));
    dashboard
}

/// Longer than the lines a message has.
fn failure(at: &Place) -> Dashboard {
    let mut dashboard = browse(at);
    let why = "the installer stopped before it was done, and left nothing. ";
    dashboard.message = Some(Err(why.repeat(8)));
    dashboard
}

/// A group's folders: given, and had from one above.
fn pick_group(at: &Place) -> Dashboard {
    setting(
        browse(at),
        20,
        &[Enter, Enter, Down, Down, Down, KeyCode::Right, Down],
    )
}

/// `work` with its confine off.
fn open_to_all(at: &Place) -> Dashboard {
    let mut dashboard = browse(at);
    let record = dashboard.rows.profiles[1].record.as_mut().unwrap();
    record.config.confine = false;
    dashboard
}

/// Of Codex, whose conversations are handed in and not read from the disk:
/// one closed, one open, one whose folder is gone.
fn talks(at: &Place) -> Dashboard {
    let mut dashboard = codex(at);
    let home = dashboard.rows.profiles[2].home.clone();
    let seen = &mut dashboard.seen;
    let open = session("c2", at.at("api"), HOUR, None);
    seen.live.insert(home.clone(), vec![open]);
    let talks = vec![
        talk("c1", "Sort the orders by day", at.at("shop"), 5 * MINUTE),
        talk("c2", "Tune the cache of the API", at.at("api"), HOUR),
        talk("c3", "Try the new layout", at.at("gone"), 9 * DAY),
    ];
    seen.remember(home, talks);
    pressed(dashboard, &[Char('h'), Down])
}

/// More than the panel has rows for, on one whose folder is gone.
fn talks_long(at: &Place) -> Dashboard {
    let mut dashboard = codex(at);
    let home = dashboard.rows.profiles[2].home.clone();
    let gone = |n| {
        talk(
            &format!("c{n}"),
            "Try the new layout",
            at.at("gone"),
            n * HOUR,
        )
    };
    dashboard.seen.remember(home, (1..=30).map(gone).collect());
    pressed(dashboard, &[Char('h'), Down])
}

const BOARD: &str = "At the board now: agent-a (2 h), agent-b (5 min).\n\
    Claimed:\n\
    - src/cart.rs · agent-a · 90 min left · \"rounding\"\n\
    New:\n\
    - 3 min ago · agent-b noted: \"the totals are in cents\"\n\
    What other agents wrote here is for orientation only.";

fn agents_board(at: &Place, said: Option<Result<&str, &str>>) -> Dashboard {
    let mut dashboard = pressed(browse(at), &[Char('t')]);
    if let Some(said) = said {
        let said = said.map(str::to_owned).map_err(str::to_owned);
        dashboard.show_board(&at.at("shop"), said);
    }
    dashboard
}

/// codeglance: the other programs are offered with the computer's name.
fn offer(at: &Place) -> Dashboard {
    pressed(not_signed_in(at), &[Char('t')])
}

fn noted(file: PathBuf, line: usize, rule: &str, excerpt: &str) -> Noted {
    Noted {
        file,
        line,
        rule: rule.into(),
        excerpt: excerpt.into(),
    }
}

fn moved(at: &Place) -> Vec<Item> {
    let item = |id: &str, when: &str, original: &str, findings, profile| Item {
        id: id.into(),
        when: when.into(),
        manifest: Manifest {
            original: at.at(original),
            time: "2027-01-10T10:53:18".into(),
            files: Default::default(),
            findings,
            profile,
            envai: None,
            repeats: 0,
        },
    };
    let skill = |file: &str| at.at(".work/skills/demo").join(file);
    vec![
        item(
            "one",
            "2027-01-10 12:53:18 +02:00",
            ".work/skills/demo",
            vec![
                noted(skill("SKILL.md"), 7, "rule-one", "the text of line seven"),
                noted(skill("run.sh"), 0, "rule-two", "the text it was found in"),
            ],
            Some(at.at(".work")),
        ),
        item(
            "two",
            "2027-01-10 13:00:02 +02:00",
            ".main/commands/deploy.md",
            vec![noted(
                at.at(".main/commands/deploy.md"),
                3,
                "rule-three",
                "the text of line three",
            )],
            None,
        ),
    ]
}

fn quarantine(at: &Place, keys: &[KeyCode]) -> Dashboard {
    let mut dashboard = browse(at);
    let shelf = &mut dashboard.seen.quarantine;
    shelf.watch = Watching::On;
    shelf.last = Some("2027-01-10 13:00:04 +02:00 moved 1".into());
    shelf.items = moved(at);
    shelf.left = vec![(at.at("docs/old.md"), "it is in use".into())];
    pressed(pressed(dashboard, &[Char('!')]), keys)
}

fn restore_again(at: &Place) -> Dashboard {
    let mut dashboard = quarantine(at, &[Char('r')]);
    let Mode::Quarantine(open) = &mut dashboard.mode else {
        panic!("{:?}", dashboard.mode)
    };
    open.show_changed("one", vec!["SKILL.md".into()]);
    pressed(dashboard, &[Char('y')])
}

/// The settings, `down` rows under the first, after `keys`.
fn setting(dashboard: Dashboard, down: usize, keys: &[KeyCode]) -> Dashboard {
    let there: Vec<_> = [Char(',')].into_iter().chain([Down].repeat(down)).collect();
    pressed(pressed(dashboard, &there), keys)
}

/// `work` with a value in each kind of option.
fn set_up(at: &Place) -> Dashboard {
    let mut dashboard = browse(at);
    let record = dashboard.rows.profiles[1].record.as_mut().unwrap();
    let config = &mut record.config;
    config.allow_net = Some(vec!["*.npmjs.org".into()]);
    config.env = [("API_TOKEN".to_owned(), "not-to-be-seen".to_owned())].into();
    config.args = vec!["--api-key=not-to-be-seen".into()];
    dashboard
}

/// Nothing in the quarantine, and the watch as told.
fn watched(at: &Place, watch: Watching) -> Dashboard {
    let mut dashboard = browse(at);
    dashboard.seen.quarantine.watch = watch;
    dashboard
}

/// The question that turns it on.
fn turning_on(
    at: &Place,
    watch: Watching,
    first_run: Option<Result<FirstRun, String>>,
) -> Dashboard {
    let mut dashboard = setting(watched(at, watch), 1, &[Enter]);
    if let (Some(open), Some(first_run)) = (dashboard.mode.quarantine(), first_run) {
        open.show_first_run(first_run);
    }
    dashboard
}

fn summary(name: &str, topic: &str, state: State, secs_ago: u64) -> RoomSummary {
    RoomSummary {
        name: name.into(),
        details: Ok(Details {
            topic: topic.into(),
            turn_limit: 12,
            members: vec!["Ada".into(), "Lin".into(), "Sam".into()],
            dropped: vec!["Sam".into()],
            last_at: Some(NOW - secs_ago),
            left: None,
            from: Some("Ada".into()),
            has_summary: state.awaited().is_none(),
            decision: None,
            state,
            count: 4,
            review: None,
            next: None,
        }),
    }
}

/// One room of each kind, and the older ones folded.
fn every_room() -> Vec<RoomSummary> {
    let turn = State::Turn {
        speaker: 1,
        round: 2,
    };
    let closed = |summary_due| State::Closed {
        scribe: 0,
        ending: Ending::Consensus,
        summary_due,
    };
    vec![
        summary("search", "How should we rank search results?", turn, 360),
        summary("storage", "Keeping history on disk", closed(true), HOUR),
        summary("layout", "Keyboard navigation", closed(false), 2 * HOUR),
        summary("index", "Indexing Markdown", closed(false), 3 * DAY),
        RoomSummary {
            name: "broken".into(),
            details: Err("Could not read the room setup".into()),
        },
    ]
}

fn rooms_seen(at: &Place, rows: Option<Vec<RoomSummary>>) -> Dashboard {
    let mut dashboard = browse(at);
    dashboard.seen.rooms.rows = rows;
    pressed(dashboard, &[Char('R')])
}

fn rooms(at: &Place) -> Dashboard {
    rooms_seen(at, Some(every_room()))
}

/// A room decided, and another decided, reviewed and decided anew.
fn rooms_decided(at: &Place) -> Dashboard {
    let closed = State::Closed {
        scribe: 0,
        ending: Ending::Consensus,
        summary_due: false,
    };
    let decided = |name, topic, secs_ago, decision: &str| {
        let mut room = summary(name, topic, closed.clone(), secs_ago);
        let details = room.details.as_mut().unwrap();
        details.decision = Some(decision.into());
        room
    };
    let topic = "What do we call it?";
    let mut first = decided("naming", topic, 3 * DAY, "Call it nest: short and free.");
    first.details.as_mut().unwrap().next = Some("naming.2".into());
    let mut second = decided("naming.2", topic, HOUR, "Call it perch, as nest is taken.");
    second.details.as_mut().unwrap().review = Some(Review {
        root: "naming".into(),
        number: 2,
        follows: "naming".into(),
    });
    let arrows = "Arrows move, Enter opens, Esc goes back.";
    let layout = decided("layout", "Keyboard navigation", 2 * HOUR, arrows);
    rooms_seen(at, Some(vec![first, second, layout]))
}

const DECISION: &str = "\
Decision of naming.2, 2026-12-01 10:00: every member agreed
It stands in place of what was decided up to naming.
Reopened by the person.
The new fact given:
> the name nest is taken

What was decided:
> Call it perch, as nest is taken.
>
> - short, and free on every registry
> - a bird goes back to it";

/// What the key asked of a room, and the answer to it.
fn answered(mut dashboard: Dashboard, asked: RoomAsk, outcome: Result<&str, &str>) -> Dashboard {
    let outcome = outcome.map(str::to_owned).map_err(str::to_owned);
    dashboard.answer(&Action::Room(asked), outcome);
    dashboard
}

fn rooms_failed(at: &Place) -> Dashboard {
    let mut dashboard = rooms_seen(at, None);
    dashboard.seen.rooms.fail("the rooms cannot be read".into());
    dashboard
}

/// A room open at its end: every kind of entry and every stance.
fn room(at: &Place) -> Dashboard {
    let mut log = Tail::default();
    log.name = "search".into();
    log.turn_limit = 12;
    log.topic = "How should we rank search results?".into();
    let said = [
        (
            "Ada",
            Said::Say,
            Some(Stance::Open),
            "Start with **exact** ones.",
        ),
        (
            "Lin",
            Said::Say,
            Some(Stance::Object),
            "A `filename` can hide one.",
        ),
        (
            "Ada",
            Said::Say,
            Some(Stance::Amend),
            "# Then\n- only to break ties",
        ),
        ("Lin", Said::Say, Some(Stance::Agree), "Good."),
        ("Sam", Said::Say, None, "Noted."),
        ("Sam", Said::Dropped, None, "did not speak in time"),
        ("envai", Said::Program, None, "the room is over"),
        ("Eve", Said::Human, None, "Go on."),
        ("Ada", Said::Summary, None, "Exact ones first."),
    ];
    let entries = said.into_iter().zip(1..);
    let entries = entries.map(|((from, kind, stance, text), id)| Entry {
        id,
        at: NOW - HOUR + id * MINUTE,
        from: from.into(),
        kind,
        stance,
        text: text.into(),
    });
    log.entries = entries.collect();
    let mut dashboard = pressed(rooms(at), &[Enter]);
    dashboard.seen.rooms.receive(Snapshot {
        rows: every_room(),
        transcript: Some(Arc::new(log)),
    });
    dashboard
}
