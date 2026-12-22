//! The panel of the selected profile's sessions, and its page where there is
//! no profile.

use ratatui::backend::TestBackend;
use ratatui::{Frame, Terminal};

use super::*;
use crate::core::talks::Talk;
use crate::ui::dashboard::screen::Screen;
use crate::ui::dashboard::skin::sessions_said::SessionsSaid;

#[test]
fn the_sessions_at_work_are_bright_and_this_one_is_said() {
    let board = on("at-work");
    let drawn = draw(&board, WIDE);
    let shown = lines(&drawn);
    let row = |words: &str| shown.iter().find(|row| row.contains(words)).unwrap();
    assert!(row("Sessions of work").contains(" 3 working ─"));
    assert!(row("Why does").contains("◉  Why") && row("Why does").contains("this session"));
    assert!(row("Add the").contains("◉  Add") && row("Add the").contains(" now "));
    assert!(row("Translate").contains("○  Translate"));
    assert!(row("h all history").contains("│      h all"));
    let paint = board.look.paint;
    assert_eq!(colour_of(&drawn, "Add the"), role(&board, Role::Bright));
    assert_eq!(colour_of(&drawn, "Translate"), role(&board, Role::Text));
    assert_eq!(colour_of(&drawn, "this session"), paint.accent());
    assert_eq!(colour_of(&drawn, "now"), paint.accent());
    assert_eq!(colour_of(&drawn, "1 d  "), paint.label());
    assert_eq!(colour_of(&drawn, "runs 2.1"), paint.straw());
}

fn with_older(count: usize) -> Dashboard {
    let mut board = on("at-work");
    let home = board.rows.current().unwrap().home.clone();
    let when = board.seen.now - std::time::Duration::from_secs(9000);
    let older = (0..count).map(|n| Talk {
        id: format!("older-{n}"),
        folder: "/made/up".into(),
        title: format!("Older work {n}"),
        when,
    });
    board.seen.recent.entry(home).or_default().extend(older);
    board
}

#[test]
fn a_restart_that_is_due_is_said_before_the_oldest_sessions_are_listed() {
    let board = with_older(6);
    let mut heights = 0;
    for height in 14..50 {
        let shown = text(&board, (WIDE.0, height)).join("\n");
        if shown.contains("─ Sessions of work ─") {
            heights += 1;
            assert!(shown.contains("runs 2.1"), "{height}: {shown}");
            assert!(shown.contains("Add the"), "{height}: {shown}");
        }
    }
    assert!(heights > 20, "{heights}");
}

/// The rows of the titles, of the restart and of the key, from the frame's
/// upper line.
fn placed(board: &Dashboard, height: u16) -> (Vec<u16>, u16, Option<u16>, u16) {
    let drawn = draw(board, (WIDE.0, height));
    let (_, top) = find(&drawn, "─ Sessions of").unwrap();
    let edge = WIDE.0 - 1;
    let bottom = (top..height).find(|y| drawn[(edge, *y)].symbol() == "┛");
    let shown = lines(&drawn);
    let titles = (top + 1..bottom.unwrap()).filter(|y| {
        let row: String = shown[usize::from(*y)].chars().skip(68).take(4).collect();
        ["◉", "○"].iter().any(|node| row.starts_with(node))
    });
    let key = find(&drawn, "h all history").map(|(_, y)| y - top);
    let restart = find(&drawn, "runs 2.1").unwrap().1 - top;
    let titles = titles.map(|y| y - top).collect();
    (titles, restart, key, bottom.unwrap() - top)
}

#[test]
fn the_sessions_have_air_where_all_of_them_do_and_else_none() {
    let board = with_older(0);
    let (titles, restart, key, bottom) = placed(&board, 50);
    assert_eq!(titles, [4, 7, 10, 13]);
    assert_eq!(restart, 16);
    assert_eq!(key, Some(bottom - 1), "on the last line");
    assert!(restart + 2 < bottom, "with air over it");

    let mut without_air = 0;
    let mut without_key = 0;
    for height in 14..50 {
        let shown = text(&board, (WIDE.0, height)).join("");
        if !shown.contains("─ Sessions of work ─") {
            continue;
        }
        let (titles, restart, key, bottom) = placed(&board, height);
        let step = if titles.windows(2).all(|pair| pair[1] - pair[0] == 3) && titles.len() > 1 {
            3
        } else {
            without_air += 1;
            assert!(titles.windows(2).all(|pair| pair[1] - pair[0] == 2));
            2
        };
        let after = titles.last().unwrap() + step;
        assert_eq!(restart, after, "{height}: under the last session");
        assert!(restart < bottom, "{height}");
        match key {
            Some(key) => assert!(key > restart + 1 && key == bottom - 1, "{height}"),
            None => {
                without_key += 1;
                assert!(restart + 2 >= bottom, "{height}: no free line was left");
            }
        }
    }
    assert!(without_air > 0 && without_key > 0);
}

#[test]
fn the_panels_are_as_high_as_the_sessions_of_a_single_profile_ask() {
    let mut board = with_older(0);
    board.rows.profiles.swap(0, 1);
    board.rows.profiles.truncate(1);
    board.rows.offered.clear();
    board.rows.selected = 0;
    let (titles, ..) = placed(&board, 50);
    assert_eq!(titles, [4, 7, 10, 13]);
}

