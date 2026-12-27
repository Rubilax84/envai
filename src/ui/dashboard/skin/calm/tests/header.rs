//! The one line: which tab is the open one, what waits, and what goes first
//! where the line is short.

use super::*;
use crate::ui::dashboard::quarantine::Watching;

fn line(board: &Dashboard, width: u16) -> String {
    // A line of air is over it from the size of the panel on.
    text(board, (width, 42))[..2].join("").trim().to_owned()
}

/// What stands on the ground of the open tab.
fn open_tab(board: &Dashboard, size: (u16, u16)) -> String {
    let drawn = draw(board, size);
    let cap = role(board, Role::Cap);
    let row = (0..size.0).map(|x| &drawn[(x, 1)]);
    row.filter(|cell| cell.bg == cap)
        .map(|cell| cell.symbol())
        .collect()
}

#[test]
fn the_open_page_has_its_tab_lit_and_the_settings_have_none() {
    for (name, tab) in [
        ("browse", "  Profiles  "),
        ("rooms", "  Rooms  "),
        ("room-decision", "  Rooms  "),
        ("usage", "  Limits  "),
        ("quarantine", "  Quarantine 2  "),
        ("settings", ""),
        ("keys", ""),
    ] {
        let mut board = on(name);
        if name.starts_with("room") {
            for room in rooms_of(&mut board) {
                room.details = Err("ended".into());
            }
        }
        assert_eq!(open_tab(&board, WIDE), tab, "{name}");
    }
    let plain = board("rooms", &SKIN, Depth::None);
    let drawn = draw(&plain, WIDE);
    let (x, y) = find(&drawn, "Rooms").unwrap();
    let lit = |x: u16| {
        drawn[(x, y)]
            .modifier
            .contains(ratatui::style::Modifier::REVERSED)
    };
    assert!(lit(x) && !lit(find(&drawn, "Limits").unwrap().0));
}

#[test]
fn a_word_keeps_its_place_whichever_page_is_open_and_its_key_is_only_where_it_works() {
    let places = |name| {
        let drawn = draw(&on(name), WIDE);
        ["Profiles", "Rooms"].map(|word| find(&drawn, word).unwrap())
    };
    let told = |name| {
        let shown = line(&on(name), WIDE.0);
        [" R Rooms", " L Limits", " ! Quarantine"].map(|tab| shown.contains(tab))
    };
    for (name, keys) in [
        ("browse", [true, true, true]),
        ("rooms", [false, true, true]),
        ("usage", [true, false, true]),
        ("quarantine", [true, true, false]),
        ("settings", [true, true, true]),
        ("keys", [false; 3]),
        ("room-decision", [false; 3]),
    ] {
        assert_eq!(places(name), places("browse"), "{name}");
        assert_eq!(told(name), keys, "{name}");
    }
}

#[test]
fn tabs_stand_as_far_from_each_other_with_their_keys_as_without() {
    let board = on("browse");
    let shown = line(&board, WIDE.0);
    let with_keys = "envai       Profiles   R Rooms   L Limits   ! Quarantine  ";
    assert!(shown.starts_with(with_keys), "{shown}");
    let shown = line(&board, 82);
    let without = "envai       Profiles     Rooms   Limits   Quarantine  ";
    assert!(shown.starts_with(without), "{shown}");
}

#[test]
fn the_rooms_that_wait_are_counted_and_unknown_ones_are_no_zero() {
    let mut board = on("at-work");
    let waiting = |board: &Dashboard| {
        let shown = line(board, WIDE.0);
        let (_, after) = shown.split_once("Rooms").unwrap();
        after[..3].trim().to_owned()
    };
    assert_eq!(waiting(&board), "2", "a turn and a summary");
    let drawn = draw(&board, WIDE);
    let (x, y) = find(&drawn, "Rooms 2").unwrap();
    assert_eq!(drawn[(x + 6, y)].fg, board.look.paint.straw());
    assert_eq!(drawn[(x, y)].fg, role(&board, Role::Text));
    rooms_of(&mut board).clear();
    assert_eq!(waiting(&board), "");
    board.seen.rooms.rows = None;
    assert_eq!(waiting(&board), "?");
}

