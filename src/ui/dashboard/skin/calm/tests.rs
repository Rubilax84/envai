//! What the parts of this skin show and leave out, drawn as a person has them.

use super::SKIN;
use crate::ui::dashboard::skin::drawn::{
    self, board, colour_of, draw, find, foul_words, lines, named, role, rooms_of, text,
};
use crate::ui::dashboard::tones::Role;
use crate::ui::dashboard::{Dashboard, Depth};

mod details;
mod header;
mod profiles;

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
fn the_panel_stands_only_where_it_has_room() {
    let board = on("at-work");
    let panel = role(&board, Role::Panel);
    let has_panel = |(width, height): (u16, u16)| {
        let drawn = draw(&board, (width, height));
        assert!(find(&drawn, "work").is_some(), "{width} by {height}");
        let first = |y: &u16| drawn[(1, *y)].bg == panel && drawn[(35, *y)].bg == panel;
        let first = (0..height).find(first);
        assert!(first.is_none_or(|y| drawn[(36, y)].bg != panel));
        first.is_some()
    };
    assert!(has_panel(LEAST));
    assert!(!has_panel((99, 40)), "too narrow");
    let lowest = (8..30).find(|height| has_panel((100, *height))).unwrap();
    assert!((lowest..30).all(|height| has_panel((100, height))));
    let shown = text(&with_profiles(9, 0), (100, lowest));
    let shown: Vec<_> = shown.iter().map(|row| row[..20].to_owned()).collect();
    assert_eq!(named(&shown).len(), 2);
}

#[test]
fn the_details_are_not_drawn_wider_than_a_line_reads() {
    let ends = |width| {
        let (x, _) = find(&draw(&on("at-work"), (width, 42)), "this session").unwrap();
        x + 12
    };
    assert_eq!([100, 150, 151, 200].map(ends), [98, 148, 148, 148]);
}

#[test]
fn with_no_profile_at_all_its_page_takes_the_whole_width() {
    let board = on("no-profiles");
    let drawn = draw(&board, WIDE);
    let (x, _) = find(&drawn, "No profiles yet").expect("the page");
    assert!(x < 36, "{x}");
    let panel = role(&board, Role::Panel);
    assert!(drawn.content.iter().all(|cell| cell.bg != panel));
}

#[test]
fn the_details_are_there_and_the_footer_offers_no_page_of_them() {
    let shown = text(&on("browse"), WIDE);
    assert!(shown.iter().any(|row| row.contains("Sessions")));
    let footer = shown.last().unwrap();
    assert!(footer.contains("history") && !footer.contains("details"));
}

#[test]
fn nothing_brings_a_code_of_the_terminal_to_the_screen() {
    let mut board = on("at-work");
    foul_words::put_in(&mut board);
    for size in [WIDE, (200, 60)] {
        foul_words::assert_harmless(&draw(&board, size));
    }
}

#[test]
fn an_open_page_leaves_the_header_its_colours() {
    for (name, word) in [
        ("rooms", "Rooms"),
        ("usage", "Limits"),
        ("settings", "envai"),
    ] {
        let board = on(name);
        let drawn = draw(&board, WIDE);
        assert_eq!(drawn[(2, 1)].fg, role(&board, Role::Bright), "{name}");
        let (_, y) = find(&drawn, word).unwrap();
        assert_eq!(y, 1, "{name}");
    }
}
