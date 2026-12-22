//! The panel of the profiles: what of it is in sight, what an entry says, the
//! tree from the folder and the line to the sessions.

use super::*;
use crate::ui::listing::Starts;

/// The column of the panel's right frame.
fn edge(width: u16) -> u16 {
    (width * 15 / 32).min(84) - 1
}

/// The rows of the bar beside the list, from the first to the last.
fn bar_rows(buffer: &Buffer) -> Vec<u16> {
    let x = edge(buffer.area.width);
    let ends = |y: &u16| ["↑", "↓"].contains(&buffer[(x, *y)].symbol());
    (0..buffer.area.height).filter(ends).collect()
}

#[test]
fn an_entry_keeps_its_three_lines_however_many_there_are() {
    // The panel is 21 lines high on a screen of 30 and 33 on one of 42: 4
    // entries with air and 7, or 6 and 10 without it.
    for (height, count, shown, step) in [
        (30, 4, 4, 4),
        (30, 5, 5, 3),
        (30, 6, 6, 3),
        (30, 7, 5, 3),
        (30, 60, 5, 3),
        (42, 7, 7, 4),
        (42, 8, 8, 3),
        (42, 10, 10, 3),
        (42, 11, 9, 3),
    ] {
        let drawn = draw(&with_profiles(count, 0), (LEAST.0, height));
        let rows = named(&lines(&drawn));
        assert_eq!(rows.len(), shown, "{count} on {height}");
        let even = rows.windows(2).all(|pair| pair[1] - pair[0] == step);
        assert!(even, "{count} on {height}: {rows:?}");
        for row in &rows {
            assert!(lines(&drawn)[*row].contains("Claude Max 5x"), "{count}");
        }
        assert_eq!(bar_rows(&drawn).len(), 2 * usize::from(count > shown));
        let others = lines(&drawn).iter().any(|row| row.contains("other"));
        assert_eq!(others, count > shown, "{count}");
    }
}

#[test]
fn the_list_goes_with_the_selection_and_the_others_are_counted() {
    let mut thumbs = Vec::new();
    for (selected, first) in [(0, 0), (3, 1), (4, 2), (20, 18), (37, 35), (39, 35)] {
        let drawn = draw(&with_profiles(40, selected), LEAST);
        let shown = lines(&drawn);
        let name = |n: &usize| shown[*n].chars().skip(10).take(9).collect::<String>();
        let in_sight: Vec<_> = named(&shown).iter().map(name).collect();
        let wanted: Vec<_> = (first..first + 5)
            .map(|n| format!("client-{n:02}"))
            .collect();
        assert_eq!(in_sight, wanted, "{selected}");
        assert!(shown.iter().any(|row| row.contains("  +35 others")));
        let on_bar = |y: &u16| drawn[(edge(LEAST.0), *y)].symbol() == "█";
        thumbs.push((0..LEAST.1).find(on_bar).expect("it says where one is"));
    }
    assert!(thumbs.is_sorted() && thumbs[0] < thumbs[3] && thumbs[3] < thumbs[5]);
}

#[test]
fn only_the_selected_one_stands_on_a_ground_of_its_own() {
    let board = with_profiles(4, 1);
    let drawn = draw(&board, LEAST);
    let selected = role(&board, Role::Selected);
    let rows = named(&lines(&drawn));
    for (n, row) in rows.iter().enumerate() {
        for y in *row..row + 3 {
            let grounds = [8, 20, edge(LEAST.0) - 1].map(|x| drawn[(x, y as u16)].bg == selected);
            assert_eq!(grounds, [n == 1; 3], "{n}");
            assert_ne!(drawn[(edge(LEAST.0), y as u16)].bg, selected);
        }
    }
    let plain = draw(&drawn_in_no_colour(), WIDE);
    let (x, y) = find(&plain, "┃work ●").expect("the mark of the selected one");
    assert_eq!(plain[(x, y + 2)].symbol(), "┃");
    assert_eq!(plain[(x, y + 3)].symbol(), " ");
    assert!(find(&drawn, "┃client").is_none(), "its ground says it");
}

