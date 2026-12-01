mod support;

use std::path::{Path, PathBuf};

use claude_nest::core::account::{self, Account};
use claude_nest::core::config::NestConfig;
use claude_nest::core::registry::{Record, Registry};
use claude_nest::ui::dashboard::{Action, Dashboard, Folder, Mode};
use claude_nest::ui::report;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::KeyCode::{self, Backspace, Char, Down, Enter, Esc, Up};

const HOME: &str = "/Users/x";

fn account(logged_in: bool) -> Account {
    Account {
        logged_in,
        email: logged_in.then(|| "me@example.com".into()),
        ..Default::default()
    }
}

fn folder(name: &str, account: Option<Account>) -> Folder {
    Folder {
        root: Path::new(HOME).join("work").join(name),
        record: Record::default(),
        account,
    }
}

fn board() -> Dashboard {
    let folders = vec![
        folder("api", Some(account(true))),
        folder("ui", Some(account(false))),
        folder("docs", None),
    ];
    Dashboard::new(
        folders,
        Some(Path::new("/Users/x/work/ui")),
        Path::new(HOME),
    )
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
fn opens_on_the_folder_you_are_in() {
    let mut board = board();
    assert_eq!(board.press(Enter), Some(Action::Open(root("ui"))));
    let outside = Dashboard::new(vec![folder("api", None)], None, Path::new(HOME));
    assert_eq!(outside.selected, 0);
}

#[test]
fn each_key_asks_for_its_action() {
    let press = |key: KeyCode| board().press(key);
    assert_eq!(press(Char('q')), Some(Action::Quit));
    assert_eq!(press(Esc), Some(Action::Quit));
    assert_eq!(press(Char('n')), Some(Action::Add));
    assert_eq!(press(Char('u')), Some(Action::Update(root("ui"))));
    assert_eq!(press(Char('d')), Some(Action::Doctor(root("ui"))));
    assert_eq!(press(Char('c')), Some(Action::Confine(root("ui"), true)));
    assert_eq!(press(Char('z')), None);
}

#[test]
fn confine_turns_off_what_is_on() {
    let mut board = board();
    board.folders[1].record.config.confine = true;
    assert_eq!(
        board.press(Char('c')),
        Some(Action::Confine(root("ui"), false))
    );
}

#[test]
fn l_signs_in_or_out_and_waits_for_the_answer() {
    let mut board = board();
    assert_eq!(board.press(Char('l')), Some(Action::SignIn(root("ui"))));
    board.press(Up);
    assert_eq!(board.press(Char('l')), Some(Action::SignOut(root("api"))));
    board.selected = 2;
    assert_eq!(board.press(Char('l')), None);
    board.set_account(&root("docs"), account(true));
    assert_eq!(board.press(Char('l')), Some(Action::SignOut(root("docs"))));
    board.set_account(&root("gone"), account(true));
}

#[test]
fn the_list_stops_at_both_ends() {
    let mut board = board();
    for _ in 0..5 {
        board.press(Char('j'));
        board.press(Down);
    }
    assert_eq!(board.selected, 2);
    for _ in 0..5 {
        board.press(Char('k'));
    }
    assert_eq!(board.selected, 0);
}

#[test]
fn the_base_is_edited_in_place() {
    let mut board = board();
    board.folders[1].record.config = NestConfig {
        base: Some("/Users/x/base".into()),
        ..Default::default()
    };
    assert_eq!(board.press(Char('b')), None);
    assert_eq!(board.mode, Mode::EditBase("~/base".into()));
    board.press(Backspace);
    board.press(Char('q'));
    board.press(Down);
    assert!(screen(&board, 100, 20).contains("Base folder: ~/basq"));
    assert_eq!(
        board.press(Enter),
        Some(Action::Base(root("ui"), "~/basq".into()))
    );
    assert_eq!(board.mode, Mode::Browse);
    board.press(Char('b'));
    assert_eq!(board.press(Esc), None);
    assert_eq!(board.mode, Mode::Browse);
}

#[test]
fn removal_needs_a_y() {
    for (key, action) in [
        (Char('y'), Some(Action::Remove(root("ui")))),
        (Enter, None),
        (Esc, None),
        (Char('n'), None),
    ] {
        let mut board = board();
        board.press(Char('x'));
        assert!(screen(&board, 100, 20).contains("to the Trash?"));
        assert_eq!(board.press(key), action);
        assert_eq!(board.mode, Mode::Browse);
    }
}

#[test]
fn an_empty_board_offers_only_what_works() {
    let mut empty = Dashboard::new(Vec::new(), None, Path::new(HOME));
    for key in [
        Enter,
        Char('l'),
        Char('u'),
        Char('c'),
        Char('b'),
        Char('x'),
        Char('d'),
        Up,
        Down,
    ] {
        assert_eq!(empty.press(key), None, "{key:?}");
        assert_eq!(empty.mode, Mode::Browse);
    }
    assert_eq!(empty.press(Char('n')), Some(Action::Add));
    let text = screen(&empty, 80, 20);
    assert!(text.contains("No folders yet.") && text.contains("0 folders"));
    assert!(!text.contains("sign in"));
}

#[test]
fn a_reload_keeps_the_place_and_the_known_accounts() {
    let mut board = board();
    board.selected = 2;
    board.reload(vec![folder("api", None), folder("new", None)]);
    assert_eq!(board.selected, 1);
    assert_eq!(board.folders[0].account, Some(account(true)));
    assert_eq!(board.folders[1].account, None);
    board.reload(Vec::new());
    assert_eq!(board.selected, 0);
}

#[test]
fn a_message_stays_until_the_next_key() {
    let mut board = board();
    board.message = Some(Ok("Signed in".into()));
    assert!(screen(&board, 100, 20).contains("Signed in"));
    board.message = Some(Err("It failed".into()));
    assert!(screen(&board, 100, 20).contains("It failed"));
    board.press(Down);
    assert!(board.message.is_none());
}

#[test]
fn everything_that_matters_is_on_screen_wide_and_narrow() {
    for (width, height) in [(120, 24), (80, 24), (60, 30), (40, 34)] {
        let text = screen(&board(), width, height);
        for part in [
            "claude-nest",
            "3 folders",
            "Folders",
            "api",
            "docs",
            "~/work/ui",
            "not signed in",
            "sign in",
            "quit",
        ] {
            assert!(text.contains(part), "{part} at {width}x{height}\n{text}");
        }
    }
    for (width, height) in [(10, 4), (1, 1), (200, 60)] {
        screen(&board(), width, height);
    }
}

#[test]
fn a_key_is_never_parted_from_its_word() {
    for width in 24..120 {
        let text = screen(&board(), width, 30);
        for pair in [
            "enter open",
            "l sign in",
            "b base",
            "c confine",
            "u update",
            "d doctor",
            "x remove",
            "n nest here",
            "q quit",
        ] {
            let fits = width >= 40
                || !matches!(
                    pair,
                    "n nest here" | "q quit" | "x remove" | "d doctor" | "u update"
                );
            assert!(!fits || text.contains(pair), "{pair} at {width}\n{text}");
        }
    }
}

#[test]
fn folders_of_one_name_are_told_apart() {
    let twin = |dir: &str| Folder {
        root: Path::new(HOME).join(dir).join("ui"),
        ..folder("ui", None)
    };
    let board = Dashboard::new(vec![twin("work"), twin("play")], None, Path::new(HOME));
    let text = screen(&board, 100, 20);
    assert!(
        text.contains("ui  ~/work") && text.contains("ui  ~/play"),
        "{text}"
    );
}

#[test]
fn enter_keeps_the_base_and_none_drops_it() {
    use claude_nest::ui::wizard::answer;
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
        "this folder has no nest. Run claude-nest init to install Claude into it"
    );
    assert_eq!(
        say(1),
        "this folder has no nest. There is one below:\n    cd ~/work/a\n  Or run claude-nest init to install Claude here"
    );
    let three = say(3);
    assert!(
        three.contains("The nearest are below:\n    cd ~/work/a\n    cd ~/work/b\n"),
        "{three}"
    );
    assert!(
        three.contains("    cd '/Users/x/work/my c'\n  Or run"),
        "{three}"
    );
    let five = say(5);
    assert!(
        five.contains("  and 2 more: claude-nest list\n") && !five.contains("work/d"),
        "{five}"
    );
}

