//! The cards: which stand in the row, and what each says.

use super::*;
use crate::core::usage::{Reported, Usage};
use crate::ui::dashboard::skin::digits::large;

/// Where the first card begins at each side, and how far it is to the next.
const FIRST: (u16, u16) = (2, 3);
const STEP: u16 = 32;

/// The words of the card `n` of a screen of `WIDE`, line by line.
fn card(board: &Dashboard, n: u16) -> Vec<String> {
    card_of(&lines(&draw(board, WIDE)), n)
}

fn card_of(shown: &[String], n: u16) -> Vec<String> {
    let rows = shown.iter().skip(FIRST.1.into()).take(15);
    let from = usize::from(FIRST.0 + n * STEP);
    let inside = |row: &String| row.chars().skip(from).take(28).collect::<String>();
    rows.map(|row| inside(row).trim().to_owned()).collect()
}

fn names(board: &Dashboard, size: (u16, u16)) -> Vec<String> {
    let shown = text(board, size);
    let row = &shown[named(&shown)[0]];
    row.split_whitespace().map(str::to_owned).collect()
}

fn usage_of(board: &mut Dashboard, n: usize) -> &mut Vec<Reported> {
    let home = &board.rows.profiles[n].home;
    match board.seen.usage.get_mut(home) {
        Some(Usage::Reported { windows, .. }) => windows,
        _ => panic!("nothing is reported"),
    }
}

#[test]
fn a_card_says_its_profile_its_tightest_limit_and_the_other_one() {
    let board = on("browse");
    let digits = |share| large(Some(share)).map(|line| line.trim().to_owned());
    let [top, middle, low] = digits(92);
    let band = "▀".repeat(28);
    let gauge = "▄".repeat(24);
    let wanted = [
        &band,
        "",
        "main",
        "Claude Max 5x",
        "",
        &format!("{top} %"),
        &format!("{middle} of 5 hours"),
        &low,
        "",
        "920k · 2 h 10 min",
        &gauge,
        "",
        "week                 40%",
        "400k · reset unknown",
        "",
    ];
    assert_eq!(card(&board, 0), wanted);
    let work = card(&board, 1);
    assert_eq!(work[2], "work         starts here");
    assert!(work[6].ends_with(" of the week"), "{}", work[6]);
    assert_eq!(work[12], "5 hours              30%");
}

#[test]
fn a_hundred_has_room_for_its_digits_and_says_of_what_under_them() {
    let mut board = on("browse");
    let home = board.rows.profiles[1].home.clone();
    let limits = board.seen.limits.get_mut(&home).unwrap();
    limits.five_hours.reported = Some(100);
    let shown = card(&board, 1);
    let [top, middle, _] = large(Some(100));
    assert_eq!(shown[5], format!("{} %", top.trim()));
    assert_eq!(shown[6], middle.trim());
    assert_eq!(shown[8], "of 5 hours");
    let of_the_share = |share| {
        let mut board = on("browse");
        let home = board.rows.profiles[1].home.clone();
        board.seen.limits.get_mut(&home).unwrap().week.reported = Some(share);
        card(&board, 1)
    };
    // `of the week` takes a cell of the card's edge beside two digits.
    assert!(of_the_share(65)[6].ends_with(" of the week"));
    assert_eq!(of_the_share(65)[8], "");
    // A second cell of it is never taken.
    let told = usage_of(&mut board, 2);
    told.truncate(1);
    (told[0].minutes, told[0].group) = (Some(90), Some("X".into()));
    assert_eq!(card(&board, 2)[8], "of 90 min, X");
    // A wider card has it beside three.
    let shown = text(&board, (174, 42));
    assert!(shown[FIRST.1 as usize + 6].contains("██ of 5 hours"));
}

#[test]
fn limits_of_other_models_are_counted() {
    let mut board = on("browse");
    let more = |board: &Dashboard| card(board, 3)[14].clone();
    let shown = card(&board, 3);
    assert_eq!(shown[8], "of the week, Gemini");
    assert_eq!(shown[12], "5 hours, Gemini      12%");
    assert_eq!(more(&board), "and 2 more limits");
    usage_of(&mut board, 3).pop();
    assert_eq!(more(&board), "and 1 more limit");
    usage_of(&mut board, 3).pop();
    assert_eq!(more(&board), "");
    usage_of(&mut board, 3).truncate(1);
    let shown = card(&board, 3);
    assert_eq!(shown[12..], ["", "", ""], "it has no second one");
}

