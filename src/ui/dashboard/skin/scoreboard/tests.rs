//! What the parts of this skin show and leave out, drawn as a person has them.

use ratatui::buffer::Buffer;

use super::SKIN;
use crate::ui::dashboard::skin::drawn::{
    self, board, colour_of, draw, find, foul_words, lines, named, role, rooms_of, text,
};
use crate::ui::dashboard::tones::Role;
use crate::ui::dashboard::{Dashboard, Depth};

mod cards;
mod header;
mod rooms;
mod work;

/// Four cards at their least width, the header and the keys with their air.
const WIDE: (u16, u16) = (128, 42);
/// Four cards at their widest leave some of it free.
const WIDEST: (u16, u16) = (200, 60);

fn on(name: &str) -> Dashboard {
    drawn::on(name, &SKIN)
}

/// This many profiles, none of which starts here.
fn with_profiles(count: usize, selected: usize) -> Dashboard {
    drawn::with_profiles(on("browse"), count, selected)
}

fn has_cards(drawn: &Buffer) -> bool {
    find(drawn, "▀▀▀▀▀▀▀▀").is_some()
}

/// The first row that has `words`.
fn row_of(shown: &[String], words: &str) -> usize {
    let has = |row: &String| row.contains(words);
    let row = shown.iter().position(has);
    row.unwrap_or_else(|| panic!("no {words}"))
}

#[test]
fn the_cards_stand_only_where_a_row_of_them_and_the_list_have_room() {
    let has = |board: &Dashboard, size| {
        let drawn = draw(board, size);
        assert!(find(&drawn, "work").is_some(), "{size:?}");
        has_cards(&drawn)
    };
    let board = on("browse");
    assert!(has(&board, (80, 42)));
    assert!(!has(&board, (79, 42)), "too narrow");
    assert!(has(&board, (128, 24)));
    assert!(!has(&board, (128, 23)), "too low");
    // The keys take a second line at this width.
    assert!(has(&board, (80, 25)));
    assert!(!has(&board, (80, 24)));
}

#[test]
fn a_line_of_air_stands_over_the_lower_part_from_its_height_on() {
    let shown = |height| text(&with_profiles(9, 0), (128, height));
    let between = |height| {
        let shown = shown(height);
        row_of(&shown, "Work  all") - row_of(&shown, "others →")
    };
    assert_eq!(between(25), 1);
    assert_eq!(between(26), 2);
}

#[test]
fn the_header_and_the_keys_have_air_from_their_height_on() {
    let board = on("browse");
    let of = |size| {
        let shown = text(&board, size);
        let keys = row_of(&shown, "enter open");
        (row_of(&shown, "envai"), shown.len() - 1 - keys)
    };
    assert_eq!(of((128, 29)), (0, 0));
    assert_eq!(of((128, 30)), (1, 1));
    assert_eq!(of((80, 30)).0, 1);
    assert_eq!(of((79, 30)), (0, 1), "the keys have two lines");
}

#[test]
fn the_keys_stand_on_a_ground_of_their_own_with_air_on_both_sides() {
    let board = on("browse");
    let foot = role(&board, Role::Panel);
    for (size, lines) in [(WIDE, 3), ((128, 29), 1), ((60, 20), 2)] {
        let drawn = draw(&board, size);
        let last = size.0 - 1;
        let on_it = |y: &u16| drawn[(0, *y)].bg == foot && drawn[(last, *y)].bg == foot;
        let rows: Vec<_> = (0..size.1).filter(on_it).collect();
        let wanted: Vec<_> = (size.1 - lines..size.1).collect();
        assert_eq!(rows, wanted, "{size:?}");
    }
}

#[test]
fn without_a_profile_the_way_to_one_is_said_and_no_card_is_drawn() {
    let drawn = draw(&on("no-profiles"), WIDE);
    assert!(find(&drawn, "Press n to make one").is_some());
    assert!(!has_cards(&drawn));
    assert!(find(&drawn, "all accounts").is_none());
}

#[test]
fn nothing_promises_a_search_and_the_details_are_behind_their_key() {
    let shown = text(&on("at-work"), WIDEST).join("\n");
    assert!(!shown.to_lowercase().contains("find"), "{shown}");
    assert!(shown.contains("i details"), "{shown}");
    assert!(!shown.contains("Where it applies"), "{shown}");
}

#[test]
fn a_page_leaves_only_its_keys_bright() {
    let mut page = on("usage");
    page.message = None;
    let drawn = draw(&page, WIDE);
    let ground = page.look.paint.shaded(role(&page, Role::Ground)).unwrap();
    let foot = role(&page, Role::Panel);
    for y in 0..WIDE.1 {
        let wanted = if y < WIDE.1 - 3 { ground } else { foot };
        assert_eq!(drawn[(0, y)].bg, wanted, "{y}");
    }
}

#[test]
fn a_name_has_the_hue_of_its_gauge_on_the_page_of_the_limits() {
    let board = on("usage");
    let drawn = draw(&board, WIDE);
    let paint = board.look.paint;
    let top = find(&drawn, "Usage and limits").unwrap().1;
    let shown = lines(&drawn);
    // Where `words` stand on the page, from the line `from` on.
    let on_page = |words: &str, from: u16| {
        let rows = shown.iter().zip(0..).skip(from.into());
        let mut found = rows.filter_map(|(row, y)| {
            let at = row.find(words)?;
            Some((row[..at].chars().count() as u16, y))
        });
        found.next().unwrap_or_else(|| panic!("no {words}"))
    };
    for (n, name) in ["main", "work", "codex"].into_iter().enumerate() {
        let at = on_page(&format!(" {name} "), top + 1);
        assert_eq!(drawn[(at.0 + 1, at.1)].fg, paint.hue(n), "{name}");
    }
    let main = on_page(" main ", top + 1).1;
    let red = role(&board, Role::Red);
    let calm = (paint.hue(0), role(&board, Role::Bright));
    for (share, (of_gauge, of_number)) in [("92%", (red, red)), ("40%", calm)] {
        let (x, y) = on_page(share, main);
        assert_eq!(drawn[(x, y)].fg, of_number, "{share}");
        let gauge = (0..x).find(|x| drawn[(*x, y)].symbol() == "▄").unwrap();
        assert_eq!(drawn[(gauge, y)].fg, of_gauge, "{share}");
    }
}

#[test]
fn what_others_wrote_is_drawn_without_the_codes_in_it() {
    let mut board = on("at-work");
    foul_words::put_in(&mut board);
    foul_words::assert_harmless(&draw(&board, WIDEST));
}