#[test]
fn reports_say_what_is_set() {
    let home = Path::new(HOME);
    let mut registry = Registry::default();
    assert!(report::list(&registry, home).contains("claude-nest init"));
    registry.nests.insert(root("a"), Record::default());
    let config = NestConfig {
        base: Some("/Users/x/base".into()),
        confine: true,
        inherit: true,
        ..Default::default()
    };
    registry.nests.insert(
        root("longer"),
        Record {
            config: config.clone(),
            installed: None,
        },
    );
    let list = report::list(&registry, home);
    assert!(
        list.contains("~/work/a ")
            && list.contains("base ~/base")
            && list.contains("not installed")
    );
    let record = Record {
        config,
        installed: None,
    };
    let facts = report::facts(&record, None, home);
    let value = |label: &str| {
        facts
            .iter()
            .find(|(l, _)| *l == label)
            .map(|(_, v)| v.clone())
            .unwrap()
    };
    assert_eq!(value("Account"), "checking");
    assert_eq!(value("Base"), "~/base");
    assert_eq!(value("Files"), "this folder and the base only");
    assert_eq!(value("Parents"), "their CLAUDE.md is read");
    let settings = report::settings(&NestConfig::default(), home);
    assert!(settings.contains("channel") && settings.contains("stable"));
}