#[test]
fn a_window_that_has_reset_says_so_and_no_share() {
    let mut board = on("browse");
    let home = board.rows.profiles[0].home.clone();
    let limits = board.seen.limits.get_mut(&home).unwrap();
    limits.five_hours.resets = Some(1);
    let shown = card(&board, 0);
    assert!(shown[6].ends_with("of the week"), "{}", shown[6]);
    assert_eq!(shown[12], "5 hours                —");
    assert_eq!(shown[13], "has reset");
    let limits = board.seen.limits.get_mut(&home).unwrap();
    limits.week.resets = Some(1);
    let shown = card(&board, 0);
    assert_eq!(shown[5], "");
    assert_eq!(shown[6], "▀▀▀▀▀▀ of 5 hours");
    assert_eq!(shown[9], "has reset");
    assert!(!shown.join("").contains('%'));
}

#[test]
fn what_is_not_known_is_said_in_words_and_nothing_else_is() {
    let board = on("not-signed-in");
    let empty = card(&board, 1);
    assert_eq!(empty[2], "work         starts here");
    assert_eq!(empty[3], "not signed in");
    assert_eq!(empty[5], "reading Claude usage…");
    assert!(empty[6..].iter().all(String::is_empty), "{empty:?}");
    let wrapped = card(&board, 3);
    assert_eq!(wrapped[5..7], ["reading Antigravity", "usage…"]);
    let ended = card(&on("login-ended"), 1);
    assert_eq!(ended[3], "Claude Team  login ended");
}

#[test]
fn an_agent_with_no_profile_has_its_state_on_a_quiet_card() {
    let board = on("never-started");
    let drawn = draw(&board, WIDE);
    let shown = lines(&drawn);
    let codex = card_of(&shown, 2);
    assert_eq!(codex[2..4], ["Codex", "installed, never started"]);
    assert!(codex[4..].iter().all(String::is_empty), "{codex:?}");
    assert_eq!(card_of(&shown, 3)[3], "not installed");
    let band = |n: u16| drawn[(FIRST.0 + n * STEP, FIRST.1)].fg;
    let paint = board.look.paint;
    assert_eq!(band(0), paint.hue(0));
    assert_eq!(band(1), paint.hue(1));
    assert_eq!(band(2), paint.label());
    // It is chosen as any other.
    let ground = |n: u16| drawn[(FIRST.0 + n * STEP, FIRST.1 + 4)].bg;
    assert_eq!(ground(2), role(&board, Role::Selected));
    assert_eq!(ground(3), role(&board, Role::Panel));
}

#[test]
fn where_it_starts_is_said_shorter_beside_a_long_name() {
    let of = |length: usize| {
        let mut board = on("browse");
        board.rows.profiles[1].name = "n".repeat(length);
        card(&board, 1)[2].clone()
    };
    assert_eq!(of(12), format!("{} starts here", "n".repeat(12)));
    assert_eq!(of(13), format!("{}       here", "n".repeat(13)));
    assert_eq!(of(19), format!("{} here", "n".repeat(19)));
    assert_eq!(of(20), format!("{}… here", "n".repeat(18)));
    // Where nothing is said beside it, it has all of the line.
    let mut board = on("browse");
    board.rows.profiles[0].name = "n".repeat(24);
    assert_eq!(card(&board, 0)[2], "n".repeat(24));
    board.rows.profiles[0].name = "n".repeat(25);
    assert_eq!(card(&board, 0)[2], format!("{}…", "n".repeat(23)));
    let drawn = draw(&on("browse"), WIDE);
    let hue = on("browse").look.paint.hue(1);
    assert_eq!(colour_of(&drawn, "starts here"), hue);
}

