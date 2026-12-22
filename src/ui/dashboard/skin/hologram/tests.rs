//! What the parts of this skin show and leave out, drawn as a person has them.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;

use super::{SKIN, shared_out};
use crate::core::room::list::RoomSummary;
use crate::ui::dashboard::skin::drawn::{
    self, board, colour_of, draw, find, foul_words, lines, named, role, rooms_of, text,
};
use crate::ui::dashboard::tones::Role;
use crate::ui::dashboard::{Dashboard, Depth};

mod header;
mod profiles;
mod sessions;

const WIDE: (u16, u16) = (128, 42);
const LEAST: (u16, u16) = (100, 30);

fn on(name: &str) -> Dashboard {
    drawn::on(name, &SKIN)
}

/// This many profiles, none of which starts here.
fn with_profiles(count: usize, selected: usize) -> Dashboard {
    drawn::with_profiles(on("browse"), count, selected)
}

#[test]
fn the_panels_stand_only_where_they_have_room() {
    let has_panels = |size| {
        let shown = text(&on("at-work"), size).join("\n");
        assert!(shown.contains("work"), "{size:?}: {shown}");
        shown.contains("─ Profiles ─") && shown.contains("─ Sessions of work ─")
    };
    assert!(has_panels((100, 30)));
    assert!(!has_panels((99, 40)), "too narrow");
    let lowest = (8..30).find(|height| has_panels((100, *height)));
    let lowest = lowest.expect("under the header of one line too");
    let shown = text(&on("at-work"), (100, lowest));
    let ends = |row: &&String| row.starts_with(['┏', '│', '┗']);
    let panel = shown.iter().filter(ends).count();
    assert_eq!(panel, 10, "two entries and what is said around them");
    assert!((lowest..30).all(|height| has_panels((100, height))));
    assert!(!has_panels((100, lowest - 1)), "too low");
}

#[test]
fn with_no_profile_at_all_no_panel_is_drawn() {
    let shown = text(&on("no-profiles"), WIDE).join("\n");
    assert!(shown.contains("No profiles yet"), "{shown}");
    assert!(!shown.contains("Profiles ─"), "{shown}");
}

#[test]
fn the_rooms_get_their_air_then_only_their_lines_then_nothing() {
    let of = |height, wanted, has_rooms| {
        let (upper, lower) = shared_out(Rect::new(0, 3, 120, height), wanted, has_rooms);
        assert_eq!(upper.y, 3);
        assert!(lower.is_none_or(|lower| lower.y >= upper.bottom()));
        assert!(lower.is_none_or(|lower| lower.bottom() <= 3 + height));
        (upper.height, lower.map(|lower| (lower.y - 3, lower.height)))
    };
    assert_eq!(of(40, 20, true), (20, Some((21, 6))));
    assert_eq!(of(27, 20, true), (20, Some((21, 6))), "to the line");
    assert_eq!(of(26, 20, true), (20, Some((20, 5))));
    assert_eq!(of(24, 20, true), (19, Some((19, 5))));
    assert_eq!(of(15, 20, true), (10, Some((10, 5))));
    assert_eq!(of(14, 20, true), (14, None));
    assert_eq!(of(40, 20, false), (20, None));
    assert_eq!(of(14, 20, false), (14, None));
}

/// The columns of the lines between the rooms, by their upper ends.
fn between_rooms(buffer: &Buffer) -> Vec<u16> {
    let (_, y) = find(buffer, "─ Rooms ─").expect("the rooms");
    let ends = |x: &u16| buffer[(*x, y)].symbol() == "┬";
    (0..buffer.area.width).filter(ends).collect()
}

