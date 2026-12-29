use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use crate::support::*;
use envai::core::agent::AgentKind;
use envai::core::config::NestConfig;
use envai::core::folders::{Folders, Right, folders_in};
use envai::core::identity::{Identity, Login};
use envai::core::profile::{Kind, Profile};
use envai::core::registry::Record;
use envai::ui::dashboard::{Action, Dashboard, Here, Mode, Picker};
use envai::ui::listing::{Reason, Starts};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::KeyCode::{self, Char, Down, Enter, Esc, Left, Right as Inside, Up};

fn lists(read: &[&str], edit: &[&str]) -> Folders {
    let of = |list: &[&str]| list.iter().map(PathBuf::from).collect();
    Folders {
        read: of(read),
        edit: of(edit),
    }
}

#[test]
fn the_nearest_folder_above_says_unless_the_folder_itself_does() {
    let folders = lists(&["/a/b", "/both"], &["/a", "/both"]);
    let given = |dir: &str| folders.given(dir.as_ref());
    let inherited = |dir: &str| folders.inherited(dir.as_ref()).map(|(right, _)| right);
    assert_eq!(given("/a"), Some(Right::Edit));
    assert_eq!(given("/a/b"), Some(Right::Read));
    assert_eq!(given("/both"), Some(Right::Edit), "the wider one");
    assert_eq!((given("/a/c"), given("/")), (None, None));
    assert_eq!(inherited("/a"), None);
    assert_eq!(inherited("/a/b"), Some(Right::Edit));
    assert_eq!(inherited("/a/b/c/d"), Some(Right::Read));
    assert_eq!(inherited("/ab"), None);
    let (_, above) = folders.inherited("/a/b/c/d".as_ref()).unwrap();
    assert_eq!(above, Path::new("/a/b"));
}

#[test]
fn a_folder_is_on_one_list_and_the_lists_are_in_order() {
    let mut folders = lists(&["/b", "/x"], &["/d", "/x"]);
    folders.give("/x".as_ref(), Some(Right::Read));
    assert_eq!(folders, lists(&["/b", "/x"], &["/d"]));
    folders.give("/a".as_ref(), Some(Right::Read));
    folders.give("/c".as_ref(), Some(Right::Edit));
    assert_eq!(folders, lists(&["/a", "/b", "/x"], &["/c", "/d"]));
    folders.give("/b".as_ref(), None);
    folders.give("/d".as_ref(), None);
    assert_eq!(folders, lists(&["/a", "/x"], &["/c"]));
    let mut config = NestConfig::default();
    folders.clone().put_into(&mut config);
    assert_eq!(Folders::of(&config), folders);
    assert_eq!(config.allow_read, folders.read);
}

/// `~/work` with a few projects, the person in `~/work/app`.
fn world() -> World {
    let world = World::new();
    for dir in ["work/api/src", "work/web", "work/.hidden", "far"] {
        fs::create_dir_all(world.home.join(dir)).unwrap();
    }
    fs::write(world.home.join("work/file"), "").unwrap();
    symlink(world.home.join("far"), world.home.join("work/link")).unwrap();
    world
}

#[test]
fn only_real_folders_are_listed_and_by_name() {
    let world = world();
    let names = |dir: &str| -> Vec<_> {
        let found = folders_in(&world.home.join(dir)).into_iter();
        found
            .map(|dir| dir.file_name().unwrap().to_owned())
            .collect()
    };
    assert_eq!(names("work"), [".hidden", "api", "app", "web"]);
    assert!(names("gone").is_empty() && names("work/file").is_empty());
}

fn board(world: &World, read: &[&str], edit: &[&str], here: &str) -> Dashboard {
    let at = |list: &[&str]| list.iter().map(|dir| world.home.join(dir)).collect();
    let config = NestConfig {
        confine: true,
        allow_read: at(read),
        allow_edit: at(edit),
        ..Default::default()
    };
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
        record: Some(Record {
            agent: AgentKind::Claude,
            config,
            installed: None,
        }),
        folders: Default::default(),
        is_default: false,
    };
    let here = Here {
        dir: world.home.join(here),
        starts: vec![Starts {
            profile: profile.home.clone(),
            reason: Reason::Default,
        }],
    };
    Dashboard::new(vec![profile], here, &world.home)
}

fn press(board: &mut Dashboard, keys: &[KeyCode]) -> Option<Action> {
    keys.iter().map(|key| board.press(*key)).last().flatten()
}

fn picker(board: &Dashboard) -> &Picker {
    match board.mode.front() {
        Mode::Pick(picker) => picker,
        other => panic!("{other:?}"),
    }
}

fn screen(board: &Dashboard, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| board.draw(frame)).unwrap();
    let buffer = terminal.backend().buffer();
    let line = |y| (0..width).map(move |x| buffer[(x, y)].symbol());
    let lines = (0..height).map(|y| line(y).collect::<String>() + "\n");
    lines.collect()
}

