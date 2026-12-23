//! What every skin owes, whatever its shape. A new one is held to all of it
//! by its place in `SKINS`; `ribbon`, which is not offered, is held to it too,
//! so that no contract is only a description of `classic`.

use std::collections::BTreeSet;

use ratatui::buffer::Cell;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::{Position, Rect};
use ratatui::style::Color;
use ratatui::text::Span;

use super::digits::large;
use super::drawn::{board, boards, draw, every_skin, rows};
use super::{Heading, SKINS, Skin};
use crate::ui::dashboard::colours::{Depth, contrast, shown};
use crate::ui::dashboard::keys;
use crate::ui::dashboard::paint::Paint;
use crate::ui::dashboard::screen::Screen;
use crate::ui::dashboard::tones::{HUES, Role};

const PAINTED: [Depth; 2] = [Depth::True, Depth::Indexed];
const SIZES: [(u16, u16); 8] = [
    (1, 1),
    (20, 5),
    (40, 12),
    (80, 24),
    (99, 30),
    (100, 30),
    (128, 40),
    (200, 60),
];
/// WCAG 1.4.3 for text and 1.4.11 for what is no text.
const TEXT_READS: f64 = 4.5;
const SHAPE_READS: f64 = 3.0;

/// Lines, blocks and dots: what is seen, not read.
fn is_shape(symbol: &str) -> bool {
    symbol
        .chars()
        .all(|c| ('\u{2500}'..='\u{25ff}').contains(&c))
}

fn colours(paint: &Paint) -> Vec<Color> {
    let roles = Role::ALL.map(|role| paint.role(role));
    let hues = (0..HUES).map(|n| paint.hue(n));
    roles.into_iter().chain(hues).collect()
}

fn painted_skins() -> impl Iterator<Item = (&'static Skin, Depth)> {
    every_skin().flat_map(|skin| PAINTED.map(|depth| (skin, depth)))
}

#[test]
fn a_skin_is_known_by_one_word_no_other_has_and_told_of_in_one_line() {
    let names: BTreeSet<_> = every_skin().map(|skin| skin.name).collect();
    assert_eq!(names.len(), every_skin().count());
    for skin in every_skin() {
        let is_word = skin.name.chars().all(|c| c.is_ascii_lowercase());
        assert!(is_word && !skin.name.is_empty(), "{skin:?}");
        let about = skin.about;
        assert!(!about.is_empty() && about.len() <= 48, "{skin:?}");
        assert!(!about.contains(|c: char| c.is_control()), "{skin:?}");
    }
}

#[test]
fn classic_is_the_first_and_a_skin_is_found_by_its_very_name() {
    assert_eq!(SKINS[0].name, "classic");
    for skin in SKINS {
        assert_eq!(Skin::named(SKINS, skin.name), Some(*skin));
    }
    for name in ["", "Classic", " classic", "classic\n", "ribbon"] {
        assert_eq!(Skin::named(SKINS, name), None, "{name:?}");
    }
}

#[test]
fn every_screen_is_drawn_at_every_size() {
    for skin in every_skin() {
        for kept in boards::ALL {
            for size in SIZES {
                let buffer = draw(&board(kept.name, skin, Depth::True), size);
                assert_eq!((buffer.area.width, buffer.area.height), size);
            }
        }
    }
}

#[test]
fn the_zones_stand_in_the_frame_and_none_over_another() {
    for skin in every_skin() {
        for (width, height) in SIZES {
            for (message, keys) in [(1, 1), (1, 4), (4, 6), (4, 20)] {
                let area = Rect::new(0, 0, width, height);
                let zones = skin.arrangement.zones(area, message, keys);
                let all = [
                    zones.header,
                    zones.body,
                    zones.said,
                    zones.rule,
                    zones.footer,
                ];
                for (n, zone) in all.iter().enumerate() {
                    assert_eq!(area.intersection(*zone).area(), zone.area(), "{skin:?}");
                    let over = |other: &Rect| !zone.intersection(*other).is_empty();
                    assert!(!all[n + 1..].iter().any(over), "{skin:?} {zones:?}");
                }
                if height >= 24 && keys <= 6 {
                    assert_eq!((zones.said.height, zones.footer.height), (message, keys));
                }
            }
        }
    }
}

