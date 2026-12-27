//! Who is at work, and what was said before, on the screen.
mod support;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use envai::core::agent::AgentKind;
use envai::core::identity::Identity;
use envai::core::profile::{Kind, Profile};
use envai::core::sessions::{Live, Session};
use envai::ui::ago::since;
use envai::ui::dashboard::{Action, Dashboard, Here, Mode};
use envai::ui::listing::{self, Reason, Starts};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::KeyCode::{Char, Down, Enter, Esc, Up};
use support::*;

const NOW: u64 = 1_800_000_000;

fn now() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(NOW)
}

fn profile(world: &World, name: &str, kind: Kind) -> Profile {
    Profile {
        agent: AgentKind::Claude,
        name: name.into(),
        kind,
        home: world.home.join(name),
        identity: Identity::default(),
        record: None,
        folders: Default::default(),
        is_default: false,
    }
}

fn starts(world: &World) -> Starts {
    Starts {
        profile: world.home.join("usual"),
        reason: Reason::Default,
    }
}

fn board(world: &World) -> Dashboard {
    console::set_colors_enabled(false);
    let list = vec![
        profile(world, "usual", Kind::Usual),
        profile(world, "work", Kind::Found),
    ];
    let here = Here {
        dir: world.root(),
        starts: vec![starts(world)],
    };
    let mut board = Dashboard::new(list, here, &world.home);
    board.seen.now = now();
    board
}

fn session(id: &str, folder: PathBuf, seconds_ago: u64) -> Session {
    Session {
        id: id.into(),
        folder,
        since: (NOW - seconds_ago) * 1000,
        status: Some("busy".into()),
        from: None,
        version: None,
        restarts_into: None,
    }
}

fn screen(board: &Dashboard, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| board.draw(frame)).unwrap();
    let buffer = terminal.backend().buffer();
    let line = |y| (0..width).map(move |x| buffer[(x, y)].symbol());
    let lines = (0..height).map(|y| line(y).collect::<String>());
    lines.collect::<Vec<_>>().join("\n")
}

/// A conversation in `folder`, so long before now.
fn said(world: &World, profile: &str, id: &str, folder: &Path, text: &str, hours: u64) {
    let line = serde_json::json!({
        "type": "user", "cwd": folder, "message": {"content": text},
    });
    let path = format!("{profile}/projects/x/{id}.jsonl");
    let path = world.write(&path, &line.to_string());
    let file = fs::File::options().write(true).open(path).unwrap();
    let at = now() - Duration::from_secs(hours * 3600);
    file.set_modified(at).unwrap();
}

#[test]
fn time_is_told_in_words() {
    let words = |secs| since(now() - Duration::from_secs(secs), now());
    assert_eq!(words(0), "under a minute");
    assert_eq!(words(59), "under a minute");
    assert_eq!(words(60), "1\u{a0}min");
    assert_eq!(words(3599), "59\u{a0}min");
    assert_eq!(words(3600), "1\u{a0}h");
    assert_eq!(words(7500), "2\u{a0}h 5\u{a0}min");
    assert_eq!(words(86400), "1\u{a0}d");
    assert_eq!(words(86400 * 3 + 3600 * 4 + 60), "3\u{a0}d 4\u{a0}h");
    let ahead = now() + Duration::from_secs(60);
    assert_eq!(
        since(ahead, now()),
        "under a minute",
        "the clock was set back"
    );
}

#[test]
fn who_is_at_work_is_on_the_screen() {
    let world = World::new();
    let mut board = board(&world);
    board.seen.remember(world.home.join("usual"), vec![]);
    let idle = screen(&board, 110, 40);
    assert!(
        idle.contains("No conversations kept") && !idle.contains("● work"),
        "{idle}"
    );
    let sessions = vec![
        session("a", world.root(), 7500),
        Session {
            status: None,
            from: Some("desktop app"),
            ..session("b", world.home.join("work/api"), 60)
        },
    ];
    board.seen.live = Live::from([(world.home.join("work"), sessions)]);
    let of_another = screen(&board, 110, 40);
    assert!(
        of_another.contains("● work"),
        "a dot says it has sessions\n{of_another}"
    );
    assert!(!of_another.contains("desktop app"), "{of_another}");
    board.rows.selected = 1;
    let shown = screen(&board, 150, 40);
    let line = |part: &str| {
        shown
            .lines()
            .find(|line| line.contains(part))
            .unwrap_or_else(|| panic!("{part}\n{shown}"))
            .to_owned()
    };
    let two_hours = line("● 2\u{a0}h");
    assert!(
        two_hours.contains("untitled")
            && two_hours.contains("~/work/app")
            && two_hours.contains("terminal"),
        "{shown}"
    );
    let a_minute = line("● 1\u{a0}min");
    assert!(
        a_minute.contains("~/work/api") && a_minute.contains("desktop app"),
        "{shown}"
    );
    assert!(
        shown.find("● 1\u{a0}min") < shown.find("● 2\u{a0}h"),
        "the newest first\n{shown}"
    );
}

