//! The groups of a profile in the dashboard.

#[path = "support/settings.rs"]
mod settings;
mod support;

use std::fs;
use std::path::PathBuf;

use envai::core::agent::AgentKind;
use envai::core::config::NestConfig;
use envai::core::folders::Folders;
use envai::core::identity::{Identity, Login};
use envai::core::profile::{Kind, Profile};
use envai::core::registry::Record;
use envai::ui::dashboard::{Action, Dashboard, Field, Here, Mode, Question};
use envai::ui::listing::{Reason, Starts};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::KeyCode;
use ratatui::crossterm::event::KeyCode::*;
use support::*;

fn world() -> World {
    let world = World::new();
    for dir in ["work/api", "work/web", "docs"] {
        fs::create_dir_all(world.home.join(dir)).unwrap();
    }
    world
}

/// `back` is `~/work/api`, with `~/docs` to read, `site` is `~/work/web`.
fn two(world: &World) -> NestConfig {
    let at = |dir: &str| vec![world.home.join(dir)];
    let back = Folders {
        read: at("docs"),
        edit: at("work/api"),
    };
    let site = Folders {
        read: vec![],
        edit: at("work/web"),
    };
    NestConfig {
        confine: true,
        groups: [("back".into(), back), ("site".into(), site)].into(),
        ..Default::default()
    }
}

fn board(world: &World, config: Option<NestConfig>) -> Dashboard {
    let profile = Profile {
        agent: AgentKind::Claude,
        name: "client".into(),
        kind: Kind::Made,
        home: world.home.join(".claude-client"),
        identity: Identity {
            login: Login::Held,
            email: None,
            plan: None,
            company: None,
        },
        record: config.map(|config| Record {
            agent: AgentKind::Claude,
            config,
            installed: None,
        }),
        folders: Default::default(),
        is_default: false,
    };
    let here = Here {
        dir: world.root(),
        starts: vec![Starts {
            profile: profile.home.clone(),
            reason: Reason::Default,
        }],
    };
    Dashboard::new(vec![profile], here, &world.home)
}

fn board_without(world: &World) -> Dashboard {
    board(world, Some(NestConfig::default()))
}

fn press(board: &mut Dashboard, keys: &[KeyCode]) -> Option<Action> {
    keys.iter().map(|key| board.press(*key)).last().flatten()
}

fn type_in(board: &mut Dashboard, text: &str) -> Option<Action> {
    for sign in text.chars() {
        assert_eq!(board.press(Char(sign)), None);
    }
    board.press(Enter)
}

fn screen(board: &Dashboard) -> String {
    let mut terminal = Terminal::new(TestBackend::new(110, 40)).unwrap();
    terminal.draw(|frame| board.draw(frame)).unwrap();
    let buffer = terminal.backend().buffer();
    let line = |y| (0..110).map(move |x| buffer[(x, y)].symbol());
    (0..40)
        .map(|y| line(y).collect::<String>() + "\n")
        .collect()
}

/// The groups open from their row in the settings.
fn open(board: &mut Dashboard) {
    assert_eq!(settings::change(board, "folder groups"), None);
}

/// Back in the settings, on the row the groups were opened from.
fn is_back(board: &Dashboard) -> bool {
    settings::row(board).starts_with("folder groups  ") && board.mode.front() == &board.mode
}

/// The name the cursor is on.
fn chosen(board: &Dashboard) -> String {
    let text = screen(board);
    // The dialog alone, cut out of the settings it stands over: it takes 68
    // of the 110 cells, in the middle.
    let cut = |line: &str| line.chars().skip(21).take(68).collect::<String>();
    let mut dialog = text.lines().map(cut);
    let row = dialog.find(|line| line.contains("│▌")).unwrap();
    // The dialog's own row, up to its right border: what stands beside the
    // dialog (a heading's rule) is not the choice.
    let inside = row.split('▌').nth(1).unwrap();
    inside.split('│').next().unwrap().trim().into()
}

fn client(world: &World) -> PathBuf {
    world.home.join(".claude-client")
}

#[test]
fn the_list_shows_what_each_one_gives() {
    let world = world();
    let mut board = board(&world, Some(two(&world)));
    assert!(screen(&board).contains("Files     only this folder and its groups"));
    assert!(screen(&board).contains("Groups    back: ~/work/api; to read ~/docs"));
    open(&mut board);
    let text = screen(&board);
    for part in [
        "Groups of client",
        "~/work/api, ~/docs (read)",
        "n new group",
        "x forget",
    ] {
        assert!(text.contains(part), "{part}\n{text}");
    }
    assert!(!text.contains("confine is off"), "{text}");
    assert_eq!(chosen(&board), "back");
    press(&mut board, &[Down, Char('j'), Down]);
    assert_eq!(chosen(&board), "site");
    press(&mut board, &[Up]);
    assert_eq!(chosen(&board), "back");
    press(&mut board, &[Char('k'), Char('z')]);
    assert_eq!(chosen(&board), "back");
    for key in [Esc, Char('q')] {
        board.mode = Mode::Browse;
        open(&mut board);
        assert_eq!(board.press(key), None);
        assert!(is_back(&board));
    }
}

