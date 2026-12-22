//! What the parts of this skin show and leave out, drawn as a person has them.

use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier};

use super::SKIN;
use crate::core::profile::Profile;
use crate::core::room::list::RoomSummary;
use crate::core::talks::Talk;
use crate::ui::dashboard::skin::drawn::{board, draw, rows};
use crate::ui::dashboard::tones::Role;
use crate::ui::dashboard::{Dashboard, Depth};

mod table;

const WIDE: (u16, u16) = (128, 40);
const LEAST: (u16, u16) = (100, 30);

fn on(name: &str) -> Dashboard {
    let mut board = board(name, &SKIN, Depth::True);
    board.message = None;
    board
}

fn text(board: &Dashboard, size: (u16, u16)) -> Vec<String> {
    lines(&draw(board, size))
}

/// Its rows, the blanks that hold words together made plain.
fn lines(buffer: &Buffer) -> Vec<String> {
    let rows = rows(buffer).into_iter();
    rows.map(|row| row.replace('\u{a0}', " ")).collect()
}

/// The row that has `words`, and where in it they begin.
fn find(buffer: &Buffer, words: &str) -> Option<(u16, u16)> {
    lines(buffer).iter().zip(0..).find_map(|(row, y)| {
        let at = row.find(words)?;
        Some((row[..at].chars().count() as u16, y))
    })
}

fn colour_of(buffer: &Buffer, words: &str) -> Color {
    let at = find(buffer, words);
    buffer[at.unwrap_or_else(|| panic!("no {words}"))].fg
}

fn role(board: &Dashboard, role: Role) -> Color {
    board.look.paint.role(role)
}

fn with_profiles(count: usize, selected: usize) -> Dashboard {
    let mut board = on("browse");
    let like = board.rows.profiles[0].clone();
    board.rows.profiles = (0..count)
        .map(|n| Profile {
            name: format!("client-{n:02}"),
            home: format!("/made/up/{n}").into(),
            ..like.clone()
        })
        .collect();
    board.rows.offered.clear();
    board.rows.selected = selected;
    board
}

/// The rows the profiles' names stand on.
fn named(shown: &[String]) -> Vec<usize> {
    let has = |row: &String| row.contains("client-") && !row.contains("essions of");
    (0..shown.len()).filter(|n| has(&shown[*n])).collect()
}

#[test]
fn work_and_the_selection_are_told_by_shape_in_every_depth() {
    for depth in [Depth::None, Depth::Indexed, Depth::True] {
        let board = board("at-work", &SKIN, depth);
        let drawn = draw(&board, WIDE);
        let (x, y) = find(&drawn, "work ▪").expect("it is at work");
        assert_eq!(x, 3);
        assert_eq!(drawn[(0, y)].symbol(), "█");
        assert_eq!(drawn[(0, y + 1)].symbol(), "█");
        let (_, other) = find(&drawn, "main").unwrap();
        let bar = if depth == Depth::None { " " } else { "▌" };
        assert_eq!(drawn[(0, other)].symbol(), bar, "{depth:?}");
        let corner = if depth == Depth::None { " " } else { "◢" };
        assert_eq!(drawn[(WIDE.0 - 1, y + 1)].symbol(), corner, "{depth:?}");
        assert_eq!(drawn[(WIDE.0 - 1, other + 1)].symbol(), " ");
    }
}

#[test]
fn the_sessions_at_work_are_bright_and_this_one_is_said() {
    let board = on("at-work");
    let drawn = draw(&board, WIDE);
    let shown = lines(&drawn);
    let row = |words: &str| shown.iter().find(|row| row.contains(words)).unwrap();
    assert!(row("Sessions of work").contains("3 working"));
    assert!(row("Why does").starts_with("█ ▪") && row("Why does").contains("this session"));
    assert!(row("Add the").starts_with("  ▪") && row("Add the").contains(" now "));
    assert!(row("Translate").starts_with("  ▫"));
    assert!(row("h all history").starts_with("    h"));
    assert_eq!(colour_of(&drawn, "Add the"), role(&board, Role::Bright));
    assert_eq!(colour_of(&drawn, "Translate"), role(&board, Role::Text));
    assert_eq!(colour_of(&drawn, "runs 2.1"), board.look.paint.straw());
}