#[test]
fn as_many_rooms_as_have_a_column_and_the_ones_that_wait_first() {
    let mut board = on("at-work");
    assert!(rooms_of(&mut board).len() > 3);
    let drawn = draw(&board, WIDE);
    let at = |name: &str| find(&drawn, name);
    let (search, storage) = (at("○ search").unwrap(), at("○ storage").unwrap());
    let shown = lines(&drawn);
    let named = &shown[usize::from(search.1)];
    assert_eq!(search.1, storage.1, "side by side: {named}");
    assert_eq!(
        named.matches('●').count(),
        1,
        "one more has a place: {named}"
    );
    let last = named.rfind('●').unwrap();
    assert!(last > named.find("○ storage").unwrap());

    for (count, ends) in [(4, 2), (3, 2), (2, 1), (1, 0)] {
        rooms_of(&mut board).truncate(count);
        for size in [WIDE, LEAST] {
            let drawn = draw(&board, size);
            let between = between_rooms(&drawn);
            assert_eq!(between.len(), ends, "{count} at {size:?}");
            let each = size.0 / (ends as u16 + 1);
            for (x, n) in between.iter().zip(1..) {
                assert!(
                    x.abs_diff(each * n) <= 2,
                    "{count} at {size:?}: {between:?}"
                );
            }
            let (_, top) = find(&drawn, "─ Rooms ─").unwrap();
            for x in between {
                let mut y = top + 1;
                while drawn[(x, y)].symbol() == "│" {
                    y += 1;
                }
                assert_eq!(drawn[(x, y)].symbol(), "┴", "{count} at {size:?}");
                assert_eq!(drawn[(0, y)].symbol(), "┗");
            }
        }
    }
    for no_rooms in [None, Some(Vec::new())] {
        board.seen.rooms.rows = no_rooms;
        assert!(find(&draw(&board, WIDE), "Rooms").is_none());
    }
}

#[test]
fn a_room_says_whose_turn_it_is_or_what_it_decided() {
    let mut board = on("at-work");
    let paint = board.look.paint;
    let drawn = draw(&board, WIDE);
    for waits in ["Waiting on Lin · round 2", "Summary owed by Ada"] {
        let (x, y) = find(&drawn, waits).unwrap();
        assert_eq!(drawn[(x, y)].fg, paint.straw(), "{waits}");
        let node = &drawn[(x - 2, y - 1)];
        assert_eq!((node.symbol(), node.fg), ("○", paint.straw()), "{waits}");
    }
    let of = |room: &RoomSummary| room.name == "naming.2";
    rooms_of(&mut board).retain(of);
    let drawn = draw(&board, WIDE);
    let (x, y) = find(&drawn, "Call it perch").unwrap();
    assert_eq!(drawn[(x, y)].fg, role(&board, Role::Text));
    let node = &drawn[(x - 2, y - 1)];
    assert_eq!((node.symbol(), node.fg), ("●", paint.accent()));
    let (_, ended) = find(&drawn, "Everyone agreed").unwrap();
    assert_eq!(ended, y + 1);
    assert_eq!(colour_of(&drawn, "Everyone agreed"), paint.label());

    rooms_of(&mut board)[0].details = Err("broken".into());
    let broken = draw(&board, WIDE);
    let (_, y) = find(&broken, "cannot be read").unwrap();
    assert!(lines(&broken)[usize::from(y) - 1].contains("naming.2"));
}

#[test]
fn a_long_room_stays_in_its_column() {
    let mut board = on("at-work");
    let long = "a-name-too-long-for-the-place-it-has".repeat(3);
    for room in rooms_of(&mut board) {
        room.name = long.clone();
        if let Ok(details) = &mut room.details {
            details.decision = Some(long.clone());
        }
    }
    for size in [LEAST, WIDE, (200, 60)] {
        let drawn = draw(&board, size);
        let (_, top) = find(&drawn, "─ Rooms ─").unwrap();
        let (_, name) = find(&drawn, "a-name-too").unwrap();
        for y in [name, name + 1] {
            for x in between_rooms(&drawn).into_iter().chain([size.0 - 1]) {
                assert_eq!(drawn[(x, y)].symbol(), "│", "{size:?}");
                assert_eq!(drawn[(x - 1, y)].symbol(), " ", "{size:?}");
            }
        }
        let names = &lines(&drawn)[usize::from(name)];
        assert!(name > top && names.contains('…'));
        assert_eq!(names.matches(" ago ").count(), 3, "{names}");
    }
}

#[test]
fn nothing_brings_a_code_of_the_terminal_to_the_screen() {
    let mut board = on("at-work");
    foul_words::put_in(&mut board);
    for size in [LEAST, WIDE] {
        foul_words::assert_harmless(&draw(&board, size));
    }
}

#[test]
fn a_heading_without_colour_is_bold() {
    let drawn = draw(&board("at-work", &SKIN, Depth::None), WIDE);
    for title in ["Profiles", "Sessions of work", "Rooms"] {
        let at = find(&drawn, title).unwrap();
        assert!(drawn[at].modifier.contains(Modifier::BOLD), "{title}");
    }
}
