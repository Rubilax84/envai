//! The logo with the lines from it, and the one line in its place.

use super::*;

const LOGO: &str = "▔▔▔▔▔";

#[test]
fn the_logo_stands_from_its_size_and_below_it_a_node_and_the_name() {
    let mut board = on("at-work");
    for (size, has_logo) in [((100, 30), true), ((99, 30), false), ((100, 29), false)] {
        let shown = text(&board, size);
        assert_eq!(shown[1].contains(LOGO), has_logo, "{size:?}");
        assert_eq!(shown[0].starts_with(" ◉ envai  "), !has_logo, "{size:?}");
        let top = shown[..5].join("");
        assert!(top.contains("10:00"), "{size:?}");
        assert!(top.contains("~/shop"), "{size:?}");
        assert!(top.contains("awaiting summary"), "{size:?}");
    }
    board.seen.utc_offset = None;
    for size in [WIDE, (80, 24)] {
        assert!(!text(&board, size)[..5].join("").contains("10:00"));
    }
}

#[test]
fn a_line_of_air_is_under_the_header_until_the_screen_is_low() {
    let first = |height| {
        let shown = text(&on("browse"), (100, height));
        let first = shown.iter().skip(1).position(|row| !row.trim().is_empty());
        first.unwrap()
    };
    assert_eq!((first(20), first(19)), (1, 0));
}

/// The rows of the words, and the corner each line from the logo turns on.
fn noticed(board: &Dashboard, size: (u16, u16)) -> (u16, Vec<String>) {
    let drawn = draw(board, size);
    let (_, folder) = find(&drawn, "● ~/shop").expect("the folder on its line");
    let shown = lines(&drawn);
    let rows = shown[usize::from(folder) + 1..5].iter();
    let rows = rows.map(|row| row.chars().skip(45).collect::<String>());
    let rows = rows.filter(|row| row.contains('○'));
    (folder, rows.collect())
}

#[test]
fn each_thing_to_look_at_has_a_line_and_three_begin_higher() {
    let mut board = on("browse");
    assert_eq!(noticed(&board, WIDE), (2, vec![]));

    board.seen.newer = on("news").seen.newer;
    let (folder, one) = noticed(&board, WIDE);
    assert_eq!((folder, one.len()), (2, 1));
    assert!(one[0].starts_with("└──") && one[0].contains("○ 9.8.7 is out"));

    board = on("news");
    let (folder, two) = noticed(&board, WIDE);
    assert_eq!((folder, two.len()), (2, 2));
    assert!(
        two[0].starts_with('├') && two[1].starts_with('└'),
        "{two:?}"
    );

    board.seen.rooms.rows = on("at-work").seen.rooms.rows.take();
    for size in [LEAST, WIDE] {
        let (folder, three) = noticed(&board, size);
        assert_eq!((folder, three.len()), (1, 3), "{size:?}");
        let corners = three.iter().map(|row| row.chars().next().unwrap());
        assert_eq!(corners.collect::<String>(), "├├└", "{size:?}");
    }
    let drawn = draw(&board, WIDE);
    assert_eq!(colour_of(&drawn, "9.8.7 is out"), board.look.paint.straw());
}

#[test]
fn the_line_to_the_folder_grows_with_the_screen_to_its_longest() {
    let of = |width| {
        let drawn = draw(&on("browse"), (width, 30));
        assert_eq!(drawn[(45, 2)].symbol(), "◉");
        find(&drawn, "● ~/shop").unwrap().0 - 46
    };
    assert_eq!([100, 110, 124, 200].map(of), [2, 7, 14, 14]);
}

#[test]
fn the_words_beside_the_logo_leave_the_time_and_the_version_alone() {
    let mut board = on("news");
    board.seen.rooms.rows = on("at-work").seen.rooms.rows.take();
    board.rows.here.dir = format!("/a{}/its-end", "/long".repeat(30)).into();
    let version = format!("  envai {}", env!("CARGO_PKG_VERSION"));
    for size in [LEAST, WIDE] {
        let shown = text(&board, size);
        assert!(shown[1].contains('…') && shown[1].contains("its-end"));
        assert!(shown[2].trim_end().ends_with("  10:00"), "{}", shown[2]);
        assert!(shown[3].trim_end().ends_with(&version), "{}", shown[3]);
        assert!(shown[..5].iter().all(|row| row.ends_with("  ")));
    }
}

#[test]
fn a_long_folder_and_a_long_notice_end_before_what_stands_at_the_right() {
    let mut board = on("at-work");
    board.rows.here.dir = format!("/a{}/its-end", "/long".repeat(30)).into();
    let rooms = rooms_of(&mut board);
    let open = rooms.iter().find(|room| room.name == "search").unwrap();
    let more = vec![open.clone(); 11];
    rooms.extend(more);
    let shown = text(&board, LEAST);
    assert!(shown[2].contains("its-end  10:00  "), "{}", shown[2]);
    let version = format!("…  envai {}  ", env!("CARGO_PKG_VERSION"));
    assert!(shown[3].contains("rooms: 12 open"), "{}", shown[3]);
    assert!(shown[3].ends_with(&version), "{}", shown[3]);
}