/// The dialog alone, cut out of the settings it stands over: it takes 68 of
/// the 110 cells, in the middle.
fn dialog(board: &Dashboard) -> String {
    let text = screen(board, 110, 40);
    let cut = |line: &str| line.chars().skip(21).take(68).collect::<String>() + "\n";
    text.lines().map(cut).collect()
}

/// The folders open from their row in the settings.
fn open(board: &mut Dashboard) {
    assert_eq!(crate::settings::change(board, "allow-read"), None);
}

/// The rows of folders, without the frame.
fn rows(board: &Dashboard) -> Vec<String> {
    let text = dialog(board);
    let dialog = text.lines().skip_while(|line| !line.contains("may use"));
    let dialog = dialog.take_while(|line| !line.contains('╰'));
    let inside = dialog.filter_map(|line| line.split('│').nth(1));
    let rows = inside.map(|row| row.trim_end().trim_start_matches(['▌', ' ']));
    let marks = ["-  ", "edit ", "read ", "(edit)", "(read)"];
    rows.filter(|row| marks.iter().any(|mark| row.starts_with(mark)))
        .map(|row| row.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect()
}

/// The one under the cursor.
fn chosen(board: &Dashboard) -> String {
    let text = dialog(board);
    let row = text.lines().find(|line| line.contains("│▌")).unwrap();
    let row = row.split('▌').nth(1).unwrap().split('│').next().unwrap();
    row.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn it_opens_beside_the_person_and_stands_on_where_they_are() {
    let world = world();
    let mut board = board(&world, &[], &[], "work/app");
    open(&mut board);
    assert_eq!(
        rows(&board),
        [
            "- ~/work and all in it",
            "- api",
            "- app ◀ you are here",
            "- web"
        ]
    );
    assert_eq!(chosen(&board), "- app ◀ you are here");
}

#[test]
fn it_opens_where_the_folders_given_before_are() {
    let world = world();
    for (read, edit) in [(&["work/web"][..], &[][..]), (&["far"], &["work/web"])] {
        let mut board = board(&world, read, edit, "far");
        open(&mut board);
        assert!(rows(&board)[0].contains("~/work and"), "{:?}", rows(&board));
        assert!(chosen(&board).contains("~/work and"), "nothing to stand on");
    }
    let mut at_home = board(&world, &[], &[], "");
    open(&mut at_home);
    assert_eq!(rows(&at_home)[0], "- ~ and all in it ◀ you are here");
}

#[test]
fn space_gives_one_to_edit_then_to_read_then_takes_it_back() {
    let world = world();
    let mut board = board(&world, &[], &[], "work/app");
    open(&mut board);
    let app = world.home.join("work/app");
    for right in [Some(Right::Edit), Some(Right::Read), None] {
        assert_eq!(board.press(Char(' ')), None);
        assert_eq!(picker(&board).folders.given(&app), right);
    }
}

#[test]
fn the_folder_that_holds_everything_is_not_given_to_edit() {
    let world = world();
    let mut board = board(&world, &[], &[], "");
    open(&mut board);
    for right in [Some(Right::Read), None, Some(Right::Read)] {
        board.press(Char(' '));
        assert_eq!(picker(&board).folders.given(&world.home), right);
    }
    press(&mut board, &[Left, Char(' ')]);
    press(&mut board, &[Up; 9]);
    board.press(Char(' '));
    let above = world.home.parent().unwrap();
    let folders = &picker(&board).folders;
    assert_eq!(folders.given(above), Some(Right::Read));
    assert_eq!(folders.given(&world.home), None, "it was to read before");
}

#[test]
fn the_keys_move_in_and_out_and_stop_at_the_ends() {
    let world = world();
    let mut board = board(&world, &[], &[], "work/app");
    open(&mut board);
    press(&mut board, &[Down, Down, Down]);
    assert_eq!(chosen(&board), "- web");
    press(&mut board, &[Up, Char('k')]);
    assert_eq!(chosen(&board), "- api");
    press(&mut board, &[Char('j')]);
    assert!(chosen(&board).starts_with("- app"));
    press(&mut board, &[Up, Inside]);
    assert_eq!(rows(&board), ["- ~/work/api and all in it", "- src"]);
    assert_eq!(chosen(&board), "- ~/work/api and all in it");
    board.press(Inside);
    assert_eq!(rows(&board).len(), 2, "the first row is the folder itself");
    press(&mut board, &[Down, Char('l')]);
    assert_eq!(rows(&board), ["- ~/work/api/src and all in it"]);
    press(&mut board, &[Left, Char('h')]);
    assert_eq!(chosen(&board), "- api", "on the one that was left");
    press(&mut board, &[Up, Up, Up]);
    assert_eq!(chosen(&board), "- ~/work and all in it");
    press(&mut board, &[Left; 40]);
    assert_eq!(rows(&board)[0], "- / and all in it");
}

#[test]
fn what_comes_from_above_is_told_apart_from_what_was_given() {
    let world = world();
    let mut board = board(&world, &["work/api"], &["work/app"], "work/app");
    open(&mut board);
    press(&mut board, &[Up, Up, Char(' ')]);
    let expected = [
        "edit ~/work and all in it",
        "read api",
        "edit app ◀ you are here",
        "(edit) web",
    ];
    assert_eq!(rows(&board), expected);
    press(&mut board, &[Down, Down, Down]);
    assert_eq!(chosen(&board), "(edit) web as ~/work");
    press(&mut board, &[Up, Up, Inside, Down]);
    assert_eq!(chosen(&board), "(read) src as ~/work/api");
    press(&mut board, &[Up]);
    assert_eq!(chosen(&board), "read ~/work/api and all in it");
    press(&mut board, &[Char(' ')]);
    assert_eq!(chosen(&board), "(edit) ~/work/api as ~/work");
}

#[test]
fn a_hidden_folder_is_shown_only_when_it_was_given() {
    let world = world();
    let mut board = board(&world, &["work/.hidden"], &[], "work/app");
    open(&mut board);
    assert_eq!(rows(&board)[1], "read .hidden");
}

#[test]
fn enter_keeps_it_and_escape_drops_it() {
    let world = world();
    for (key, kept) in [(Enter, true), (Esc, false), (Char('q'), false)] {
        let mut board = board(&world, &["far"], &[], "work/app");
        open(&mut board);
        press(&mut board, &[Down, Char(' ')]);
        let folders = picker(&board).folders.clone();
        let action = board.press(key);
        let home = world.home.join(".claude-client");
        assert_eq!(action, kept.then_some(Action::Give(home, folders)));
        assert!(crate::settings::row(&board).starts_with("allow-read  "));
    }
}

#[test]
fn a_profile_with_no_settings_yet_has_no_folders() {
    let world = world();
    let mut board = board(&world, &["far"], &[], "work/app");
    board.rows.profiles[0].record = None;
    open(&mut board);
    assert_eq!(picker(&board).folders, Folders::default());
    board.rows.profiles[0].kind = Kind::Usual;
    board.mode = Mode::Browse;
    for name in ["allow-read", "allow-edit"] {
        assert!(
            !crate::settings::goes_to(&mut board, name),
            "it is left as it is"
        );
        board.mode = Mode::Browse;
    }
}

#[test]
fn the_screen_says_how_many_and_whether_they_count() {
    let world = world();
    let mut board = board(&world, &["far"], &["work/app", "work/api"], "work/app");
    open(&mut board);
    let off = "confine is off: all is open";
    let text = screen(&board, 110, 30);
    assert!(text.contains("Folders client may use"), "{text}");
    assert!(
        text.contains("2 to edit, 1 to read") && !text.contains(off),
        "{text}"
    );
    for keys in ["space edit, read or neither", "→ look inside", "← go up"] {
        assert!(text.contains(keys), "{text}");
    }
    assert!(text.contains("enter save") && !text.contains("new profile"));
    board.rows.profiles[0]
        .record
        .as_mut()
        .unwrap()
        .config
        .confine = false;
    assert!(screen(&board, 110, 70).contains(off));
    assert!(screen(&board, 40, 80).contains(off));
    board.rows.profiles[0].record = None;
    assert!(screen(&board, 110, 70).contains(off));
    press(&mut board, &[Esc, Esc]);
    let text = screen(&board, 110, 30);
    assert!(text.contains("? all keys"), "{text}");
}

#[test]
fn many_folders_scroll_and_long_names_keep_their_end() {
    let world = world();
    let long = format!("{}-the-end", "x".repeat(90));
    for n in 10..40 {
        fs::create_dir_all(world.home.join(format!("far/n{n}"))).unwrap();
    }
    fs::create_dir_all(world.home.join("far").join(&long)).unwrap();
    let mut board = board(&world, &[], &[], "far/n39");
    open(&mut board);
    // The dialog's own cells: the settings it stands over scroll as well.
    let screen = |board: &_, width, height| -> String {
        let text = screen(board, width, height);
        let cut = |line: &str| line.chars().skip(6).take(68).collect::<String>() + "\n";
        text.lines().map(cut).collect()
    };
    let text = screen(&board, 80, 16);
    assert!(text.contains("n39") && !text.contains("n10"), "{text}");
    assert!(text.contains('↑') && text.contains('↓'), "{text}");
    board.press(Down);
    let text = screen(&board, 80, 16);
    assert!(text.contains("-the-end") && text.contains('…'), "{text}");
    press(&mut board, &[Inside]);
    let text = screen(&board, 80, 16);
    assert!(!text.contains('↓'), "{text}");
    screen(&board, 10, 5);
}

/// A name can carry codes that clear the screen.
#[test]
fn a_name_reaches_the_screen_without_its_codes() {
    let world = world();
    fs::create_dir_all(world.home.join("work/b\u{202E}ad")).unwrap();
    let mut board = board(&world, &[], &[], "work/app");
    open(&mut board);
    assert!(rows(&board).contains(&"- b\u{FFFD}ad".to_owned()));
}