fn drawn_in_no_colour() -> Dashboard {
    board("at-work", &SKIN, Depth::None)
}

fn start_here(board: &mut Dashboard, which: &[usize]) {
    let here = &mut board.rows.here.starts;
    let like = here[0].clone();
    let starts = which.iter().map(|n| Starts {
        profile: board.rows.profiles[*n].home.clone(),
        ..like.clone()
    });
    *here = starts.collect();
}

/// The column the tree stands in, from its words to its end.
fn trunk(buffer: &Buffer) -> String {
    let Some((x, y)) = find(buffer, "◉ this folder starts") else {
        return String::new();
    };
    let below = (y + 1..buffer.area.height).map(|y| buffer[(x, y)].symbol());
    below
        .take_while(|shape| *shape != " " && *shape != "─")
        .collect()
}

#[test]
fn the_tree_joins_the_profiles_that_start_here_and_ends_at_the_last() {
    for (which, shape) in [
        (&[0][..], "│└"),
        (&[1], "│││││└"),
        (&[0, 2], "│├│││││││└"),
        (&[0, 1, 3], "│├│││├│││││││└"),
    ] {
        let mut board = with_profiles(4, 0);
        start_here(&mut board, which);
        let drawn = draw(&board, WIDE);
        assert_eq!(trunk(&drawn), shape, "{which:?}");
        for (n, row) in named(&lines(&drawn)).into_iter().enumerate() {
            let y = row as u16;
            let is_on = which.contains(&n);
            let node = &drawn[(8, y)];
            assert_eq!(node.symbol(), if is_on { "◉" } else { "○" });
            let arm: String = (5..8).map(|x| drawn[(x, y)].symbol()).collect();
            assert_eq!(arm, if is_on { "───" } else { "   " }, "{n}");
        }
    }
    let none = draw(&with_profiles(4, 0), WIDE);
    assert!(find(&none, "this folder starts").is_none());
}

#[test]
fn the_tree_goes_on_only_to_what_is_out_of_sight_below() {
    let shape = |selected, which: &[usize]| {
        let mut board = with_profiles(40, selected);
        start_here(&mut board, which);
        let drawn = draw(&board, LEAST);
        (trunk(&drawn), find(&drawn, "this folder starts  client"))
    };
    let whole = "├││││││││││││││┊";
    let (first_and_last, _) = shape(0, &[0, 39]);
    assert_eq!(first_and_last, whole);
    assert_eq!(shape(0, &[0, 4]).0, "├│││││││││││└");
    // 18 to 22 are in sight: what starts here over them is no end of a line.
    assert_eq!(shape(20, &[0, 19]).0, "│││└");
    for which in [&[0][..], &[39], &[0, 39]] {
        let (trunk, words) = shape(20, which);
        assert_eq!(trunk, "", "{which:?}: a line to nowhere");
        assert!(words.is_some(), "{which:?}: their names stand in its place");
    }
}

#[test]
fn names_of_what_starts_here_stay_in_the_panel() {
    let mut board = with_profiles(40, 20);
    for n in [0, 1, 2] {
        board.rows.profiles[n].name = "client-of-a-long-name".repeat(2);
    }
    start_here(&mut board, &[0, 1, 2]);
    let drawn = draw(&board, LEAST);
    let (_, y) = find(&drawn, "this folder starts  client").unwrap();
    assert_eq!(drawn[(edge(LEAST.0), y)].symbol(), "↑");
}

/// What stands on the row of the selected one from the panel's frame to the
/// sessions' line.
fn joined(board: &Dashboard, size: (u16, u16)) -> Vec<String> {
    let drawn = draw(board, size);
    let selected = board.rows.selected;
    let y = named(&lines(&drawn))
        .into_iter()
        .find(|row| lines(&drawn)[*row].contains(&format!("client-{selected:02}")))
        .expect("the selected one is in sight") as u16;
    let row = (edge(size.0)..edge(size.0) + 10).map(|x| drawn[(x, y)].symbol().to_owned());
    row.collect()
}

