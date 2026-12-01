mod support;

use std::path::{Path, PathBuf};

use envai::core::account::{self, Account};
use envai::core::claude::Identity;
use envai::core::config::NestConfig;
use envai::core::install::{Installed, Stamp};
use envai::core::profile::{Kind, Link, Profile};
use envai::core::registry::Record;
use envai::ui::dashboard::{Action, Dashboard, Field, Here, Mode};
use envai::ui::listing::{self, Reason, Starts};
use envai::ui::report;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::KeyCode::{self, Backspace, Char, Down, Enter, Esc, Up};

const HOME: &str = "/Users/x";

fn home(name: &str) -> PathBuf {
    match name {
        "main" => Path::new(HOME).join(".claude"),
        "lab" => root("lab").join(".envai/home"),
        name => Path::new(HOME)
            .join(".claude-")
            .with_file_name(format!(".claude-{name}")),
    }
}

fn profile(name: &str, kind: Kind, signed_in: bool) -> Profile {
    Profile {
        name: name.into(),
        kind,
        home: home(name),
        identity: Identity {
            signed_in,
            email: Some(format!("{name}@example.com")),
            plan: Some("Team".into()),
            company: Some("Acme".into()),
        },
        record: Some(Record::default()),
        folders: Default::default(),
        is_default: kind == Kind::Usual,
    }
}

fn profiles() -> Vec<Profile> {
    console::set_colors_enabled(false);
    let mut list = vec![
        profile("main", Kind::Usual, true),
        profile("work", Kind::Found, true),
        profile("new", Kind::Made, false),
        profile("lab", Kind::Own, true),
    ];
    list[1].folders = [(root("shop"), Link::Told), (root("api"), Link::Envrc)].into();
    list[3].folders = [(root("lab"), Link::Own)].into();
    list
}

fn starts(name: &str, reason: Reason) -> Starts {
    Starts {
        profile: home(name),
        reason,
    }
}

fn here() -> Here {
    Here {
        dir: root("shop"),
        starts: starts("work", Reason::Told(root("shop"))),
    }
}

fn board() -> Dashboard {
    Dashboard::new(profiles(), here(), Path::new(HOME))
}

/// The board with one of the profiles chosen.
fn on(name: &str) -> Dashboard {
    let mut board = board();
    board.selected = board.profiles.iter().position(|p| p.name == name).unwrap();
    board
}

fn root(name: &str) -> PathBuf {
    Path::new(HOME).join("work").join(name)
}

fn screen(board: &Dashboard, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| board.draw(frame)).unwrap();
    let buffer = terminal.backend().buffer();
    (0..height)
        .map(|y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
                + "\n"
        })
        .collect()
}

#[test]
fn opens_on_the_profile_that_starts_here() {
    assert_eq!(board().press(Enter), Some(Action::Open(home("work"))));
    let elsewhere = Here {
        dir: root("x"),
        starts: starts("gone", Reason::Default),
    };
    assert_eq!(
        Dashboard::new(profiles(), elsewhere, Path::new(HOME)).selected,
        0
    );
}

#[test]
fn each_key_asks_for_its_action() {
    let press = |name: &str, key: KeyCode| on(name).press(key);
    let confine = |on| Some(Action::Confine(home("work"), on));
    assert_eq!(press("work", Char('q')), Some(Action::Quit));
    assert_eq!(press("work", Esc), Some(Action::Quit));
    assert_eq!(press("work", Char('o')), Some(Action::Own));
    assert_eq!(press("work", Char('v')), Some(Action::Update(home("work"))));
    assert_eq!(press("work", Char('d')), Some(Action::Doctor(home("work"))));
    assert_eq!(
        press("work", Char('s')),
        Some(Action::Default(home("work")))
    );
    assert_eq!(
        press("work", Char('l')),
        Some(Action::SignOut(home("work")))
    );
    assert_eq!(press("new", Char('l')), Some(Action::SignIn(home("new"))));
    assert_eq!(press("work", Char('c')), confine(true));
    assert_eq!(press("work", Char('z')), None);
    let mut confined = on("work");
    confined.profiles[1].record.as_mut().unwrap().config.confine = true;
    assert_eq!(confined.press(Char('c')), confine(false));
    confined.profiles[1].record = None;
    assert_eq!(confined.press(Char('c')), confine(true));
}