/// What a skin's tones promise before anything is drawn: any profile can be
/// the selected one, whatever its hue and whatever is said of it.
#[test]
fn every_text_reads_on_the_ground_and_what_a_list_says_on_the_selection() {
    let listed = [
        Role::Text,
        Role::Bright,
        Role::Label,
        Role::Accent,
        Role::Low,
        Role::Amber,
        Role::Red,
    ];
    for (skin, depth) in painted_skins() {
        let paint = Paint::new(&skin.tones, depth);
        let hues = (0..HUES).map(|n| paint.hue(n));
        let listed = listed.map(|role| paint.role(role)).into_iter();
        let listed: Vec<_> = listed.chain(hues).collect();
        let green = [paint.role(Role::Green)];
        let (ground, selected) = (paint.role(Role::Ground), paint.role(Role::Selected));
        let panel = paint.role(Role::Panel);
        assert!(![ground, panel].contains(&selected), "{skin:?} {depth:?}");
        let grounds = [
            (&listed[..], ground),
            (&listed, panel),
            (&listed, selected),
            (&green, ground),
        ];
        for (texts, ground) in grounds {
            for text in texts {
                let seen = contrast(shown(*text), shown(ground));
                assert!(seen >= TEXT_READS, "{skin:?} {text} on {ground}: {seen:.2}");
            }
        }
        let (cap, on_cap) = (paint.role(Role::Cap), paint.role(Role::OnCap));
        let seen = contrast(shown(on_cap), shown(cap));
        assert!(seen >= TEXT_READS, "{skin:?} on a cap: {seen:.2}");
        for ground in [ground, panel, selected] {
            let seen = contrast(shown(paint.role(Role::Track)), shown(ground));
            assert!(seen >= SHAPE_READS, "{skin:?} track on {ground}: {seen:.2}");
        }
    }
}

/// Every pair that is really drawn, but for what fades behind a dialog: its
/// ground is no tone of the skin.
#[test]
fn everything_drawn_reads_on_what_it_is_drawn_on() {
    for (skin, depth) in painted_skins() {
        let mut pairs = BTreeSet::new();
        for kept in boards::ALL {
            let board = board(kept.name, skin, depth);
            let own = colours(&board.look.paint);
            for size in [(80, 24), (100, 30), (200, 60)] {
                let buffer = draw(&board, size);
                let cells = buffer.content.iter();
                // A shape in the colour of the ground is a part cut out, not
                // drawn on.
                let ground = board.look.paint.role(Role::Ground);
                let is_drawn = |cell: &&Cell| match cell.symbol() {
                    " " | "\u{a0}" => false,
                    symbol => !(is_shape(symbol) && cell.fg == ground),
                };
                let seen = cells.filter(is_drawn).filter(|cell| own.contains(&cell.bg));
                pairs.extend(
                    seen.map(|cell| (shown(cell.fg), shown(cell.bg), is_shape(cell.symbol()))),
                );
            }
        }
        assert!(pairs.len() > 10, "{skin:?}: {} pairs", pairs.len());
        for (text, ground, is_shape) in pairs {
            let least = if is_shape { SHAPE_READS } else { TEXT_READS };
            let seen = contrast(text, ground);
            assert!(
                seen >= least,
                "{skin:?} {depth:?} {text:?} on {ground:?}: {seen:.2}"
            );
        }
    }
}

#[test]
fn a_shape_takes_one_cell_a_character_and_none_a_font_must_be_patched_for() {
    for skin in every_skin() {
        let ornament = skin.ornament;
        let mut drawn = format!("{}{}", ornament.bar(), ornament.pointer());
        drawn += &ornament.rule(20, &Paint::PLAIN).to_string();
        for line in ornament.heading(Heading::Title("limits"), 20, &Paint::PLAIN) {
            drawn += &line.to_string();
        }
        for share in [0, 50, 100] {
            let gauge = ornament.gauge(share, 20, Color::Reset, &Paint::PLAIN);
            drawn += &gauge.to_string();
        }
        for depth in [Depth::None, Depth::True] {
            let paint = Paint::new(&skin.tones, depth);
            let keys = [
                ornament.cap("esc", "close", &paint),
                ornament.hint("esc", "close", &paint),
            ];
            for span in keys.into_iter().flatten() {
                drawn += &span.content;
            }
        }
        for c in drawn.chars() {
            assert_eq!(Span::raw(c.to_string()).width(), 1, "{skin:?} {c:?}");
            let private = ['\u{e000}'..='\u{f8ff}', '\u{f0000}'..='\u{10ffff}'];
            let is_private = private.iter().any(|range| range.contains(&c));
            assert!(!is_private, "{skin:?} {c:?}");
        }
    }
}

#[test]
fn a_heading_names_its_part_in_as_many_lines_at_any_width() {
    for skin in every_skin() {
        let ornament = skin.ornament;
        for width in [0, 1, 6, 7, 20, 200] {
            let lines = ornament.heading(Heading::Title("limits"), width, &Paint::PLAIN);
            assert_eq!(lines.len(), usize::from(ornament.heading_height()));
            let said = lines[0].to_string().to_lowercase();
            assert!(said.contains("limits"), "{skin:?}: {said}");
            let fits = lines[0].width() <= width.into();
            assert!(width < 20 || fits, "{skin:?} at {width}");
        }
    }
}