#[test]
fn the_line_to_the_sessions_begins_at_the_selected_one_wherever_it_stands() {
    let mut on_thumb = 0;
    for size in [LEAST, WIDE, (128, 24), (200, 60)] {
        for count in [1, 4, 6, 7, 40] {
            for selected in 0..count {
                let row = joined(&with_profiles(count, selected), size);
                let what = format!("{selected} of {count} at {size:?}: {row:?}");
                match row[0].as_str() {
                    "█" => on_thumb += 1,
                    other => assert_eq!(other, "━", "{what}"),
                }
                assert!(row[1..9].iter().all(|cell| cell == "━"), "{what}");
                let ends: &[&str] = match selected {
                    0 => &["○"],
                    _ => &["○", "┙"],
                };
                assert!(ends.contains(&row[9].as_str()), "{what}");
            }
        }
    }
    assert!(on_thumb > 0, "the bar still says where one is");
}

#[test]
fn the_line_comes_in_on_a_session_between_two_or_under_them_all() {
    let mut board = on("at-work");
    let ends = |board: &Dashboard| {
        let drawn = draw(board, WIDE);
        let x = edge(WIDE.0) + 9;
        let name = &board.rows.current().unwrap().name;
        let named = |row: &String| {
            let entry = row.chars().skip(8).collect::<String>();
            entry.starts_with(&format!("◉ {name}")) || entry.starts_with(&format!("○ {name}"))
        };
        let y = lines(&drawn).iter().position(named).unwrap() as u16;
        let under = drawn[(x, y + 1)].symbol().to_owned();
        (drawn[(x, y)].symbol().to_owned(), under)
    };
    // The sessions are three lines apart, the profiles four.
    let sessions = with_sessions_of_work(&mut board);
    let mut at = |n: usize| {
        board.rows.selected = n;
        let home = board.rows.current().unwrap().home.clone();
        board.seen.recent.insert(home, sessions.clone());
        board.seen.live.clear();
        ends(&board)
    };
    assert_eq!(at(0), ("○".into(), "│".into()));
    assert_eq!(at(1), ("┥".into(), "│".into()));
    assert_eq!(at(3), ("┙".into(), " ".into()));
}

fn with_sessions_of_work(board: &mut Dashboard) -> Vec<crate::core::talks::Talk> {
    let home = board.rows.profiles[1].home.clone();
    let mut talks = board.seen.recent[&home].clone();
    talks.truncate(3);
    let like = talks[0].clone();
    while talks.len() < 3 {
        talks.push(crate::core::talks::Talk {
            id: format!("more-{}", talks.len()),
            ..like.clone()
        });
    }
    talks
}

#[test]
fn a_gauge_is_calm_until_the_limit_is_near() {
    let mut board = on("browse");
    let paint = board.look.paint;
    let drawn = draw(&board, WIDE);
    let of = |percent: &str| {
        let (x, y) = find(&drawn, percent).unwrap();
        let resets = drawn[(edge(WIDE.0) - 2, y)].fg;
        (drawn[(20, y)].fg, drawn[(x, y)].fg, resets)
    };
    let bright = role(&board, Role::Bright);
    assert_eq!(of("40%").0, paint.accent());
    assert_eq!(of("40%").1, bright);
    assert_eq!(of("92%"), (paint.clay(), paint.clay(), paint.clay()));
    assert_eq!(of("71%"), (paint.straw(), paint.straw(), paint.label()));
    assert_eq!(of("30%").2, role(&board, Role::Text), "the selected one's");
    let (x, y) = find(&drawn, "12%").unwrap();
    assert_eq!(
        (drawn[(20, y)].fg, drawn[(x, y)].fg),
        (paint.accent(), bright)
    );

    board.seen.limits.clear();
    let shown = text(&board, WIDE);
    let row = shown.iter().position(|row| row.contains("○ main")).unwrap();
    let why = &shown[row + 1];
    assert!(
        why.contains("limit data") || why.contains("reading"),
        "{why}"
    );
    let panel: String = shown[row + 1].chars().take(60).collect();
    assert!(!panel.contains('%') && !panel.contains('━'), "{panel}");
}