#[test]
fn a_narrow_panel_never_wraps_a_number_apart_from_its_unit() {
    let world = World::new();
    let mut board = board(&world);
    let long = session(
        "c",
        world.home.join("work/layercrm-monorepo"),
        86400 + 9 * 3600,
    );
    board.seen.live = Live::from([(world.home.join("work"), vec![long])]);
    board.rows.selected = 1;
    for width in 44..=110 {
        let shown = screen(&board, width, 40);
        let cut = shown.lines().find(|line| {
            let after_list = line
                .chars()
                .skip(if width >= 100 { 30 } else { 0 })
                .collect::<String>();
            after_list
                .trim_end()
                .ends_with(|c: char| c.is_ascii_digit())
        });
        assert!(
            cut.is_none(),
            "at {width} columns a number ends a line: {cut:?}\n{shown}"
        );
    }
}

#[test]
fn the_list_says_who_is_at_work() {
    let world = World::new();
    console::set_colors_enabled(false);
    let profiles = [
        profile(&world, "usual", Kind::Usual),
        profile(&world, "work", Kind::Found),
    ];
    let live = Live::from([(world.home.join("work"), vec![session("a", world.root(), 0)])]);
    let listed = listing::list(
        &profiles,
        &[starts(&world)],
        &live,
        &Default::default(),
        &world.home,
        200,
    );
    let at_work: Vec<_> = listed.lines().filter(|l| l.contains('▶')).collect();
    assert_eq!(at_work.len(), 1, "{listed}");
    assert!(at_work[0].starts_with("  ▶ ~/work/app, ") && at_work[0].ends_with(", busy"));
    let json = listing::json(&profiles, &live);
    assert_eq!(json[0]["running"], serde_json::json!([]));
    assert_eq!(json[1]["running"][0]["id"], "a");
    assert_eq!(
        json[1]["running"][0]["folder"],
        world.root().to_str().unwrap()
    );
}

#[test]
fn a_conversation_is_gone_on_with_where_it_was() {
    let world = World::new();
    let mut board = board(&world);
    board.rows.selected = 1;
    said(&world, "work", "a", &world.root(), "first", 1);
    said(&world, "work", "b", &world.root(), "second", 26);
    assert_eq!(board.press(Char('h')), None);
    let shown = screen(&board, 100, 24);
    assert!(shown.contains(" Conversations of work "), "{shown}");
    assert!(
        shown.contains(" 1 of 2  ~/work/app  1\u{a0}h ago"),
        "{shown}"
    );
    assert!(
        shown.contains("▌    1\u{a0}h  first"),
        "one line a conversation: {shown}"
    );
    assert!(shown.contains("  1\u{a0}d  second") && shown.contains("enter resume"));
    let first = shown
        .lines()
        .find(|line| line.contains("▌    1\u{a0}h  first"))
        .unwrap();
    assert!(
        first.ends_with(" app  │ "),
        "its folder's name on its line: {first}"
    );
    let lines: Vec<_> = shown.lines().collect();
    let at = lines
        .iter()
        .position(|line| line.contains("1\u{a0}h  first"))
        .unwrap();
    let blank = lines[at + 1].trim_matches([' ', '│']).is_empty();
    assert!(
        blank && lines[at + 2].contains("1\u{a0}d  second"),
        "a blank line between: {shown}"
    );
    assert_eq!(board.press(Down), None);
    let shown = screen(&board, 100, 24);
    assert!(
        shown.contains(" 2 of 2  ~/work/app  1\u{a0}d 2\u{a0}h ago"),
        "{shown}"
    );
    assert_eq!(board.press(Up), None);
    for key in [Up, Down, Down, Char('x')] {
        assert_eq!(board.press(key), None);
    }
    let Some(Action::Resume(home, talk)) = board.press(Enter) else {
        panic!("it goes on")
    };
    assert_eq!(home, world.home.join("work"));
    assert_eq!((talk.id.as_str(), talk.folder), ("b", world.root()));
    assert_eq!(board.mode, Mode::Browse);
    board.press(Char('h'));
    for key in [Char('j'), Char('j'), Char('k')] {
        board.press(key);
    }
    assert!(matches!(board.press(Enter), Some(Action::Resume(_, talk)) if talk.id == "a"));
    for key in [Esc, Char('q')] {
        board.press(Char('h'));
        assert_eq!(board.press(key), None);
        assert_eq!(board.mode, Mode::Browse);
    }
}