/// `main` is not `Main`: a name is as it was given, or in capitals from its
/// first letter to its last where the skin sets its titles so too.
#[test]
fn a_name_over_a_part_keeps_its_letters() {
    for skin in every_skin() {
        let said = |of| skin.ornament.heading(of, 40, &Paint::PLAIN)[0].to_string();
        let in_capitals = said(Heading::Title("setup of it")).contains("SETUP OF IT");
        for name in ["main", "envai", "codeglance", "iPad", "Codex", "élan"] {
            let kept = match in_capitals {
                true => name.to_uppercase(),
                false => name.to_owned(),
            };
            let said = said(Heading::Name(name));
            assert!(said.contains(&kept), "{skin:?}: {said}");
        }
    }
}

/// What the pages themselves say is a name.
#[test]
fn the_pages_show_a_profile_envai_and_codeglance_by_their_names() {
    for skin in every_skin() {
        for (screen, keys) in [("browse", ","), ("browse", "?"), ("browse", "i")] {
            let mut board = board(screen, skin, Depth::None);
            board.rows.selected = 0;
            for key in keys.chars() {
                board.press(KeyCode::Char(key));
            }
            let page = rows(&draw(&board, (160, 60))).join("\n");
            for wrong in ["Main", "Envai", "Codeglance"] {
                assert!(!page.contains(wrong), "{skin:?} {keys}\n{page}");
            }
        }
    }
}

/// Also past the end and with no room at all; and what is used is seen
/// without colour.
#[test]
fn a_gauge_is_as_wide_as_its_place_and_fuller_with_its_share() {
    for skin in every_skin() {
        let gauge = |share, width| {
            let ornament = skin.ornament;
            ornament.gauge(share, width, Color::Reset, &Paint::PLAIN)
        };
        for width in 0..=40 {
            for share in [0, 1, 33, 99, 100, 101, 255] {
                let wide = gauge(share, width).width();
                assert_eq!(wide, width, "{skin:?} {share}%");
            }
        }
        let steps = [0, 25, 50, 75, 100].map(|share| gauge(share, 22).to_string());
        assert_eq!(BTreeSet::from(steps).len(), 5, "{skin:?}");
        assert_eq!(gauge(255, 22).to_string(), gauge(100, 22).to_string());
    }
}

/// In brackets, or, as `classic` has it, in another weight than the words
/// after it.
#[test]
fn a_key_is_told_from_its_words_without_colour() {
    for skin in every_skin() {
        let cap = skin.ornament.cap("esc", "close", &Paint::PLAIN);
        let said: String = cap.iter().map(|span| span.content.as_ref()).collect();
        let (key, what) = (said.find("esc").unwrap(), said.find("close").unwrap());
        assert!(key < what, "{skin:?}: {said}");
        let weight = |word: &str| {
            let span = cap.iter().find(|span| span.content.contains(word));
            span.unwrap().style.add_modifier
        };
        let is_bracketed = said[..key].contains('[') && said[key..what].contains(']');
        assert!(
            is_bracketed || weight("esc") != weight("close"),
            "{skin:?}: {said}"
        );
    }
}

#[test]
fn only_the_selected_profile_has_a_mark_before_it_without_colour() {
    const NAMES: [&str; 4] = ["main", "work", "codex", "antigravity"];
    for skin in every_skin() {
        for size in [(80, 24), (100, 30), (200, 60)] {
            for (n, name) in NAMES.into_iter().enumerate() {
                let mut board = board("browse", skin, Depth::None);
                board.rows.selected = n;
                let rows = rows(&draw(&board, size));
                let marked = rows
                    .iter()
                    .flat_map(|row| row.split(skin.ornament.bar()).skip(1))
                    .map(|after| after.trim_start_matches([' ', '○', '●']));
                let marked: Vec<_> = marked
                    .filter_map(|after| NAMES.into_iter().find(|name| after.starts_with(name)))
                    .collect();
                assert_eq!(marked, [name], "{skin:?} at {size:?}");
            }
        }
    }
}