#[test]
fn u_uses_a_profile_here_and_takes_it_back() {
    assert_eq!(on("work").press(Char('u')), Some(Action::Unuse));
    assert_eq!(on("main").press(Char('u')), Some(Action::Use(home("main"))));
    let mut api = on("work");
    api.here.dir = root("api");
    assert_eq!(
        api.press(Char('u')),
        Some(Action::Use(home("work"))),
        "an .envrc is not ours"
    );
    assert!(screen(&on("work"), 110, 26).contains("u stop using here"));
    assert!(screen(&api, 110, 26).contains("u use here"));
}

/// The usual Claude is left as it is, and nothing is deleted that envai did
/// not make.
#[test]
fn a_profile_is_asked_only_for_what_it_can_do() {
    for key in ['l', 'v', 'd', 'c', 'b', 'x'] {
        let mut usual = on("main");
        assert_eq!(usual.press(Char(key)), None, "{key}");
        assert_eq!(usual.mode, Mode::Browse, "{key}");
    }
    assert_eq!(
        on("lab").press(Char('s')),
        None,
        "it works in one folder only"
    );
    for (name, offered) in [
        ("main", false),
        ("work", false),
        ("new", true),
        ("lab", true),
    ] {
        let mut board = on(name);
        board.press(Char('x'));
        assert_eq!(board.mode == Mode::ConfirmRemove, offered, "{name}");
        assert_eq!(
            screen(&on(name), 110, 26).contains("x remove"),
            offered,
            "{name}"
        );
    }
    for (name, key, offered) in [
        ("main", "l sign", false),
        ("main", "b base", false),
        ("main", "s use everywhere else", false),
        ("work", "s use everywhere else", true),
        ("lab", "s use everywhere else", false),
        ("work", "l sign out", true),
        ("new", "l sign in", true),
    ] {
        assert_eq!(
            screen(&on(name), 110, 26).contains(key),
            offered,
            "{name} {key}"
        );
    }
}

#[test]
fn the_list_stops_at_both_ends() {
    let mut board = board();
    for _ in 0..5 {
        board.press(Char('j'));
        board.press(Down);
    }
    assert_eq!(board.selected, 3);
    for _ in 0..5 {
        board.press(Char('k'));
        board.press(Up);
    }
    assert_eq!(board.selected, 0);
}

#[test]
fn a_name_is_typed_in_a_dialog() {
    let mut board = on("work");
    assert_eq!(board.press(Char('r')), None);
    assert_eq!(board.mode, Mode::Type(Field::Name, "work".into()));
    assert_eq!(board.press(Enter), None, "the same name changes nothing");
    board.press(Char('r'));
    board.press(Backspace);
    board.press(Char('q'));
    board.press(Down);
    let text = screen(&board, 100, 24);
    assert!(
        text.contains("Rename work") && text.contains("worq▏"),
        "{text}"
    );
    assert_eq!(
        board.press(Enter),
        Some(Action::Rename(home("work"), "worq".into()))
    );
    assert_eq!(board.mode, Mode::Browse);
    board.press(Char('r'));
    assert_eq!(board.press(Esc), None);
    assert_eq!(board.mode, Mode::Browse);
}

#[test]
fn a_new_profile_and_a_base_are_typed_too() {
    let mut board = on("work");
    board.press(Char('n'));
    assert!(screen(&board, 100, 24).contains("New profile"));
    board.press(Char('x'));
    assert_eq!(board.press(Enter), Some(Action::Add("x".into())));
    board.profiles[1].record.as_mut().unwrap().config.base = Some("/Users/x/base".into());
    board.press(Char('b'));
    assert_eq!(board.mode, Mode::Type(Field::Base, "~/base".into()));
    assert!(screen(&board, 100, 24).contains("Base folder of work"));
    assert_eq!(
        board.press(Enter),
        Some(Action::Base(home("work"), "~/base".into()))
    );
    board.mode = Mode::Type(Field::Base, "a".repeat(80) + "end");
    assert!(
        screen(&board, 100, 24).contains("aend▏"),
        "the end stays in sight"
    );
    let mut empty = Dashboard::new(Vec::new(), here(), Path::new(HOME));
    empty.press(Char('n'));
    empty.press(Char('y'));
    assert_eq!(empty.press(Enter), Some(Action::Add("y".into())));
}