#[test]
fn a_gauge_has_its_profile_s_hue_until_the_limit_is_near() {
    for (share, level) in [(59, None), (60, Some(Role::Amber)), (85, Some(Role::Red))] {
        let mut board = on("browse");
        let home = board.rows.profiles[1].home.clone();
        let limits = board.seen.limits.get_mut(&home).unwrap();
        limits.week.reported = Some(share);
        limits.five_hours.reported = Some(share - 1);
        let drawn = draw(&board, WIDE);
        let x = FIRST.0 + STEP + 2;
        let of = |x, line| drawn[(x, FIRST.1 + line)].fg;
        let level = level.map(|of| role(&board, of));
        let hue = board.look.paint.hue(1);
        assert_eq!(of(x, 10), level.unwrap_or(hue), "{share}: the gauge");
        let bright = role(&board, Role::Bright);
        assert_eq!(of(x, 5), level.unwrap_or(bright), "{share}: the digits");
        assert_eq!(of(x + 14, 5), level.unwrap_or(bright), "{share}: the %");
        // The other is a point behind, and has the colour of that.
        let text = role(&board, Role::Text);
        let second = match share {
            85 => role(&board, Role::Amber),
            _ => text,
        };
        assert_eq!(of(x + 23, 12), second, "{share}: the other window");
        assert_eq!(of(x + 23, 10), role(&board, Role::Track), "{share}");
    }
}

#[test]
fn the_selected_card_has_a_ground_of_its_own_and_a_bar_only_without_colour() {
    for depth in [Depth::True, Depth::Indexed, Depth::None] {
        let mut board = board("browse", &SKIN, depth);
        board.message = None;
        board.rows.selected = 2;
        let drawn = draw(&board, WIDE);
        for n in 0..4 {
            let x = FIRST.0 + n * STEP;
            let wanted = match n {
                2 => Role::Selected,
                _ => Role::Panel,
            };
            for (x, line) in [(x, 1), (x + 27, 14)] {
                let ground = drawn[(x, FIRST.1 + line)].bg;
                assert_eq!(ground, role(&board, wanted), "{n} {depth:?}");
            }
            let has_bar = |line: u16| drawn[(x, FIRST.1 + line)].symbol() == "▌";
            let bars = (0..15).filter(|line| has_bar(*line)).collect::<Vec<_>>();
            let wanted = match n == 2 && depth == Depth::None {
                true => (2..15).collect(),
                false => Vec::new(),
            };
            assert_eq!(bars, wanted, "{n} {depth:?}");
        }
        let ground = role(&board, Role::Ground);
        assert_eq!(drawn[(FIRST.0 + 28, FIRST.1 + 1)].bg, ground);
        assert_eq!(drawn[(FIRST.0, FIRST.1 + 15)].bg, ground);
    }
}

#[test]
fn the_row_goes_with_the_selection_and_the_others_are_counted_at_each_side() {
    for (selected, first, before, after) in [
        (0, 0, "", "+6 others →"),
        (2, 0, "", "+6 others →"),
        (3, 1, "← +1 other", "+5 others →"),
        (7, 5, "← +5 others", "+1 other →"),
        (9, 6, "← +6 others", ""),
    ] {
        let board = with_profiles(10, selected);
        let wanted = (first..first + 4).map(|n| format!("client-{n:02}"));
        assert_eq!(names(&board, WIDE), wanted.collect::<Vec<_>>());
        let line = &text(&board, WIDE)[usize::from(FIRST.1) + 15];
        let gap = 124 - before.chars().count() - after.chars().count();
        let wanted = format!("  {before}{}{after}  ", " ".repeat(gap));
        assert_eq!(line, &wanted, "{selected}");
    }
    let all = text(&with_profiles(4, 0), WIDE);
    assert_eq!(all[usize::from(FIRST.1) + 15].trim(), "");
}

#[test]
fn the_counts_end_with_the_cards_and_say_how_many_are_full() {
    let mut board = with_profiles(5, 0);
    let limits = on("at-work");
    let full = &limits.seen.limits[&limits.rows.profiles[1].home];
    let home = board.rows.profiles[4].home.clone();
    board.seen.limits.insert(home, *full);
    let drawn = draw(&board, WIDE);
    let (x, _) = find(&drawn, "+1 other, 1 full →").unwrap();
    assert_eq!(x + 18, 126, "under the end of the last card");
    // Cards of one width leave two cells of the frame free.
    let drawn = draw(&with_profiles(9, 0), (138, 42));
    let end = find(&drawn, "others →").unwrap().0 + 8;
    let band = |x| drawn[(x, FIRST.1)].symbol() == "▀";
    assert!(band(end - 1) && !band(end), "{end}");
}
