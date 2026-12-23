//! The header: what is said beside envai, and what goes first where it is
//! short.

use super::*;

fn line(board: &Dashboard, width: u16) -> String {
    text(board, (width, 42))[1].trim().to_owned()
}

#[test]
fn the_folder_stands_beside_envai_and_the_date_ends_the_line() {
    let board = on("browse");
    let drawn = draw(&board, WIDE);
    let shown = &lines(&drawn)[1];
    assert!(shown.starts_with("  envai   in ~/shop   "), "{shown}");
    assert!(shown.ends_with("   15 January, 10:00  "), "{shown}");
    let bright = role(&board, Role::Bright);
    let label = board.look.paint.label();
    assert_eq!(colour_of(&drawn, "envai"), bright);
    assert_eq!(colour_of(&drawn, "in ~/shop"), label);
    assert_eq!(colour_of(&drawn, "~/shop"), bright);
    assert_eq!(colour_of(&drawn, "15 January"), label);
}

#[test]
fn the_profile_that_starts_here_is_named_only_where_its_card_may_be_hidden() {
    let mut board = on("browse");
    assert!(!line(&board, 128).contains("uses"));
    let drawn = draw(&board, (127, 42));
    let shown = &lines(&drawn)[1];
    assert!(shown.contains("in ~/shop uses work   "), "{shown}");
    let (x, y) = find(&drawn, "uses work").unwrap();
    assert_eq!(drawn[(x + 5, y)].fg, board.look.paint.hue(1));
    let mut other = board.rows.here.starts[0].clone();
    other.profile = board.rows.profiles[2].home.clone();
    board.rows.here.starts.push(other);
    let shown = line(&board, 127);
    assert!(shown.contains("~/shop uses work and codex   "), "{shown}");
}

#[test]
fn what_is_new_stands_after_the_folder_in_its_colour() {
    let board = on("news");
    let drawn = draw(&board, WIDE);
    let shown = &lines(&drawn)[1];
    let news = "in ~/shop   9.8.7 is out   2 in quarantine: press !   ";
    assert!(shown.contains(news), "{shown}");
    let paint = board.look.paint;
    assert_eq!(colour_of(&drawn, "9.8.7 is out"), paint.straw());
    assert_eq!(colour_of(&drawn, "2 in quarantine"), paint.clay());
}

#[test]
fn the_date_goes_first_then_the_time_and_then_the_folder_s_beginning() {
    let mut board = on("browse");
    board.rows.here.dir = format!("/{}", "a".repeat(77)).into();
    let date = "15 January, 10:00";
    let ends = |width| {
        let shown = line(&board, width);
        let end = if shown.ends_with(date) {
            date
        } else if shown.ends_with("10:00") {
            "10:00"
        } else {
            ""
        };
        let folder = shown.split_whitespace().nth(2).unwrap().to_owned();
        (end, folder.starts_with("/a"))
    };
    // 11 before the folder, 78 of it, 3 of air and 4 of the edges. Under 128
    // not all the cards are in sight, so it says who starts here too.
    let with_date = 11 + 78 + " uses work".len() as u16 + 3 + 17 + 4;
    assert_eq!(ends(with_date), (date, true));
    assert_eq!(ends(with_date - 1), ("10:00", true));
    let with_time = with_date - 12;
    assert_eq!(ends(with_time), ("10:00", true));
    assert_eq!(ends(with_time - 1), ("", true));
    let whole = with_time - 8;
    assert_eq!(ends(whole), ("", true));
    assert_eq!(ends(whole - 1), ("", false));
}

#[test]
fn a_long_folder_is_told_by_its_end_and_never_by_less_than_twelve_letters() {
    let mut board = on("news");
    board.rows.here.dir = format!("/a{}/its-end", "/long".repeat(60)).into();
    let shown = line(&board, 128);
    assert!(shown.contains("in …"), "{shown}");
    assert!(shown.contains("/its-end   9.8.7 is out"), "{shown}");
    assert!(shown.ends_with("press !"), "{shown}");
    let shown = line(&board, 80);
    assert!(shown.contains("in …long/its-end uses work"), "{shown}");
    assert!(shown.ends_with("press !"), "{shown}");
    board.seen.rooms.rows = on("at-work").seen.rooms.rows.take();
    let shown = line(&board, 80);
    assert!(shown.contains("in …ong/its-end uses work"), "{shown}");
}

#[test]
fn without_a_known_clock_no_time_is_said() {
    let mut board = on("browse");
    board.seen.utc_offset = None;
    assert_eq!(line(&board, 128), "envai   in ~/shop");
}

#[test]
fn a_low_screen_has_all_of_it_in_one_line() {
    let shown = &text(&on("news"), (128, 29))[0];
    for part in ["envai", "9.8.7 is out", "~/shop uses work", "10:00"] {
        assert!(shown.contains(part), "{part}: {shown}");
    }
    assert!(!shown.contains("January"), "{shown}");
}