/// Wherever `classic` says it, at the same size, in the skin's own red. A
/// share may be said in large digits too, the sign beside them.
#[test]
fn what_must_not_be_missed_is_seen_wherever_classic_shows_it() {
    let must = [
        ("browse", "work", None),
        ("long-list", "client-37", None),
        ("browse", "92%", Some(Role::Red)),
        ("running", "100%", Some(Role::Red)),
        ("login-ended", "login ended", Some(Role::Red)),
    ];
    let shows = |skin: &'static Skin, name, word: &str, role: Option<Role>, size| {
        let board = board(name, skin, Depth::True);
        let alarm = role.map(|role| board.look.paint.role(role));
        let buffer = draw(&board, size);
        let is_said = |at: Position| {
            word.chars().zip(at.x..).all(|(c, x)| {
                buffer.cell((x, at.y)).is_some_and(|cell| {
                    cell.symbol() == c.to_string() && alarm.is_none_or(|alarm| cell.fg == alarm)
                })
            })
        };
        let share = word.strip_suffix('%').and_then(|share| share.parse().ok());
        let digits = share.map(|share| large(Some(share)));
        let is_drawn = |at: Position| {
            let lines = digits.as_ref().into_iter().flatten().zip(at.y..);
            let mut cells =
                lines.flat_map(|(line, y)| line.chars().zip(at.x..).map(move |c| (c, y)));
            let is_there = cells.all(|((c, x), y)| {
                buffer.cell((x, y)).is_some_and(|cell| {
                    cell.symbol() == c.to_string() && (c == ' ' || alarm == Some(cell.fg))
                })
            });
            let end = at.x + digits.as_ref().map_or(0, |lines| lines[0].chars().count()) as u16;
            let sign = buffer.cell((end + 1, at.y));
            is_there && sign.is_some_and(|sign| sign.symbol() == "%" && alarm == Some(sign.fg))
        };
        let mut positions = buffer.area.positions();
        positions.any(|at| is_said(at) || (digits.is_some() && is_drawn(at)))
    };
    for (name, word, role) in must {
        let sizes = SIZES.map(|size| (size, shows(SKINS[0], name, word, role, size)));
        let shown = sizes.into_iter().filter(|(_, shown)| *shown);
        let shown: Vec<_> = shown.map(|(size, _)| size).collect();
        assert!(shown.len() >= 5, "{name} {word}: {shown:?}");
        for skin in every_skin() {
            for size in &shown {
                let shows = shows(skin, name, word, role, *size);
                assert!(shows, "{skin:?} {name}, {word} at {size:?}");
            }
        }
    }
}

#[test]
fn a_message_stays_bright_under_a_dialog() {
    for skin in every_skin() {
        let mut board = board("confirm-remove", skin, Depth::True);
        board.message = Some(Ok("Named afresh".into()));
        let buffer = draw(&board, (100, 30));
        let has = |row: &String| row.contains("Named afresh");
        let row = rows(&buffer).iter().position(has).expect("it is told");
        let ground = board.look.paint.role(Role::Ground);
        assert_eq!(buffer[(99, row as u16)].bg, ground, "{skin:?}");
    }
}

/// A page is a place of its own: a skin with its tabs in the header keeps
/// them bright, and then nothing fades round the page. What asks something
/// is over all of it.
#[test]
fn a_page_fades_the_header_where_the_skin_says_so_and_a_dialog_always() {
    let area = Rect::new(0, 0, 100, 30);
    let size = (area.width, area.height);
    for skin in every_skin() {
        let by_page = skin.arrangement.page_dims_header();
        let header = draw(&board("browse", skin, Depth::True), size)[(0, 0)].bg;
        for (name, fades) in [
            ("browse", false),
            ("skins", false),
            ("rooms", by_page),
            ("room-decision", by_page),
            ("room-reopen", true),
            ("usage", by_page),
            ("keys", by_page),
            ("details", by_page),
            ("quarantine", by_page),
            ("confirm-remove", true),
            ("type-name", true),
            ("pick", true),
            ("talks", true),
            ("groups", true),
            ("board", true),
            ("offer", true),
            ("settings", by_page),
            ("settings-loosens", true),
            ("watch-on", true),
        ] {
            let mut board = board(name, skin, Depth::True);
            board.message = None;
            let paint = board.look.paint;
            let buffer = draw(&board, size);
            let keys = keys::of(&Screen::of(&board), area.width).height() as u16;
            let said = skin.arrangement.zones(area, 1, keys).said.y;
            let ground = paint.role(Role::Ground);
            let of = |colour, fades| match fades {
                true => paint.shaded(colour).unwrap(),
                false => colour,
            };
            let (top, foot) = (buffer[(0, 0)].bg, buffer[(0, said)].bg);
            assert_eq!(top, of(header, fades), "{skin:?} {name}");
            assert_eq!(foot, of(ground, fades), "{skin:?} {name}");
            for y in said + 1..area.height {
                let foot = paint.role(skin.ornament.foot());
                assert_eq!(buffer[(0, y)].bg, foot, "{skin:?} {name}: the keys");
            }
        }
    }
}
