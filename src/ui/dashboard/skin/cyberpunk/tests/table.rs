//! The table of limits: what of it is in sight, and what an entry says.

use super::*;

/// The rows of the bar beside the table, from the first to the last.
fn bar_rows(buffer: &Buffer) -> Vec<u16> {
    let last = buffer.area.width - 1;
    let ends = |y: &u16| ["↑", "↓"].contains(&buffer[(last, *y)].symbol());
    (0..buffer.area.height).filter(ends).collect()
}

#[test]
fn an_entry_keeps_its_two_lines_however_many_there_are() {
    // The lines for the entries are 9 on a screen of 30, and one more for
    // each line it is higher: the last one that fits fits to the line.
    for (height, count, shown, step) in [
        (30, 3, 3, 3),
        (30, 4, 4, 2),
        (30, 5, 4, 2),
        (30, 40, 4, 2),
        (31, 5, 5, 2),
        (31, 6, 4, 2),
        (32, 4, 4, 3),
    ] {
        let drawn = draw(&with_profiles(count, 0), (LEAST.0, height));
        let rows = named(&lines(&drawn));
        assert_eq!(rows.len(), shown, "{count}");
        assert!(rows.windows(2).all(|pair| pair[1] - pair[0] == step));
        for row in &rows {
            assert!(lines(&drawn)[row + 1].contains("Claude Max 5x"), "{count}");
        }
        let (first, last) = (rows[0] as u16, rows[shown - 1] as u16 + 2);
        let bar = if count > shown {
            vec![first, last]
        } else {
            vec![]
        };
        assert_eq!(bar_rows(&drawn), bar, "{count}");
        let others = lines(&drawn).iter().any(|row| row.contains("other"));
        assert_eq!(others, count > shown, "{count}");
    }
}

#[test]
fn the_table_goes_with_the_selection_and_the_others_are_counted() {
    let mut thumbs = Vec::new();
    for (selected, first) in [(0, 0), (3, 1), (4, 2), (20, 18), (39, 36)] {
        let drawn = draw(&with_profiles(40, selected), LEAST);
        let shown = lines(&drawn);
        let name = |n: &usize| shown[*n].chars().skip(3).take(9).collect::<String>();
        let in_sight: Vec<_> = named(&shown).iter().map(name).collect();
        let wanted: Vec<_> = (first..first + 4)
            .map(|n| format!("client-{n:02}"))
            .collect();
        assert_eq!(in_sight, wanted, "{selected}");
        let (_, y) = find(&drawn, &format!("client-{selected:02}")).unwrap();
        assert_eq!(drawn[(0, y)].symbol(), "█", "{selected}");
        assert!(shown.iter().any(|row| row.starts_with(" +36 others")));
        let on_bar = |y: &u16| drawn[(LEAST.0 - 1, *y)].symbol() == "█";
        thumbs.push((0..LEAST.1).find(on_bar).expect("it says where one is"));
    }
    assert!(thumbs.is_sorted() && thumbs[0] < thumbs[3] && thumbs[3] < thumbs[4]);
}

#[test]
fn the_neighbours_of_the_selected_one_are_in_sight_on_both_sides() {
    // A screen of 30 has four entries in sight, one of 32 five.
    for (height, fit, cases) in [
        (
            30,
            4,
            [(1, 0), (2, 0), (3, 1), (20, 18), (37, 35), (38, 36)],
        ),
        (
            32,
            5,
            [(1, 0), (2, 0), (3, 1), (20, 18), (37, 35), (38, 35)],
        ),
    ] {
        for (selected, first) in cases {
            let shown = text(&with_profiles(40, selected), (LEAST.0, height));
            let rows = named(&shown);
            assert_eq!(rows.len(), fit, "{height}");
            let has = |row: usize, n: usize| shown[row].contains(&format!("client-{n:02}"));
            assert!(has(rows[0], first), "{selected} of {fit}");
            assert!(has(rows[fit - 1], first + fit - 1), "{selected} of {fit}");
            assert!(first < selected && selected < first + fit - 1);
        }
    }
}

#[test]
fn with_room_for_one_entry_it_is_the_selected_one() {
    let lowest = |selected| {
        let board = with_profiles(7, selected);
        let heights = (12..30).map(|height| draw(&board, (LEAST.0, height)));
        let mut tables = heights.filter(|drawn| find(drawn, "resets in").is_some());
        tables.next().expect("a screen as low as the table takes")
    };
    for selected in [0, 3, 6] {
        let drawn = lowest(selected);
        let shown = lines(&drawn);
        let rows = named(&shown);
        assert_eq!(rows.len(), 1, "{shown:#?}");
        assert!(shown[rows[0]].contains(&format!("client-{selected:02}")));
        assert_eq!(bar_rows(&drawn), [rows[0] as u16, rows[0] as u16 + 2]);
        assert!(shown[rows[0] + 2].starts_with(" +6 others"));
    }
}

