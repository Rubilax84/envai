//! The list of what every profile works on.

use std::time::Duration;

use ratatui::style::Modifier;

use super::*;
use crate::core::sessions::Session;
use crate::core::talks::Talk;

/// The lines of the list, without the rooms beside them.
fn listed(board: &Dashboard, size: (u16, u16)) -> Vec<String> {
    let shown = text(board, size);
    let from = row_of(&shown, "Work  all") + 2;
    let to = row_of(&shown, " enter ");
    let end = shown[from - 2].find("Rooms").unwrap_or(usize::MAX);
    let left = |row: &String| row.chars().take(end).collect::<String>();
    shown[from..to]
        .iter()
        .map(|row| left(row).trim_end().to_owned())
        .collect()
}

/// The session of `work` that runs an older Claude.
fn due() -> Session {
    let mut board = on("at-work");
    let home = board.rows.profiles[1].home.clone();
    board.seen.live.remove(&home).unwrap().remove(0)
}

fn add_talks(board: &mut Dashboard, n: usize, count: u64) {
    let now = board.seen.now;
    let talks = (0..count).map(|n| Talk {
        id: format!("older-{n}"),
        folder: "/made/up".into(),
        title: format!("Older work {n}"),
        when: now - Duration::from_secs(90_000 + n),
    });
    let home = board.rows.profiles[n].home.clone();
    board.seen.recent.entry(home).or_default().extend(talks);
}

#[test]
fn the_sessions_of_all_are_listed_newest_first_with_the_hue_of_their_profile() {
    let board = on("at-work");
    let drawn = draw(&board, WIDEST);
    let paint = board.look.paint;
    let shown = lines(&drawn);
    let first = row_of(&shown, "Add the storefront");
    let titles = [
        ("Add the storefront cart badge", 1, "working"),
        ("Why does the invoice total round twice", 1, "this session"),
        ("untitled", 2, "working"),
        ("Review the order board migration", 1, "working"),
        ("Translate the help pages", 1, "1 d"),
    ];
    let (bright, text) = (role(&board, Role::Bright), role(&board, Role::Text));
    for (y, (title, of, age)) in (first..).zip(titles) {
        let row = &shown[y];
        assert!(row.starts_with(&format!("  ▌ {title}  ")), "{row}");
        assert!(row.contains(&format!(" {age}")), "{row}");
        let y = y as u16;
        assert_eq!(drawn[(2, y)].fg, paint.hue(of), "{title}");
        let is_live = age != "1 d";
        let wanted = if is_live { bright } else { text };
        assert_eq!(drawn[(4, y)].fg, wanted, "{title}");
        let age = colour_of(&drawn, age);
        assert_eq!(age, if is_live { paint.moss() } else { paint.label() });
    }
    assert_eq!(colour_of(&drawn, "~/docs"), paint.label());
}

#[test]
fn only_this_session_stands_on_a_ground_a_cell_wider_than_the_list() {
    let board = on("at-work");
    let drawn = draw(&board, WIDEST);
    let this = row_of(&lines(&drawn), "this session") as u16;
    let ground = role(&board, Role::Selected);
    let end = lines(&drawn)[usize::from(this)]
        .find("this session")
        .unwrap();
    let end = lines(&drawn)[usize::from(this)][..end].chars().count() as u16 + 12;
    for y in this - 1..=this + 1 {
        let on_it: Vec<_> = (0..WIDEST.0)
            .filter(|x| drawn[(*x, y)].bg == ground)
            .collect();
        let wanted: Vec<_> = match y == this {
            true => (1..=end).collect(),
            false => Vec::new(),
        };
        assert_eq!(on_it, wanted, "{y}");
        let is_bold = drawn[(4, y)].modifier.contains(Modifier::BOLD);
        assert_eq!(is_bold, y == this, "{y}");
    }
}

#[test]
fn a_profile_is_named_where_its_hue_does_not_tell_it() {
    let first = |board: &Dashboard| listed(board, WIDE)[0].clone();
    let count = |count| {
        let mut board = with_profiles(count, 0);
        add_talks(&mut board, 1, 1);
        first(&board)
    };
    assert!(count(8).starts_with("  ▌ Older work 0  "), "{}", count(8));
    let named = "  ▌ client-01    Older work 0  ";
    assert!(count(9).starts_with(named), "{}", count(9));
    let mut plain = board("browse", &SKIN, Depth::None);
    plain.message = None;
    let row = first(&plain);
    assert!(row.starts_with("    work         Translate"), "{row}");
}