#[test]
fn the_usual_one_has_its_conversations_too() {
    let world = World::new();
    let mut board = board(&world);
    board.press(Char('h'));
    assert_eq!(board.mode, Mode::Browse);
    let said_so = board.message.clone().unwrap().unwrap();
    assert!(said_so.contains("no conversations"), "{said_so}");
    said(&world, "usual", "a", &world.root(), "first", 1);
    board.press(Char('h'));
    assert!(matches!(board.press(Enter), Some(Action::Resume(..))));
}

#[test]
fn one_that_is_open_or_has_no_folder_is_not_gone_on_with() {
    let world = World::new();
    let mut board = board(&world);
    said(&world, "usual", "a", &world.root(), "first", 1);
    said(&world, "usual", "b", &world.home.join("gone"), "second", 2);
    said(&world, "usual", "c", &world.home, "third", 3);
    let sessions = vec![session("a", world.root(), 1)];
    board.seen.live = Live::from([(world.home.join("usual"), sessions)]);
    board.press(Char('h'));
    let shown = screen(&board, 100, 24);
    assert!(shown.contains("~/work/app  1\u{a0}h ago  open now, in another window"));
    let row = |of: &str| {
        shown
            .lines()
            .find(|line| line.contains(of))
            .unwrap()
            .to_owned()
    };
    let (first, second, third) = (row(" first "), row(" second "), row(" third "));
    assert!(first.contains(" app   open  │"), "{shown}");
    assert!(second.contains(" gone  gone  │"), "{shown}");
    assert!(
        third.contains(" ~           │"),
        "a closed one keeps the column: {shown}"
    );
    let column = |line: &str, of: &str| line[..line.find(of).unwrap()].chars().count();
    assert_eq!(
        column(&first, " app "),
        column(&second, " gone "),
        "{shown}"
    );
    assert_eq!(column(&first, " app "), column(&third, " ~ "), "{shown}");
    assert!(
        shown.contains("esc close") && !shown.contains("q quit"),
        "{shown}"
    );
    board.press(Down);
    assert!(screen(&board, 100, 24).contains("~/gone  2\u{a0}h ago  the folder is gone"));
    board.press(Up);
    assert_eq!(board.press(Enter), None);
    assert!(
        board
            .message
            .clone()
            .unwrap()
            .unwrap_err()
            .contains("open already")
    );
    assert!(matches!(board.mode, Mode::Talk(_)));
    board.press(Down);
    assert_eq!(board.message, None);
    assert_eq!(board.press(Enter), None);
    assert!(board.message.clone().unwrap().unwrap_err().contains("gone"));
    board.press(Esc);
    assert_eq!((board.message, board.mode), (None, Mode::Browse));
}

#[test]
fn many_are_scrolled_and_a_long_title_gives_way() {
    let world = World::new();
    let mut board = board(&world);
    for n in 0..60 {
        let text = format!("{n:02} {}", "long ".repeat(30));
        said(&world, "usual", &format!("t{n}"), &world.root(), &text, n);
    }
    board.press(Char('h'));
    let shown = screen(&board, 60, 20);
    assert!(shown.contains("00 long") && shown.contains('…') && shown.contains('↓'));
    for _ in 0..70 {
        board.press(Down);
    }
    let shown = screen(&board, 60, 20);
    assert!(shown.contains("49 long"), "fifty of them: {shown}");
}
