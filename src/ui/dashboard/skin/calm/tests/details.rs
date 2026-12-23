//! The selected profile beside the panel: its limits with the clock's mark
//! and its sessions.

use std::time::Duration;

use ratatui::style::Modifier;

use super::*;
use crate::core::utc::unix_seconds;

const LEGEND: &str = "█ how much of the time has passed";

/// The selected profile's five hours used so far, of which so many minutes
/// are over; none where nobody said when they reset.
fn five_hours(share: u8, over: Option<u64>) -> Dashboard {
    let mut board = on("browse");
    let home = board.rows.current().unwrap().home.clone();
    let now = unix_seconds(board.seen.now);
    let limits = board.seen.limits.get_mut(&home).unwrap();
    limits.week.resets = None;
    let window = &mut limits.five_hours;
    window.reached = false;
    window.reported = Some(share);
    window.resets = over.map(|over| now + (300 - over as i64) * 60);
    board
}

/// The gauge of the row and what stands under it.
fn gauge(board: &Dashboard, row: &str) -> (Vec<String>, String) {
    let drawn = draw(board, WIDE);
    let y = (3..WIDE.1).find(|y| {
        lines(&drawn)[usize::from(*y)]
            .chars()
            .skip(40)
            .collect::<String>()
            .starts_with(row)
    });
    let y = y.unwrap_or_else(|| panic!("no {row}"));
    let cells = (50..92).map(|x| drawn[(x, y)].symbol().to_owned());
    let under: String = lines(&drawn)[usize::from(y) + 1].chars().skip(50).collect();
    (cells.collect(), under.trim().to_owned())
}

#[test]
fn the_clock_s_mark_is_in_the_gauge_with_the_words_under_it() {
    for (share, over, at, words, tint) in [
        (11, 177, 25, "slower than the clock", Role::Green),
        (50, 150, 21, "in step with the clock", Role::Label),
        (80, 30, 4, "faster than the clock", Role::Amber),
    ] {
        let board = five_hours(share, Some(over));
        let (cells, under) = gauge(&board, "5 h");
        let marks: Vec<_> = (0..42).filter(|n| cells[*n] == "█").collect();
        assert_eq!(marks, [at], "{words}");
        assert_eq!(under, words);
        let drawn = draw(&board, WIDE);
        assert_eq!(colour_of(&drawn, words), role(&board, tint));
        let (x, y) = find(&drawn, words).unwrap();
        assert_eq!(drawn[(x + at as u16, y - 1)].fg, role(&board, Role::Bright));
        let (legend, line) = find(&drawn, LEGEND).expect("what the mark means");
        assert_eq!(legend + LEGEND.chars().count() as u16, WIDE.0 - 2);
        assert_eq!(line, y - 3, "on the line of the heading");
    }
}

#[test]
fn where_the_reset_is_not_known_there_is_no_mark_no_word_and_no_legend() {
    let board = five_hours(11, None);
    let (cells, under) = gauge(&board, "5 h");
    assert!(cells.iter().all(|cell| cell == "▄"), "{cells:?}");
    assert_eq!(under, "");
    let shown = text(&board, WIDE).join("\n");
    assert!(!shown.contains("the clock") && !shown.contains("time has"));
    // A window without a mark takes a line of air and no more.
    let row = |words: &str| find(&draw(&board, WIDE), words).unwrap().1;
    assert_eq!(row("  week   ") - row("  5 h   "), 2);
}

#[test]
fn a_gauge_of_the_details_takes_the_level_s_colour_from_amber_on() {
    for (share, role_of) in [(59, None), (60, Some(Role::Amber)), (85, Some(Role::Red))] {
        let board = five_hours(share, None);
        let drawn = draw(&board, WIDE);
        let (x, y) = find(&drawn, "  5 h   ").map(|(x, y)| (x + 12, y)).unwrap();
        let hue = board.look.paint.hue(board.rows.selected);
        let number = role_of.unwrap_or(Role::Bright);
        let wanted = role_of.map_or(hue, |of| role(&board, of));
        assert_eq!(drawn[(x, y)].fg, wanted, "{share}");
        assert_eq!(drawn[(x + 47, y)].fg, role(&board, number), "{share}");
    }
}