#[test]
fn restarts_that_are_due_are_said_with_the_profile_and_from_the_third_counted() {
    let mut board = on("browse");
    let mut session = due();
    assert!(session.restarts_into.is_some());
    let mut add = |board: &mut Dashboard, n: usize, patch| {
        session.version = Some(format!("2.1.{patch}").parse().unwrap());
        let home = board.rows.profiles[n].home.clone();
        board
            .seen
            .live
            .entry(home)
            .or_default()
            .push(session.clone());
    };
    let said = |board: &Dashboard| {
        let rows = listed(board, WIDE).into_iter();
        rows.filter(|row| row.contains("restart"))
            .map(|row| row.trim().to_owned())
            .collect::<Vec<_>>()
    };
    assert!(said(&board).is_empty());
    add(&mut board, 0, 100);
    let first = "main: runs 2.1.100, restart for 2.1.132";
    assert_eq!(said(&board), [first]);
    add(&mut board, 1, 101);
    let second = "work: runs 2.1.101, restart for 2.1.132";
    assert_eq!(said(&board), [first, second]);
    add(&mut board, 1, 102);
    assert_eq!(said(&board), [first, "and 2 more restarts are due"]);
    let drawn = draw(&board, WIDE);
    assert_eq!(colour_of(&drawn, "main: runs"), board.look.paint.straw());
}

#[test]
fn a_restart_and_then_the_key_keep_their_lines_before_the_oldest_sessions() {
    let mut board = on("at-work");
    add_talks(&mut board, 1, 6);
    add_talks(&mut board, 0, 6);
    let of = |height| {
        let rows = listed(&board, (WIDE.0, height));
        let sessions = rows.iter().filter(|row| row.contains('▌')).count();
        let has = |words| rows.iter().any(|row| row.contains(words));
        (sessions, has("restart for"), has("h history of work"))
    };
    let first = (24..).find(|height| has_cards(&draw(&board, (WIDE.0, *height))));
    assert_eq!(first, Some(24));
    assert_eq!(of(24), (2, true, false));
    assert_eq!(of(25), (3, true, false));
    assert_eq!(of(26), (3, true, false), "the air over the list");
    assert_eq!(of(27), (4, true, false));
    assert_eq!(of(28), (3, true, true));
    assert_eq!(of(29), (4, true, true));
}

#[test]
fn the_key_of_the_history_is_said_of_the_selected_profile_where_it_works() {
    let mut board = on("browse");
    let last = |board: &Dashboard| {
        let rows = listed(board, WIDE);
        let row = rows.iter().rfind(|row| !row.is_empty()).unwrap();
        row.clone()
    };
    assert_eq!(last(&board), "    h history of work");
    let rows = listed(&board, WIDE);
    let key = row_of(&rows, "h history");
    assert_eq!(rows[key - 1], "", "a line of air is over it");
    board.rows.selected = 0;
    assert_eq!(last(&board), "    h history of main");
    // No agent of its kind keeps one.
    board.rows.selected = 3;
    assert!(!last(&board).contains("history"), "{}", last(&board));
    let none = on("never-started");
    assert!(!last(&none).contains("history"), "{}", last(&none));
    board.rows.selected = 0;
    board.rows.profiles[0].name = "n".repeat(300);
    let long = last(&board);
    assert!(
        long.ends_with("n…") && long.chars().count() == 126,
        "{long}"
    );
}

#[test]
fn where_there_is_no_session_the_reason_is_said() {
    let mut board = on("browse");
    board.seen.live.clear();
    let work = board.rows.profiles[1].home.clone();
    for profile in &board.rows.profiles {
        board.seen.recent.insert(profile.home.clone(), Vec::new());
    }
    let said = |board: &Dashboard| listed(board, WIDE)[0].clone();
    assert_eq!(said(&board), "  No conversations kept yet");
    board.seen.recent.remove(&work);
    assert_eq!(said(&board), "  Looking for its conversations…");
}