#[test]
fn the_bar_covers_neither_the_corner_nor_when_a_limit_resets() {
    let like = on("at-work");
    for size in [LEAST, (120, 30), WIDE, (200, 30)] {
        let mut board = with_profiles(30, 0);
        for profile in &mut board.rows.profiles {
            profile.home = like.rows.profiles[0].home.clone();
        }
        board.seen.limits = on("at-work").seen.limits;
        let cut = draw(&board, size);
        let (x, y) = (size.0 - 3, named(&lines(&cut))[0] as u16 + 1);
        assert_eq!(cut[(x, y)].symbol(), "◢", "{size:?}");
        assert_eq!(cut[(x + 1, y)].symbol(), " ", "{size:?}");
        board.rows.profiles.truncate(1);
        let whole = draw(&board, size);
        let last_words = |drawn: &Buffer| {
            let row = &lines(drawn)[named(&lines(drawn))[0] + 1];
            let end = row.split('%').next_back().unwrap();
            end.trim_end_matches(['◢', ' ', '█', '↓', '║']).to_owned()
        };
        assert!(last_words(&whole).len() > 4, "{size:?}");
        assert_eq!(last_words(&cut), last_words(&whole), "{size:?}");
        let gauge = |drawn: &Buffer| find(drawn, "5 hours").unwrap().0;
        assert_eq!(gauge(&cut), gauge(&whole), "{size:?}");
        // The gauges give the bar its room, until they are at their widest.
        let last_column = |drawn: &Buffer| {
            let head = lines(drawn).into_iter().find(|row| row.contains("week"));
            head.unwrap().rfind("resets in").unwrap()
        };
        if size.0 < 200 {
            assert_eq!(last_column(&cut) + 2, last_column(&whole), "{size:?}");
        }
    }
}

#[test]
fn a_gauge_is_in_the_profile_s_colour_until_the_limit_is_near() {
    let mut board = on("at-work");
    let paint = board.look.paint;
    let drawn = draw(&board, WIDE);
    let gauge = |buffer: &Buffer, plan: &str, percent: &str| {
        let row = find(buffer, plan).unwrap().1;
        let text = &lines(buffer)[usize::from(row)];
        let number = text.find(percent).unwrap();
        let number = text[..number].chars().count() as u16;
        let from = (0..number)
            .rev()
            .find(|x| buffer[(*x, row)].symbol() == " ");
        let first = (0..from.unwrap())
            .rev()
            .skip_while(|x| buffer[(*x, row)].symbol() == " ")
            .take_while(|x| buffer[(*x, row)].symbol() != " ")
            .last();
        (buffer[(first.unwrap(), row)].fg, buffer[(number, row)].fg)
    };
    let bright = role(&board, Role::Bright);
    assert_eq!(
        gauge(&drawn, "Claude Max 5x", "40%"),
        (paint.hue(0), bright)
    );
    assert_eq!(
        gauge(&drawn, "Claude Max 5x", "92%"),
        (paint.clay(), paint.clay())
    );
    assert_eq!(
        gauge(&drawn, "Codex", "71%"),
        (paint.straw(), paint.straw())
    );
    assert_eq!(gauge(&drawn, "Codex", "12%"), (paint.hue(2), bright));
    let row = find(&drawn, "Claude Max 5x").unwrap().1;
    let resets = lines(&drawn)[usize::from(row)].find("2 h 10 min");
    assert!(resets.is_some());
    assert_eq!(
        colour_of(&drawn, "2 h 10 min"),
        paint.clay(),
        "red to its reset"
    );
    assert_eq!(colour_of(&drawn, "1 h  "), paint.label());

    board.seen.limits.clear();
    let shown = text(&board, WIDE);
    let row = shown.iter().find(|row| row.contains("Claude Max 5x"));
    let row = row.unwrap();
    assert!(
        row.contains("limit data") || row.contains("reading"),
        "{row}"
    );
    assert!(!row.contains('▯'), "{row}");
}

/// The row under the name, or the name's own where it is one line.
fn under_name(board: &Dashboard, name: &str, size: (u16, u16)) -> String {
    let shown = text(board, size);
    let is_named = |row: &String| {
        row[row.chars().next().unwrap().len_utf8()..]
            .trim_start()
            .starts_with(name)
    };
    let at = shown.iter().position(is_named).unwrap();
    shown[at + 1]
        .chars()
        .skip(3)
        .take(24)
        .collect::<String>()
        .trim_end()
        .to_owned()
}

#[test]
fn a_login_that_ends_stands_beside_the_plan_and_in_its_place_where_both_do_not_fit() {
    let mut board = on("login-ended");
    assert_eq!(under_name(&board, "main", WIDE), "login ends");
    assert_eq!(under_name(&board, "work", WIDE), "Claude Team  login ended");
    let drawn = draw(&board, WIDE);
    let paint = board.look.paint;
    assert_eq!(colour_of(&drawn, "login ends"), paint.straw());
    assert_eq!(colour_of(&drawn, "login ended"), paint.clay());
    board.seen.login_ends.clear();
    assert_eq!(under_name(&board, "main", WIDE), "Claude Max 5x");
}

#[test]
fn an_agent_with_no_profile_says_its_whole_state_and_has_no_gauge() {
    let drawn = draw(&on("never-started"), LEAST);
    let shown = lines(&drawn);
    let (x, y) = find(&drawn, "installed, never started").unwrap();
    assert_eq!(x, 3, "in the table, not on the page under it");
    let said = &shown[usize::from(y)];
    assert!(!said.contains('▯') && !said.contains('%'), "{said}");
    assert!(shown.iter().any(|row| row.contains("not installed")));
}