#[test]
fn it_says_when_nothing_is_held() {
    let world = world();
    let loose = NestConfig {
        confine: false,
        ..two(&world)
    };
    let mut board = board(&world, Some(loose));
    assert!(!screen(&board).contains("Groups"), "they give nothing then");
    open(&mut board);
    assert!(screen(&board).contains("confine is off: all is open"));
}

#[test]
fn the_folders_of_one_are_chosen_as_those_of_the_profile() {
    let world = world();
    let mut board = board(&world, Some(two(&world)));
    open(&mut board);
    let text = screen(&board);
    assert!(
        text.contains("esc close") && !text.contains("q quit"),
        "{text}"
    );
    press(&mut board, &[Down, Enter]);
    let text = screen(&board);
    assert!(text.contains("Folders of the group site"), "{text}");
    assert!(
        text.contains("esc cancel") && !text.contains("q quit"),
        "{text}"
    );
    assert!(text.contains("A session in an edit folder may use them all"));
    assert!(text.contains("1 to edit, 0 to read"), "{text}");
    let Mode::Pick(picker) = board.mode.front() else {
        panic!("{:?}", board.mode)
    };
    let mut folders = picker.folders.clone();
    assert_eq!(folders, two(&world).groups["site"]);
    press(&mut board, &[Home; 1]);
    press(&mut board, &[Up; 9]);
    press(&mut board, &[Down, Char(' ')]);
    folders.give(
        &world.home.join("work/api"),
        Some(envai::core::folders::Right::Edit),
    );
    let action = board.press(Enter);
    let group = Action::Group(client(&world), "site".into(), folders.clone());
    assert_eq!(action, Some(group.clone()));
    board.answer(&group, Err("it could let itself out".into()));
    let Mode::Pick(picker) = board.mode.front() else {
        panic!("{:?}", board.mode)
    };
    assert_eq!(picker.folders, folders, "what was chosen is not lost");
    assert_eq!(board.press(Enter), Some(group.clone()), "and whose it is");
    board.answer(&group, Ok("site: ~/work/web".into()));
    assert!(is_back(&board));
}

#[test]
fn escape_leaves_a_group_as_it_was() {
    let world = world();
    let mut board = board(&world, Some(two(&world)));
    open(&mut board);
    assert_eq!(press(&mut board, &[Enter, Char(' '), Esc]), None);
    assert_eq!(chosen(&board), "back");
    press(&mut board, &[Down, Enter, Esc]);
    assert_eq!(chosen(&board), "site", "on the one that was left");
    let mut board = board_without(&world);
    open(&mut board);
    press(&mut board, &[Char('a'), Enter, Esc]);
    assert!(is_back(&board), "there is no list yet");
}

#[test]
fn the_first_one_is_named_at_once() {
    let world = world();
    for config in [None, Some(NestConfig::default())] {
        let mut board = board(&world, config);
        open(&mut board);
        assert_eq!(
            board.mode.front(),
            &Mode::Type(Field::NewGroup, String::new())
        );
        assert_eq!(type_in(&mut board, "a b"), None);
        assert!(screen(&board).contains("'a b' is not one"));
        assert_eq!(
            board.mode.front(),
            &Mode::Type(Field::NewGroup, "a b".into())
        );
        press(&mut board, &[Backspace, Backspace]);
        assert_eq!(type_in(&mut board, "pi"), None);
        assert!(screen(&board).contains("Folders of the group api"));
        assert_eq!(board.press(Enter), None, "it would count nowhere");
        assert!(screen(&board).contains("Give it a folder to edit: press space on one"));
        assert!(screen(&board).contains("Folders of the group api"));
        press(&mut board, &[Char(' ')]);
        assert!(
            !screen(&board).contains("Give it a folder"),
            "the next key in the list takes the word away"
        );
        let folders = Folders {
            read: vec![],
            edit: vec![world.root()],
        };
        let group = Action::Group(client(&world), "api".into(), folders);
        assert_eq!(board.press(Enter), Some(group));
    }
}

#[test]
fn another_one_is_made_from_the_list() {
    let world = world();
    let mut board = board(&world, Some(two(&world)));
    open(&mut board);
    press(&mut board, &[Char('n')]);
    assert_eq!(
        board.mode.front(),
        &Mode::Type(Field::NewGroup, String::new())
    );
    type_in(&mut board, "site");
    assert!(
        screen(&board).contains("1 to edit, 0 to read"),
        "a name that is taken leads to the one that has it"
    );
}

#[test]
fn one_is_forgotten_only_after_a_question() {
    let world = world();
    for (key, done) in [(Char('y'), true), (Char('n'), false), (Esc, false)] {
        let mut board = board(&world, Some(two(&world)));
        open(&mut board);
        press(&mut board, &[Down, Char('x')]);
        assert_eq!(
            board.mode.front(),
            &Mode::Confirm(Question::Ungroup("site".into()))
        );
        assert!(screen(&board).contains("site"), "{}", screen(&board));
        let forget = Action::Ungroup(client(&world), "site".into());
        assert_eq!(board.press(key), done.then_some(forget));
        assert_eq!(matches!(board.mode.front(), Mode::Groups(_)), !done);
        assert_eq!(is_back(&board), done);
    }
}

#[test]
fn the_usual_claude_has_no_groups() {
    let world = world();
    let mut board = board(&world, None);
    board.rows.profiles[0].kind = Kind::Usual;
    assert!(!settings::goes_to(&mut board, "folder groups"));
}