#[test]
fn where_there_is_no_session_the_reason_is_said() {
    let mut board = on("browse");
    board.seen.live.clear();
    let home = board.rows.current().unwrap().home.clone();
    board.seen.recent.remove(&home);
    let looking = text(&board, WIDE).join("\n");
    assert!(looking.contains("○  Looking for its conv"), "{looking}");
    assert!(!looking.contains(" working"), "{looking}");
    board.seen.recent.insert(home, Vec::new());
    let none = text(&board, WIDE).join("\n");
    assert!(none.contains("○  No conversations kept"), "{none}");
    assert!(none.contains("h all history"));
}

#[test]
fn an_agent_without_a_history_is_not_said_to_have_one() {
    let shown = text(&on("antigravity"), WIDE).join("\n");
    assert!(shown.contains("Sessions of antigravity"), "{shown}");
    assert!(!shown.contains("all history"), "{shown}");
}

#[test]
fn a_long_title_leaves_the_age_and_the_frame_alone() {
    let mut board = on("browse");
    let home = board.rows.current().unwrap().home.clone();
    for talk in board.seen.recent.get_mut(&home).unwrap() {
        talk.title = "long words ".repeat(30);
        talk.folder = format!("/far{}/its-end", "/away".repeat(40)).into();
    }
    for size in [LEAST, WIDE] {
        let drawn = draw(&board, size);
        let (_, y) = find(&drawn, "long words").unwrap();
        let shown = lines(&drawn);
        let (title, folder) = (&shown[usize::from(y)], &shown[usize::from(y) + 1]);
        assert!(title.contains("…  1 d  │"), "{title}");
        assert!(folder.ends_with("its-end  │"), "{folder}");
        assert!(folder.contains('…'), "{folder}");
    }
}

#[test]
fn a_long_name_leaves_the_corner_and_the_count_alone() {
    let mut board = on("at-work");
    board.rows.profiles[1].name = "name-of-many-letters".repeat(5);
    for size in [LEAST, WIDE] {
        let drawn = draw(&board, size);
        let (_, y) = find(&drawn, "─ Sessions of name").unwrap();
        let title = &lines(&drawn)[usize::from(y)];
        assert!(title.contains("… ─"), "{title}");
        assert!(title.ends_with(" 3 working ──━━━┓"), "{title}");
    }
}

#[test]
fn without_a_profile_its_page_stands_in_the_panel_and_the_line_ends_at_it() {
    for size in [LEAST, WIDE] {
        let drawn = draw(&on("never-started"), size);
        assert!(find(&drawn, "Sessions of").is_none());
        let shown = lines(&drawn);
        let page = "Codex is installed but was never started";
        assert!(shown.iter().any(|row| row.contains(page)), "{shown:#?}");
        let (x, _) = find(&drawn, "┥").expect("where the line comes in");
        let (corner, _) = find(&drawn, "┏━━━───────").unwrap();
        assert_eq!(corner, 0, "the logo's");
        let (_, top) = find(&drawn, "─ Profiles ─").unwrap();
        assert_eq!(drawn[(x, top)].symbol(), "┏", "on the frame");
    }
}

/// The panel alone, this many lines high, its first session on line 4.
fn panel(board: &Dashboard, height: u16) -> (u16, Vec<String>) {
    let screen = Screen::of(board);
    let said = SessionsSaid::of(&screen, screen.rows.current().unwrap());
    let mut terminal = Terminal::new(TestBackend::new(60, height)).unwrap();
    let paint = &screen.look.paint;
    let draw = |frame: &mut Frame| {
        super::super::sessions::draw(paint, &said, (4, 4), frame, frame.area());
    };
    terminal.draw(draw).unwrap();
    let wanted = super::super::sessions::wanted(&said);
    (wanted, lines(terminal.backend().buffer()))
}

/// The lines that begin with these words.
fn at(shown: &[String], words: &[&str]) -> Vec<usize> {
    let begins = |row: &String| {
        let said: String = row.chars().skip(7).collect();
        words.iter().any(|words| said.starts_with(words))
    };
    (0..shown.len()).filter(|n| begins(&shown[*n])).collect()
}

#[test]
fn at_the_height_it_asks_for_the_panel_has_all_of_its_air_and_a_line_less_none() {
    let board = on("at-work");
    let titles = ["Add", "Why", "Review", "Translate"];
    let (wanted, shown) = panel(&board, 20);
    assert_eq!(wanted, 20);
    assert_eq!(at(&shown, &titles), [4, 7, 10, 13]);
    assert_eq!(at(&shown, &["runs"]), [16]);
    assert_eq!(at(&shown, &["h all"]), [18]);

    let (_, shown) = panel(&board, 19);
    assert_eq!(at(&shown, &titles), [4, 6, 8, 10]);
    assert_eq!(at(&shown, &["runs"]), [12]);
    assert_eq!(at(&shown, &["h all"]), [17]);

    for (height, key) in [(16, vec![14]), (15, vec![])] {
        let (_, shown) = panel(&board, height);
        assert_eq!(at(&shown, &["runs"]), [12], "{height}");
        assert_eq!(at(&shown, &["h all"]), key, "{height}");
    }
}

#[test]
fn the_reason_there_is_none_takes_the_place_of_one_session() {
    let mut board = on("browse");
    let home = board.rows.current().unwrap().home.clone();
    board.seen.recent.insert(home, Vec::new());
    for (height, key) in [(9, vec![7]), (8, vec![])] {
        let (wanted, shown) = panel(&board, height);
        assert_eq!(wanted, 9);
        assert_eq!(at(&shown, &["No conversations"]), [4]);
        assert_eq!(at(&shown, &["h all"]), key, "{height}");
    }
}