#[test]
fn a_restart_that_is_due_is_said_before_the_oldest_sessions_are_listed() {
    let mut board = on("at-work");
    let home = board.rows.current().unwrap().home.clone();
    let when = board.seen.now - std::time::Duration::from_secs(9000);
    let older = (0..6).map(|n| Talk {
        id: format!("older-{n}"),
        folder: "/made/up".into(),
        title: format!("Older work {n}"),
        when,
    });
    board.seen.recent.entry(home).or_default().extend(older);
    let mut heights = 0;
    for height in 20..40 {
        let shown = text(&board, (WIDE.0, height)).join("\n");
        if shown.contains("Sessions of work") {
            heights += 1;
            assert!(shown.contains("runs 2.1"), "{height}: {shown}");
            assert!(shown.contains("this session"), "{height}: {shown}");
        }
    }
    assert!(heights > 10, "{heights}");
}

#[test]
fn where_there_is_no_session_the_reason_is_said() {
    let mut board = on("browse");
    board.seen.live.clear();
    let home = board.rows.current().unwrap().home.clone();
    board.seen.recent.remove(&home);
    let looking = text(&board, WIDE).join("\n");
    assert!(
        looking.contains("Looking for its conversations"),
        "{looking}"
    );
    assert!(!looking.contains("working"), "{looking}");
    board.seen.recent.insert(home, Vec::new());
    let none = text(&board, WIDE).join("\n");
    assert!(none.contains("No conversations kept"), "{none}");
    assert!(none.contains("h all history"));
}

#[test]
fn an_agent_without_a_history_is_not_said_to_have_one() {
    let shown = text(&on("antigravity"), WIDE).join("\n");
    assert!(shown.contains("Sessions of antigravity"), "{shown}");
    assert!(!shown.contains("all history"), "{shown}");
}

#[test]
fn without_a_profile_its_page_stands_under_the_table() {
    let shown = text(&on("never-started"), WIDE).join("\n");
    assert!(!shown.contains("Sessions of"), "{shown}");
    assert!(
        shown.contains("Codex") && shown.contains("Limits"),
        "{shown}"
    );
    let page = "is installed but was never started, so it has no profile yet.";
    assert!(shown.contains(page), "{shown}");
}

fn rooms_of(board: &mut Dashboard) -> &mut Vec<RoomSummary> {
    board.seen.rooms.rows.as_mut().unwrap()
}

#[test]
fn a_room_says_whose_turn_it_is_or_what_it_decided() {
    let mut board = on("at-work");
    let paint = board.look.paint;
    let drawn = draw(&board, WIDE);
    for waits in ["Waiting on Lin · round 2", "Summary owed by Ada"] {
        let (x, y) = find(&drawn, waits).unwrap();
        assert_eq!(drawn[(x, y)].fg, paint.accent(), "{waits}");
        assert_eq!(drawn[(x - 2, y)].fg, paint.accent(), "{waits}: its bar");
    }
    let (x, y) = find(&drawn, "Call it perch").unwrap();
    assert_eq!(drawn[(x, y)].fg, role(&board, Role::Text));
    assert_eq!(drawn[(x - 2, y)].fg, role(&board, Role::Track));
    assert!(lines(&drawn)[usize::from(y) + 1].contains("Everyone agreed"));

    let of = |room: &RoomSummary| room.name == "naming.2";
    rooms_of(&mut board).retain(of);
    rooms_of(&mut board)[0].details.as_mut().unwrap().decision = None;
    let undecided = text(&board, WIDE);
    let y = undecided
        .iter()
        .position(|row| row.contains("naming.2"))
        .unwrap();
    assert!(undecided[y + 1].contains("Everyone agreed"));
    rooms_of(&mut board)[0].details = Err("broken".into());
    let broken = text(&board, WIDE);
    assert!(broken[y].contains("naming.2") && broken[y + 1].contains("cannot be read"));
}