#[test]
fn the_words_of_an_entry_end_one_before_its_ground_and_the_bar_covers_none() {
    let like = on("browse");
    let mut board = with_profiles(30, 0);
    for profile in &mut board.rows.profiles {
        profile.home = like.rows.profiles[0].home.clone();
    }
    board.seen.limits = like.seen.limits.clone();
    for size in [LEAST, (120, 30), WIDE, (200, 60)] {
        let row = |drawn: &Buffer| {
            let (_, y) = find(drawn, "92%").unwrap();
            let row = lines(drawn).remove(usize::from(y));
            row.chars()
                .skip(9)
                .take(edge(size.0) as usize - 9)
                .collect::<String>()
        };
        let cut = draw(&board, size);
        assert!(!bar_rows(&cut).is_empty(), "{size:?}");
        let cut = row(&cut);
        assert!(cut.ends_with(" 2 h 10 min "), "{size:?}: {cut}");
        let mut few = with_profiles(1, 0);
        few.rows.profiles[0].home = like.rows.profiles[0].home.clone();
        few.seen.limits = like.seen.limits.clone();
        assert_eq!(row(&draw(&few, size)), cut, "{size:?}");
    }
}

#[test]
fn work_is_told_after_the_name() {
    let board = on("at-work");
    let drawn = draw(&board, WIDE);
    let (x, y) = find(&drawn, "work ●").expect("it is at work");
    assert_eq!(drawn[(x + 5, y)].fg, board.look.paint.moss());
    assert!(find(&drawn, "main ●").is_none());
}

#[test]
fn a_login_that_ends_stands_beside_the_plan_and_in_its_place_where_both_do_not_fit() {
    let mut board = on("login-ended");
    let said = |board: &Dashboard, name: &str| {
        let shown = text(board, WIDE);
        let row = shown.iter().find(|row| {
            let entry: String = row.chars().skip(10).collect();
            entry.starts_with(name)
        });
        let row: String = row.unwrap().chars().take(edge(WIDE.0).into()).collect();
        row.trim_end().to_owned()
    };
    assert!(said(&board, "main").ends_with(" Claude Max 5x  login ends"));
    assert!(said(&board, "work").ends_with(" Claude Team  login ended"));
    let drawn = draw(&board, WIDE);
    let paint = board.look.paint;
    assert_eq!(colour_of(&drawn, "login ends"), paint.straw());
    assert_eq!(colour_of(&drawn, "login ended"), paint.clay());
    board.rows.profiles[0].name = "a-name-of-many-letters".into();
    let long = said(&board, "a-name");
    assert!(long.contains("a-name-of-many-letters  "), "{long}");
    assert!(long.ends_with("  login ends") && !long.contains("Claude"));
}

#[test]
fn a_long_name_gives_way_to_the_plan_and_keeps_its_beginning() {
    let mut board = on("at-work");
    board.rows.profiles[1].name = "name-of-many-letters".repeat(4);
    let row = |board: &Dashboard| {
        let shown = text(board, LEAST);
        let row = shown.iter().find(|row| row.contains("◉ name-of")).unwrap();
        row.chars().take(edge(LEAST.0).into()).collect::<String>()
    };
    let shown = row(&board);
    assert!(shown.contains("… ●  Claude Team "), "{shown}");
    board.rows.profiles[1].identity.plan =
        Some("a plan of very many words indeed, more than fit".into());
    let shown = row(&board);
    assert!(shown.contains("◉ name-of… ●  "), "{shown}");
}

#[test]
fn an_agent_with_no_profile_says_its_whole_state_and_has_no_gauge() {
    let board = on("never-started");
    let drawn = draw(&board, LEAST);
    let (x, y) = find(&drawn, "○ Codex").expect("in the list");
    let y = y + 1;
    let said: String = (0..edge(LEAST.0)).map(|x| drawn[(x, y)].symbol()).collect();
    assert!(said.contains("  installed, never started  "), "{said}");
    assert!(!said.contains('●') && !said.contains('%'), "{said}");
    assert_eq!(x, 8);
    assert_eq!(drawn[(8, y)].bg, role(&board, Role::Selected));
    assert!(find(&drawn, "not installed").is_some());
}