#[test]
fn removal_needs_a_y() {
    for (key, action) in [
        (Char('y'), Some(Action::Remove(home("new")))),
        (Enter, None),
        (Esc, None),
        (Char('n'), None),
    ] {
        let mut board = on("new");
        board.press(Char('x'));
        assert!(screen(&board, 100, 24).contains("Remove new?"));
        assert_eq!(board.press(key), action);
        assert_eq!(board.mode, Mode::Browse);
    }
}

#[test]
fn an_empty_board_offers_only_what_works() {
    let mut empty = Dashboard::new(Vec::new(), here(), Path::new(HOME));
    for key in [Enter, Up, Down]
        .into_iter()
        .chain("lusrvcbxd".chars().map(Char))
    {
        assert_eq!(empty.press(key), None, "{key:?}");
        assert_eq!(empty.mode, Mode::Browse);
    }
    let text = screen(&empty, 80, 20);
    assert!(
        text.contains("new profile") && !text.contains("enter open"),
        "{text}"
    );
}

#[test]
fn a_reload_stays_on_the_same_profile() {
    let mut board = on("lab");
    let mut fewer = profiles();
    fewer.remove(1);
    let elsewhere = Here {
        dir: root("x"),
        starts: starts("main", Reason::Default),
    };
    board.reload(fewer, elsewhere.clone());
    assert_eq!((board.selected, &board.here), (2, &elsewhere));
    board.reload(vec![profile("main", Kind::Usual, true)], here());
    assert_eq!(board.selected, 0, "it is gone");
    board.reload(Vec::new(), here());
    assert_eq!(board.selected, 0);
}

#[test]
fn a_message_stays_until_the_next_key() {
    let mut board = board();
    board.message = Some(Ok("\u{1b}[32m✓\u{1b}[0m Signed in".into()));
    assert!(screen(&board, 100, 24).contains(" ✓ Signed in "));
    board.message = Some(Err("It failed".into()));
    assert!(screen(&board, 100, 24).contains("✗ It failed"));
    board.press(Down);
    assert!(board.message.is_none());
}

#[test]
fn everything_that_matters_is_on_screen_wide_and_narrow() {
    for (width, height) in [(120, 26), (80, 24), (60, 36), (44, 40)] {
        let text = screen(&board(), width, height);
        for part in [
            "╰●●●●╯ envai",
            "uses work",
            "main",
            "new",
            "lab",
            "not signed in",
            "work@example.com",
            "Acme",
            "~/.claude-work",
            "├ ~/work/api  by .envrc",
            "╰ ~/work/shop  ◀ you are here",
            "quit",
        ] {
            assert!(text.contains(part), "{part} at {width}x{height}\n{text}");
        }
    }
    for (width, height) in [(10, 4), (1, 1), (200, 60)] {
        for mode in [
            Mode::Browse,
            Mode::ConfirmRemove,
            Mode::Type(Field::Name, "x".into()),
        ] {
            let mut board = board();
            board.mode = mode;
            screen(&board, width, height);
        }
    }
    let usual = screen(&on("main"), 110, 26);
    assert!(
        usual.contains("leaves it as it is") && usual.contains("everywhere else"),
        "{usual}"
    );
    assert!(!usual.contains("Parents"));
    assert!(screen(&on("new"), 110, 26).contains("Not used in any folder"));
    assert!(
        !screen(&on("new"), 110, 26).contains("Acme"),
        "an old login says nothing"
    );
}

#[test]
fn a_key_is_never_parted_from_its_word() {
    for width in 44..130 {
        let text = screen(&board(), width, 40);
        for pair in [
            "enter open",
            "u stop using here",
            "r rename",
            "s use everywhere else",
            "l sign out",
            "b base",
            "c confine",
            "v update",
            "d doctor",
            "n new profile",
            "o own login here",
            "q quit",
        ] {
            assert!(text.contains(pair), "{pair} at {width}\n{text}");
        }
    }
}