#[test]
fn only_whole_rooms_are_shown_and_the_ones_that_wait_first() {
    let shown = text(&on("at-work"), LEAST).join("\n");
    assert!(
        shown.contains("▌ search") && shown.contains("▌ storage"),
        "{shown}"
    );
    assert!(!shown.contains("▌ naming.2"), "{shown}");
    let mut board = on("at-work");
    let mut lines_of = std::collections::BTreeSet::new();
    for height in LEAST.1..60 {
        let drawn = draw(&board, (WIDE.0, height));
        let lines = match find(&drawn, "▌ naming.2") {
            Some((x, y)) => (y..height)
                .take_while(|y| drawn[(x, *y)].symbol() == "▌")
                .count(),
            None => 0,
        };
        lines_of.insert(lines);
    }
    assert_eq!(lines_of, [0, 3].into(), "none of it or all of it");
    rooms_of(&mut board)[0].name = "a-name-too-long-for-the-place-it-has".repeat(3);
    let long = text(&board, LEAST);
    assert!(long.iter().all(|row| row.chars().count() == 100));
    for no_rooms in [None, Some(Vec::new())] {
        board.seen.rooms.rows = no_rooms;
        let shown = text(&board, WIDE).join("\n");
        assert!(!shown.contains("what was decided"), "{shown}");
    }
}

#[test]
fn a_room_brings_no_code_of_the_terminal_to_the_screen() {
    let mut board = on("at-work");
    let room = &mut rooms_of(&mut board)[0];
    room.name = "a\u{1b}[31mb".into();
    if let Ok(details) = &mut room.details {
        details.decision = Some("c\u{202e}d\u{7}".into());
    }
    let drawn = draw(&board, WIDE);
    let bad = |c: char| c.is_control() || ('\u{202a}'..='\u{202e}').contains(&c);
    assert!(!drawn.content.iter().any(|cell| cell.symbol().contains(bad)));
}

#[test]
fn the_logo_stands_from_its_size_and_below_it_the_name_on_a_slab() {
    let board = on("at-work");
    for (size, has_logo) in [((100, 30), true), ((99, 30), false), ((100, 29), false)] {
        let shown = text(&board, size);
        assert_eq!(shown[1].contains("██▀▀▀▀"), has_logo, "{size:?}");
        assert_eq!(shown[0].starts_with(" envai ◤"), !has_logo, "{size:?}");
        assert!(
            shown.iter().take(5).any(|row| row.contains("10:00")),
            "{size:?}"
        );
        assert!(
            shown.iter().take(5).any(|row| row.contains("~/shop")),
            "{size:?}"
        );
    }
    let mut board = board;
    board.seen.utc_offset = None;
    assert!(!text(&board, WIDE)[..5].join("").contains("10:00"));
}

#[test]
fn what_is_new_stands_beside_the_folder_and_three_begin_over_it() {
    let mut board = on("news");
    let at = |board: &Dashboard, words: &str| {
        let shown = text(board, WIDE);
        shown.iter().position(|row| row.contains(words))
    };
    assert_eq!(at(&board, "is out"), Some(1), "beside the folder");
    assert_eq!(at(&board, "~/shop"), Some(1));
    board.rows.here.dir = format!("/a{}/its-end", "/long".repeat(30)).into();
    let beside = &text(&board, WIDE)[1];
    let (folder, notice) = beside.split_once("its-end  ").expect(beside);
    assert!(
        folder.contains('…') && notice.contains("is out"),
        "{beside}"
    );
    board.seen.rooms.rows = on("at-work").seen.rooms.rows.take();
    assert_eq!(
        at(&board, "is out"),
        Some(0),
        "one more than there are lines"
    );
    assert_eq!(at(&board, "awaiting summary"), Some(2));
    assert_eq!(at(&board, "10:00"), Some(3));
}

#[test]
fn the_table_stands_only_where_it_has_room() {
    let has_table = |size| text(&on("at-work"), size).join("").contains("resets in  ");
    assert!(has_table((100, 30)));
    assert!(!has_table((99, 40)), "too narrow");
    assert!(has_table((100, 22)));
    assert!(!has_table((100, 16)), "too low");
    let small = text(&on("at-work"), (100, 16)).join("\n");
    assert!(small.contains("work"), "{small}");
}

#[test]
fn a_heading_without_colour_is_turned_round_and_never_a_blank() {
    let drawn = draw(&board("at-work", &SKIN, Depth::None), WIDE);
    let (x, y) = find(&drawn, "Sessions of work").unwrap();
    assert!(drawn[(x, y)].modifier.contains(Modifier::REVERSED));
}
