//! The panel: what of the list is in sight, and what an entry says.

use super::*;
use crate::ui::dashboard::scrollbar;

/// The column of the bar beside the list.
const EDGE: u16 = 35;

fn panel(board: &Dashboard, size: (u16, u16)) -> Vec<String> {
    let shown = text(board, size);
    let row = |row: &String| row.chars().take(EDGE.into()).collect();
    shown.iter().map(row).collect()
}

#[test]
fn entries_give_up_their_air_and_then_the_list_scrolls() {
    // The panel is 25 lines high on a screen of 30 and 37 on one of 42.
    for (height, count, shown, step) in [
        (30, 5, 5, 5),
        (30, 6, 6, 4),
        (30, 7, 7, 3),
        (30, 8, 8, 3),
        (30, 9, 7, 3),
        (30, 60, 7, 3),
        (42, 7, 7, 5),
        (42, 8, 8, 4),
        (42, 12, 12, 3),
        (42, 13, 11, 3),
    ] {
        let drawn = draw(&with_profiles(count, 0), (LEAST.0, height));
        let rows = named(&panel(&with_profiles(count, 0), (LEAST.0, height)));
        assert_eq!(rows.len(), shown, "{count} on {height}");
        let even = rows.windows(2).all(|pair| pair[1] - pair[0] == step);
        assert!(even, "{count} on {height}: {rows:?}");
        for row in &rows {
            assert!(lines(&drawn)[*row + 2].contains("Claude Max 5x"), "{count}");
        }
        let has_bar = (0..height).any(|y| drawn[(EDGE, y)].symbol() == "↑");
        assert_eq!(has_bar, count > shown, "{count}");
        assert_eq!(find(&drawn, " others").is_some(), count > shown, "{count}");
    }
}

#[test]
fn the_list_goes_with_the_selection_and_the_others_are_counted() {
    for (selected, first) in [(0, 0), (3, 0), (4, 1), (20, 17), (39, 33)] {
        let shown = panel(&with_profiles(40, selected), LEAST);
        let name = |n: &usize| shown[*n].trim_start_matches('▌').trim()[..9].to_owned();
        let in_sight: Vec<_> = named(&shown).iter().map(name).collect();
        let wanted = (first..first + 7).map(|n| format!("client-{n:02}"));
        assert_eq!(in_sight, wanted.collect::<Vec<_>>(), "{selected}");
        assert!(shown.iter().any(|row| row.contains("   +33 others")));
    }
}

#[test]
fn only_the_selected_one_stands_on_a_ground_with_a_bar_in_its_hue() {
    for (count, over, high) in [(4, 1, 5), (7, 0, 3), (30, 0, 3)] {
        let board = with_profiles(count, 1);
        let drawn = draw(&board, LEAST);
        let ground = role(&board, Role::Selected);
        let of_it = |y: &u16| drawn[(20, *y)].bg == ground;
        let name = named(&panel(&board, LEAST))[1] as u16;
        let rows: Vec<_> = (3..LEAST.1 - 2).filter(of_it).collect();
        let wanted: Vec<_> = (name - over..name - over + high).collect();
        assert_eq!(rows, wanted, "{count}");
        for y in 3..LEAST.1 - 2 {
            let edge = &drawn[(0, y)];
            assert_eq!(edge.symbol() == "▌", rows.contains(&y), "{count} at {y}");
            if rows.contains(&y) {
                assert_eq!(edge.fg, board.look.paint.hue(1));
                assert_ne!(drawn[(36, y)].bg, ground);
            }
        }
    }
}

#[test]
fn a_gauge_has_its_profile_s_hue_until_the_limit_is_near() {
    let mut board = on("browse");
    let paint = board.look.paint;
    let bright = role(&board, Role::Bright);
    let drawn = draw(&board, WIDE);
    let of = |n: usize, share: &str| {
        let (x, y) = find(&drawn, share).unwrap();
        assert!(
            x + (share.len() as u16) == 33,
            "{share} ends with the gauge"
        );
        let gauge = &drawn[(3, y + 1)];
        assert_eq!(drawn[(32, y + 1)].symbol(), "▄", "{share}");
        assert_eq!(drawn[(33, y + 1)].symbol(), " ", "{share}");
        let number = drawn[(x + share.find(' ').unwrap() as u16 + 1, y)].fg;
        (gauge.fg == paint.hue(n), gauge.fg, number)
    };
    let shares: Vec<_> = lines(&drawn)
        .iter()
        .filter_map(|row| {
            let row: String = row.chars().take(33).collect();
            let at = row.rfind("week").or_else(|| row.rfind("5 h"))?;
            Some(row[at..].replace("5 h", "h").to_owned())
        })
        .collect();
    assert_eq!(shares.len(), 4, "{shares:?}");
    for (n, share) in shares.iter().enumerate() {
        let percent: u8 = share[share.find(' ').unwrap() + 1..share.len() - 1]
            .parse()
            .unwrap();
        let (in_hue, gauge, number) = of(n, share);
        match percent {
            85.. => assert_eq!((gauge, number), (paint.clay(), paint.clay())),
            60.. => assert_eq!((gauge, number), (paint.straw(), paint.straw())),
            _ => assert!(in_hue && number == bright, "{share}"),
        }
    }

    board.seen.limits.clear();
    let shown = panel(&board, WIDE);
    let row = shown.iter().position(|row| row.contains("  main")).unwrap();
    let why = &shown[row + 1];
    assert!(why.contains("limit") || why.contains("reading"), "{why}");
    assert!(!shown[row].contains('%') && !why.contains('▄'), "{why}");
}