#[test]
fn the_quarantine_is_quiet_until_something_is_in_it_or_its_watch_was_turned_off() {
    let mut board = on("browse");
    let paint = board.look.paint;
    assert_eq!(colour_of(&draw(&board, WIDE), "Quarantine"), paint.label());
    board.seen.quarantine.items = on("quarantine").seen.quarantine.items;
    let drawn = draw(&board, WIDE);
    let (x, y) = find(&drawn, "Quarantine 2").unwrap();
    assert_eq!(drawn[(x, y)].fg, role(&board, Role::Text));
    assert_eq!(drawn[(x + 11, y)].fg, paint.clay());
    board.seen.quarantine.watch = Watching::Outside;
    assert!(line(&board, WIDE.0).contains("Quarantine watch off"));
}

#[test]
fn what_there_is_least_need_of_goes_first_and_the_folder_stays() {
    let mut board = on("news");
    board.seen.rooms.rows = on("at-work").seen.rooms.rows.take();
    let holds = |width| {
        let line = line(&board, width);
        assert!(line.starts_with("envai"), "{line}");
        assert!(line.contains("~/shop  starts  work"), "{width}: {line}");
        [
            "10:00",
            "L Limits",
            "9.8.7 is out",
            "Limits",
            "Rooms 2",
            "Profiles",
        ]
        .map(|what| line.contains(what))
    };
    let mut seen = vec![holds(160)];
    for width in (30..160).rev() {
        let now = holds(width);
        if seen.last() != Some(&now) {
            seen.push(now);
        }
    }
    let (y, n) = (true, false);
    assert_eq!(
        seen,
        [
            [y, y, y, y, y, y],
            [n, y, y, y, y, y],
            [n, n, y, y, y, y],
            [n, n, n, y, y, y],
            [n, n, n, n, y, y],
            [n; 6],
        ]
    );
}

#[test]
fn a_quiet_page_has_no_tab_on_a_short_line() {
    let shown = line(&on("browse"), 60);
    assert!(
        shown.contains("Profiles") && !shown.contains("Quarantine"),
        "{shown}"
    );
    let mut board = on("browse");
    board.seen.quarantine.items = on("quarantine").seen.quarantine.items;
    let shown = line(&board, 64);
    assert!(
        shown.contains("Quarantine 2") && !shown.contains("Limits"),
        "{shown}"
    );
}

#[test]
fn a_long_folder_loses_its_beginning_and_nothing_stands_on_another() {
    let mut board = on("at-work");
    board.rows.here.dir = format!("/a{}/its-end", "/long".repeat(60)).into();
    for width in [60, 80, 128, 200] {
        let shown = line(&board, width);
        let free = width as usize - 4;
        assert!(shown.starts_with("envai   …"), "{shown}");
        assert!(shown.ends_with("its-end  starts  work"), "{shown}");
        assert_eq!(shown.chars().count(), free, "{shown}");
    }
    let narrow = line(&board, 40);
    assert!(narrow.contains("its-end"), "{narrow}");
}

#[test]
fn where_nothing_starts_and_no_time_is_known_only_the_folder_is_said() {
    let mut board = with_profiles(3, 0);
    board.rows.here.starts.clear();
    board.seen.utc_offset = None;
    let shown = line(&board, WIDE.0);
    assert!(shown.ends_with("  ~/shop"), "{shown}");
}

#[test]
fn the_line_has_air_as_the_screen_has_room() {
    let of = |size| {
        let shown = text(&on("browse"), size);
        let at = shown.iter().position(|row| row.contains("envai")).unwrap();
        let after = shown[at + 1..]
            .iter()
            .position(|row| !row.trim().is_empty());
        (at, after.unwrap())
    };
    // The first line of the panel is free: the details begin on it.
    assert_eq!(of((100, 30)), (1, 1));
    assert_eq!(of((99, 30)), (0, 1));
    assert_eq!(of((100, 29)), (0, 1));
    assert_eq!(of((99, 20)), (0, 1));
    assert_eq!(of((99, 19)), (0, 0));
}