#[test]
fn the_list_says_who_is_where() {
    let list = |starts| plain(&listing::list(&profiles(), &starts, Path::new(HOME)));
    let text = list(starts("work", Reason::Told(root("shop"))));
    assert!(
        text.starts_with("╰●●●●╯ envai  4 profiles\n\n● main"),
        "{text}"
    );
    assert!(text.contains("● work  [Team]  work@example.com  Acme\n  ├ ~/work/api  by .envrc\n  ╰ ~/work/shop  ◀ you are here\n"), "{text}");
    assert!(
        text.contains("○ new           not signed in\n  not used in any folder\n"),
        "{text}"
    );
    assert!(text.contains("  ╰ ~/work/lab  its own login"), "{text}");
    assert_eq!(text.matches("you are here").count(), 1);
    for (reason, line) in [
        (
            Reason::Terminal(Some(root("api"))),
            "├ ~/work/api  by .envrc  ◀ you are here",
        ),
        (Reason::Told(root("shop")), "╰ ~/work/shop  ◀ you are here"),
    ] {
        let text = list(starts("work", reason));
        assert!(
            text.contains(line) && text.matches("◀").count() == 1,
            "{text}"
        );
    }
    assert!(!list(starts("work", Reason::Terminal(None))).contains('◀'));
    let usual = list(starts("main", Reason::Default));
    assert!(
        usual.contains("╰ everywhere else  ◀ you are here"),
        "{usual}"
    );
    let told = list(starts("main", Reason::Told(root("x"))));
    assert!(!told.contains("everywhere else  ◀"), "{told}");
    let one = listing::list(
        &profiles()[..1],
        &starts("x", Reason::Default),
        Path::new(HOME),
    );
    assert!(plain(&one).contains("1 profile\n"));
}

#[test]
fn the_details_say_what_was_set() {
    let mut work = profiles().remove(1);
    work.record = Some(Record {
        config: NestConfig {
            base: Some("/Users/x/team".into()),
            confine: true,
            ..Default::default()
        },
        installed: Some(Installed {
            version: "2.1.330".parse().unwrap(),
            sha256: String::new(),
            stamp: Stamp {
                size: 0,
                inode: 0,
                ctime: 0,
                ctime_nanos: 0,
            },
        }),
    });
    let details = listing::details(&work, Path::new(HOME));
    assert_eq!(
        details,
        ["Acme", "Claude 2.1.330", "base ~/team", "confined"]
    );
}

#[test]
fn current_says_what_starts_and_why() {
    let say = |name: &str, reason, cwd: &str| {
        let starts = starts(name, reason);
        plain(&listing::current(
            &profiles(),
            &starts,
            &root(cwd),
            Path::new(HOME),
        ))
    };
    assert_eq!(
        say("work", Reason::Told(root("shop")), "shop"),
        "● work  [Team]  work@example.com\n  in ~/work/shop: this folder uses it"
    );
    for (name, reason, why) in [
        (
            "work",
            Reason::Told(root("shop")),
            "~/work/shop uses it, with all in it",
        ),
        ("lab", Reason::Own(root("lab")), "it lives in ~/work/lab"),
        ("main", Reason::Default, "no other profile is used here"),
        (
            "work",
            Reason::Terminal(Some(root("api"))),
            "~/work/api/.envrc says so",
        ),
        (
            "work",
            Reason::Terminal(None),
            "this terminal sets CLAUDE_CONFIG_DIR",
        ),
    ] {
        let text = say(name, reason, "x/y");
        assert!(text.ends_with(&format!("in ~/work/x/y: {why}")), "{text}");
    }
    assert!(say("new", Reason::Default, "x").starts_with("● new  not signed in\n"));
    assert!(say("gone", Reason::Terminal(None), "x").starts_with("● ~/.claude-gone  in "));
}

