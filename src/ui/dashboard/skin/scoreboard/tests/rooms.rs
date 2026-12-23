//! The rooms beside the list.

use super::*;
use crate::ui::dashboard::rooms::waits;

/// The lines at the right of the lower part, from the heading on.
fn beside(board: &Dashboard, size: (u16, u16)) -> Vec<String> {
    let drawn = draw(board, size);
    let (x, y) = find(&drawn, "Rooms").unwrap();
    let shown = lines(&drawn);
    let to = row_of(&shown, "enter open");
    shown[y.into()..to]
        .iter()
        .map(|row| row.chars().skip(x.into()).collect::<String>())
        .map(|row| row.trim_end().to_owned())
        .collect()
}

#[test]
fn a_room_says_whose_turn_it_is_or_what_was_decided() {
    let mut board = on("at-work");
    let shown = beside(&board, WIDE);
    let ends = |row: usize, start: &str, end: &str| {
        let row = &shown[row];
        assert!(row.starts_with(start) && row.ends_with(end), "{row}");
        assert_eq!(row.chars().count(), 46, "{row}");
    };
    ends(0, "Rooms", " 2 waiting");
    assert_eq!(shown[1], "");
    ends(2, "search", " 6 min ago");
    assert_eq!(shown[3], "Waiting on Lin · round 2");
    assert_eq!(shown[4], "");
    ends(5, "storage", " 1 h ago");
    let decided = ["Call it perch, as nest is taken.", "Everyone agreed"];
    assert_eq!(shown[9..11], decided);

    let drawn = draw(&board, WIDE);
    let paint = board.look.paint;
    for words in ["2 waiting", "6 min ago", "Waiting on Lin"] {
        assert_eq!(colour_of(&drawn, words), paint.straw(), "{words}");
    }
    assert_eq!(colour_of(&drawn, "Everyone agreed"), paint.label());
    assert_eq!(colour_of(&drawn, "Call it perch"), role(&board, Role::Text));
    let (x, y) = find(&drawn, "naming.2").unwrap();
    assert_eq!(drawn[(x, y)].fg, role(&board, Role::Bright));
    assert_eq!(drawn[(x + 45, y)].fg, paint.label());

    let first = rooms_of(&mut board).iter_mut().find(|room| waits(room));
    first.unwrap().details = Err("broken".into());
    let one = beside(&board, WIDE).remove(0);
    assert!(one.ends_with(" 1 waiting"), "{one}");
    for room in rooms_of(&mut board) {
        room.details = Err("broken".into());
    }
    let shown = beside(&board, WIDE);
    assert_eq!(shown[0], "Rooms", "none is known to wait");
    assert_eq!(shown[3], "cannot be read");
}

#[test]
fn a_room_that_does_not_fit_whole_is_left_out() {
    let board = on("at-work");
    let count = |height| {
        let shown = beside(&board, (WIDE.0, height));
        shown.iter().filter(|row| row.ends_with(" ago")).count()
    };
    // Of two lines, then of two more, then of three, with air between them.
    let first = |rooms| (24..60).find(|height| count(*height) == rooms);
    assert_eq!([1, 2, 3].map(first), [Some(24), Some(27), Some(35)]);
}

#[test]
fn the_rooms_have_their_part_of_the_width_and_the_list_the_rest() {
    let mut board = on("at-work");
    let at = |board: &Dashboard, width| {
        let drawn = draw(board, (width, 42));
        let from = find(&drawn, "Rooms").unwrap().0;
        let end = find(&drawn, "2 waiting").unwrap().0 + 9;
        (from, end)
    };
    assert_eq!(at(&board, 80), (50, 78), "28 of them");
    assert_eq!(at(&board, 128), (80, 126));
    // The whole is no wider than four of the widest cards.
    assert_eq!(at(&board, 176), (110, 174));
    assert_eq!(at(&board, 200), (110, 174));
    rooms_of(&mut board).clear();
    let drawn = draw(&board, WIDE);
    assert!(find(&drawn, "Rooms").is_none());
    let (x, _) = find(&drawn, "this session").unwrap();
    assert_eq!(x + 12, 126, "the list has all of it");
    board.seen.rooms.rows = None;
    assert!(find(&draw(&board, WIDE), "Rooms").is_none());
}