#[test]
fn a_low_screen_gives_up_the_words_before_that_there_is_more() {
    let board = on("at-work");
    let mut without = 0;
    for height in 16..42 {
        let shown = text(&board, (100, height)).join("\n");
        assert!(shown.contains("Limits") && shown.contains("Sessions"));
        match shown.contains("than the clock") {
            true => assert!(
                shown.contains("Where it applies") || shown.contains("more line"),
                "{height}: {shown}"
            ),
            false => without += 1,
        }
    }
    assert_eq!(
        without, 7,
        "from the first height that has the lines for them"
    );
}

#[test]
fn the_sessions_say_what_works_when_the_others_last_did_and_which_is_this() {
    let board = on("at-work");
    let paint = board.look.paint;
    let drawn = draw(&board, WIDE);
    let shown = lines(&drawn);
    let row = |words: &str| {
        let row = shown.iter().find(|row| row.contains(words)).unwrap();
        row.chars().skip(40).collect::<String>()
    };
    assert!(row("Sessions").trim_end().ends_with(" 3 working"));
    assert!(row("Add the").starts_with("● Add the") && row("Add the").ends_with(" now  "));
    assert!(row("Why does").ends_with(" this session  "));
    assert!(row("Translate").starts_with("○ Translate"));
    assert!(row("Translate").contains("  ~/docs  "));
    assert_eq!(colour_of(&drawn, "Add the"), role(&board, Role::Bright));
    assert_eq!(colour_of(&drawn, "Translate"), role(&board, Role::Text));
    assert_eq!(colour_of(&drawn, "this session"), paint.moss());
    assert_eq!(colour_of(&drawn, "now  "), paint.moss());
    assert_eq!(colour_of(&drawn, "1 d  "), paint.label());
    let ground = |words| drawn[find(&drawn, words).unwrap()].bg;
    assert_eq!(ground("Why does"), role(&board, Role::Panel));
    assert_eq!(ground("Add the"), role(&board, Role::Ground));

    let title = find(&drawn, "Why does").unwrap();
    assert_eq!(drawn[title].fg, role(&board, Role::Bright));
    assert!(drawn[title].modifier.contains(Modifier::BOLD));

    let mut board = board;
    board.seen.live.clear();
    let drawn = draw(&board, WIDE);
    assert!(find(&drawn, " working").is_none());
    assert_eq!(
        colour_of(&drawn, "this session"),
        paint.moss(),
        "it is ours"
    );
}

#[test]
fn the_key_of_the_history_is_under_the_sessions_where_the_rest_keeps_its_place() {
    let key = "h all history";
    let tall = (128, 60);
    let mut board = on("at-work");
    let drawn = draw(&board, tall);
    let (x, y) = find(&drawn, key).expect("there is room");
    assert_eq!(x, 42);
    let above = &lines(&drawn)[usize::from(y) - 1];
    assert!(above.contains("runs 2.1"), "{above}");
    assert!(find(&draw(&board, (128, 40)), key).is_none(), "no room");

    let mut gone = on("antigravity");
    let of_gone = gone.rows.current().unwrap().home.clone();
    let at_work = board.seen.running(&board.rows.current().unwrap().home);
    gone.seen.live.insert(of_gone, at_work.to_vec());
    let drawn = draw(&gone, tall);
    assert!(find(&drawn, " 3 working").is_some() && find(&drawn, key).is_none());
    let home = board.rows.current().unwrap().home.clone();
    board.seen.recent.insert(home, Vec::new());
    board.seen.live.clear();
    assert!(find(&draw(&board, tall), key).is_none(), "nothing to show");
}

#[test]
fn the_key_of_the_history_never_costs_the_rest_a_line() {
    let mut board = on("browse");
    board.seen.now += Duration::from_secs(1);
    for height in 16..60 {
        let shown = text(&board, (128, height)).join("\n");
        if shown.contains("h all history") {
            assert!(!shown.contains("more line"), "{height}: {shown}");
        }
    }
}