#[test]
fn a_low_share_has_the_hue_and_the_level_comes_at_its_first_point() {
    for (share, level) in [(59, None), (60, Some(Role::Amber)), (85, Some(Role::Red))] {
        let mut board = on("browse");
        let home = board.rows.profiles[1].home.clone();
        let limits = board.seen.limits.get_mut(&home).unwrap();
        limits.week.reported = Some(0);
        limits.five_hours.reported = Some(share);
        limits.five_hours.reached = false;
        let said = format!("5 h {share}%");
        let drawn = draw(&board, WIDE);
        let (x, y) = find(&drawn, &said).unwrap();
        let hue = board.look.paint.hue(1);
        let gauge = level.map_or(hue, |of| role(&board, of));
        assert_eq!(drawn[(3, y + 1)].fg, gauge, "{share}");
        let number = role(&board, level.unwrap_or(Role::Bright));
        assert_eq!(drawn[(x + 4, y)].fg, number, "{share}");
    }
}

#[test]
fn the_bar_beside_the_list_tells_where_the_selected_one_is() {
    let thumb = |selected| {
        let drawn = draw(&with_profiles(40, selected), LEAST);
        let is_thumb = |y: &u16| drawn[(EDGE, *y)].symbol() == scrollbar::THUMB;
        let rows: Vec<_> = (3..LEAST.1 - 2).filter(is_thumb).collect();
        (rows[0], *rows.last().unwrap())
    };
    // Its ends are the arrows on the first and the last line of the panel.
    assert_eq!(thumb(0).0, 4);
    assert_eq!(thumb(39).1, LEAST.1 - 4);
    assert!(thumb(20).0 > thumb(0).0 && thumb(20).1 < thumb(39).1);
}

#[test]
fn a_long_name_takes_the_window_s_place_and_then_loses_its_end() {
    let mut board = on("browse");
    let mut first = |name: &str| {
        board.rows.profiles[0].name = name.into();
        let shown = panel(&board, WIDE);
        shown[5].trim_start_matches('▌').trim().to_owned()
    };
    // 30 cells: the name, a blank and `5 h 92%`.
    let whole = "a-name-of-22-letters-x";
    assert_eq!(first(whole), format!("{whole} 5 h 92%"));
    let longer = "a-name-of-23-letters-xy";
    assert_eq!(first(longer), format!("{longer}    92%"));
    let longest = "a-name-of-26-letters-xy-az";
    assert_eq!(first(longest), format!("{longest} 92%"));
    let cut = first("a-name-of-27-letters-xy-abz");
    assert!(
        cut.ends_with("… 92%") && cut.starts_with("a-name-of-27"),
        "{cut}"
    );
    assert_eq!(cut.chars().count(), 30);
}

#[test]
fn a_login_that_ends_stands_in_the_place_of_the_plan() {
    let board = on("login-ended");
    let shown = panel(&board, WIDE);
    let under = |name: &str| {
        let row = shown.iter().position(|row| row.contains(name)).unwrap();
        shown[row + 2].trim_start_matches('▌').trim().to_owned()
    };
    assert!(under("  main").contains("login ends"), "{shown:?}");
    assert!(under("  work").contains("login ended"), "{shown:?}");
    let paint = board.look.paint;
    assert_eq!(colour_of(&draw(&board, WIDE), "login ended"), paint.clay());
}

#[test]
fn an_agent_with_no_profile_says_its_state_and_has_no_gauge() {
    let board = on("never-started");
    let shown = panel(&board, WIDE);
    let row = shown
        .iter()
        .position(|row| row.contains("  Codex"))
        .unwrap();
    assert!(shown[row + 1].contains("installed, never started"));
    assert!(!shown[row].contains('%') && !shown[row + 1].contains('▄'));
}

#[test]
fn the_key_of_a_new_profile_is_at_the_foot_where_it_has_air_over_it() {
    let key = "n new profile";
    let of = |count, height| {
        let drawn = draw(&with_profiles(count, 0), (LEAST.0, height));
        find(&drawn, key).map(|(x, y)| (x, height - y))
    };
    assert_eq!(of(4, 30), Some((3, 4)), "one line over the panel's end");
    // The ground of the fourth ends 3 lines over the end of a panel of 23.
    assert_eq!(of(4, 27), Some((3, 4)));
    assert_eq!(of(4, 26), None, "no air");
    assert_eq!(of(5, 30), None);
    assert_eq!(of(60, 30), None, "that line counts the others");
    let mut board = with_profiles(4, 0);
    assert_eq!(
        board.press(ratatui::crossterm::event::KeyCode::Char('n')),
        None
    );
    assert!(
        find(&draw(&board, LEAST), "new profile").is_some(),
        "it is what it says"
    );
}