#[test]
fn versions_are_newest_first_with_their_users() {
    let version = |raw: &str| raw.parse().unwrap();
    let listed = listing::versions(
        &[
            (version("2.1.99"), vec![]),
            (version("2.1.330"), vec!["work".into(), "lab".into()]),
            (version("2.1.330-beta"), vec![]),
        ]
        .into(),
    );
    assert_eq!(
        plain(&listed),
        "○ 2.1.330-beta  not used\n● 2.1.330       work, lab\n○ 2.1.99        not used"
    );
    assert!(listing::versions(&Default::default()).contains("envai init"));
}

fn plain(text: &str) -> String {
    console::strip_ansi_codes(text).into_owned()
}

#[test]
fn enter_keeps_the_base_and_none_drops_it() {
    use envai::ui::wizard::answer;
    assert_eq!(answer("", None), None);
    assert_eq!(answer("", Some("~/base")), Some("~/base".into()));
    assert_eq!(answer("none", Some("~/base")), None);
    assert_eq!(answer(" ~/new ", Some("~/base")), Some("~/new".into()));
}

#[test]
fn the_account_is_read_whatever_claude_adds_to_it() {
    let read = account::parse(br#"{"loggedIn":true,"email":"a@b.c","orgName":"Org","subscriptionType":"max","new":1,"loginExpiresAt":null}"#).unwrap();
    assert_eq!(read.label(), "a@b.c");
    assert_eq!(read.plan().unwrap(), "max · Org");
    let key = account::parse(br#"{"loggedIn":true,"authMethod":"api_key"}"#).unwrap();
    assert_eq!(key.label(), "api_key");
    assert_eq!(key.plan(), None);
    assert_eq!(
        Account {
            logged_in: true,
            ..Default::default()
        }
        .label(),
        "signed in"
    );
    assert_eq!(
        account::parse(br#"{"loggedIn":false,"email":"old@b.c"}"#)
            .unwrap()
            .label(),
        "not signed in"
    );
    assert!(account::parse(b"Not logged in").is_err());
}

#[test]
fn without_a_nest_the_way_to_the_nearest_is_shown() {
    let home = Path::new(HOME);
    let roots: Vec<PathBuf> = ["a", "b", "my c", "d", "e"].map(root).into();
    let say = |n: usize| {
        report::no_nest(
            &roots[..n].iter().map(PathBuf::as_path).collect::<Vec<_>>(),
            home,
        )
    };
    assert_eq!(
        say(0),
        "no profile is used in this folder. Choose one with envai use"
    );
    assert_eq!(
        say(1),
        "no profile is used in this folder. There is one below:\n    cd ~/work/a\n  Or choose one for this folder with envai use"
    );
    let three = say(3);
    assert!(
        three.contains("The nearest are below:\n    cd ~/work/a\n    cd ~/work/b\n"),
        "{three}"
    );
    assert!(
        three.contains("    cd '/Users/x/work/my c'\n  Or choose"),
        "{three}"
    );
    let five = say(5);
    assert!(
        five.contains("  and 2 more: envai list\n") && !five.contains("work/d"),
        "{five}"
    );
}

#[test]
fn reports_say_what_is_set() {
    let home = Path::new(HOME);
    let config = NestConfig {
        base: Some("/Users/x/base".into()),
        confine: true,
        inherit: true,
        ..Default::default()
    };
    let record = Record {
        config,
        installed: None,
    };
    let facts = report::facts(
        &record,
        &Account {
            logged_in: true,
            email: Some("a@b.c".into()),
            ..Default::default()
        },
        home,
    );
    let value = |label: &str| {
        facts
            .iter()
            .find(|(l, _)| *l == label)
            .map(|(_, v)| v.clone())
            .unwrap()
    };
    assert_eq!(value("Account"), "a@b.c");
    assert_eq!(value("Claude"), "stable, on the first start");
    assert_eq!(value("Base"), "~/base");
    assert_eq!(value("Files"), "this folder and the base only");
    assert_eq!(value("Parents"), "their CLAUDE.md is read");
    let settings = report::settings(&NestConfig::default(), home);
    assert!(settings.contains("channel") && settings.contains("stable"));
}
