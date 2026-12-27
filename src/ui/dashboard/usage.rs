//! The page of every profile's limits, drawn with the gauges the details of
//! one profile have.

use super::limits_display::display;
use super::limits_view::{LimitsView, Much};
use super::paint::Paint;
use super::panel::centred;
use super::screen::Screen;
use super::view::clear;
use crate::core::profile::Profile;
use crate::core::text::printable;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Style, Stylize};
use ratatui::text::Line;
use ratatui::widgets::{Block, BorderType, Padding, Paragraph};

const WIDTH: u16 = 106;
/// The borders and the padding inside them.
const AROUND: u16 = 4;
const BORDERS: u16 = 2;
/// The free columns `centred` leaves.
const FREE: u16 = 2;
const TITLE: u16 = 1;
/// Between two profiles.
const GAP: u16 = 1;
const PAGE: &str = " Usage and limits ";
const NO_PROFILES: &str = "No profiles yet.";

/// One profile of the page with its limits.
type Entry<'a> = (&'a Profile, LimitsView<'a>);

pub(super) fn draw(first: usize, screen: &Screen, frame: &mut Frame, body: Rect) {
    let profiles = &screen.rows.profiles;
    let limits: Vec<_> = profiles
        .iter()
        .map(|profile| display(screen.seen, profile))
        .collect();
    let views = limits.iter().enumerate().map(|(n, limits)| {
        let hue = screen.look.paint.hue(n);
        LimitsView::of(limits, screen.seen.now, hue, screen.look).warning()
    });
    let all: Vec<Entry> = profiles.iter().zip(views).collect();
    let room = WIDTH
        .min(body.width.saturating_sub(FREE))
        .saturating_sub(AROUND);
    // The same for the whole way down a page that is higher than the screen.
    let much = Much {
        in_rows: height(&all, room, Much::ALL) <= body.height,
        note: true,
    };
    let shown = &all[first.min(all.len().saturating_sub(1))..];
    let area = centred(body, WIDTH, height(shown, room, much).min(body.height));
    let block = framed(shown, area.width, &screen.look.paint);
    let inner = block.inner(area);
    clear(frame, area, &screen.look.paint);
    frame.render_widget(block, area);
    if shown.is_empty() {
        frame.render_widget(Paragraph::new(NO_PROFILES), inner);
    }
    draw_entries(shown, much, frame, inner);
}

/// With what a sign in the gauges means at the right of the title, where both
/// have room.
fn framed(shown: &[Entry], width: u16, paint: &Paint) -> Block<'static> {
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(paint.accent()))
        .padding(Padding::horizontal(1))
        .title(PAGE);
    let Some(mut legend) = shown.iter().find_map(|(_, limits)| limits.legend()) else {
        return block;
    };
    legend.spans.insert(0, " ".into());
    legend.push_span(" ");
    match PAGE.len() + legend.width() + usize::from(BORDERS) < usize::from(width) {
        true => block.title(legend.right_aligned()),
        false => block,
    }
}

/// Of the whole page, in lines `width` wide.
fn height(shown: &[Entry], width: u16, much: Much) -> u16 {
    let entries = shown.iter().fold(0u16, |sum, (_, limits)| {
        sum.saturating_add(TITLE + limits.body_height(width, much) + GAP)
    });
    let lines = entries.saturating_sub(GAP).max(TITLE);
    lines.saturating_add(BORDERS)
}

/// From the first on, as many as `area` has lines for.
fn draw_entries(shown: &[Entry], much: Much, frame: &mut Frame, area: Rect) {
    let mut y = area.y;
    for (profile, limits) in shown {
        let title = Rect {
            y,
            height: TITLE,
            ..area
        };
        let under = Rect {
            y: y.saturating_add(TITLE),
            height: limits.body_height(area.width, much),
            ..area
        };
        let name = printable(&profile.name);
        let name = format!("{name}   {}", profile.agent.agent().title());
        let name = Line::from(name).bold().fg(limits.name_colour());
        frame.render_widget(name, title.intersection(area));
        limits.draw_body(much, frame, under.intersection(area));
        y = under.bottom().saturating_add(GAP);
        if y >= area.bottom() {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::dashboard::skin::Skin;
    use crate::ui::dashboard::skin::drawn::{
        board, colour_of, draw, every_skin, rows, with_profiles,
    };
    use crate::ui::dashboard::{Dashboard, Depth, Mode, SKINS};

    const LEGEND: &str = "how much of the time has passed";

    fn opened(skin: &'static Skin) -> Dashboard {
        let mut board = board("browse", skin, Depth::None);
        board.mode = Mode::Usage(0);
        board
    }

    fn panel() -> &'static Skin {
        SKINS.iter().find(|skin| skin.name == "panel").unwrap()
    }

    /// Of the page alone: what is behind it may say the same.
    fn page(board: &Dashboard, size: (u16, u16)) -> String {
        let shown = rows(&draw(board, size));
        let top = shown.iter().position(|row| row.contains(PAGE)).unwrap();
        shown[top..].join("\n")
    }

    #[test]
    fn a_sign_of_the_skin_is_explained_in_the_frame_where_it_has_room() {
        let title = |skin, width| {
            let page = page(&opened(skin), (width, 60));
            page.lines().next().unwrap().to_owned()
        };
        for skin in every_skin() {
            let says = title(skin, 100).contains(LEGEND);
            assert_eq!(says, skin.name == "panel", "{}", skin.name);
        }
        // The frame is two narrower than the screen.
        let legend = PAGE.len() + LEGEND.len() + 4 + usize::from(BORDERS);
        let least = legend as u16 + 1 + FREE;
        assert!(title(panel(), least).contains(LEGEND));
        let shorter = title(panel(), least - 1);
        assert!(!shorter.contains("time") && shorter.contains(PAGE));

        let mut unknown = opened(panel());
        unknown.seen.limits.clear();
        unknown.seen.usage.clear();
        assert!(!page(&unknown, (100, 60)).contains(LEGEND), "no mark");
    }

    #[test]
    fn a_name_has_the_hue_of_its_gauges_only_where_the_skin_gives_them_one() {
        for skin in every_skin() {
            let mut board = board("browse", skin, Depth::True);
            board.mode = Mode::Usage(0);
            let drawn = draw(&board, (110, 60));
            let paint = Paint::new(&skin.tones, Depth::True);
            let expected = |n| match skin.name {
                "panel" | "scoreboard" => paint.hue(n),
                _ => paint.accent(),
            };
            assert_eq!(
                colour_of(&drawn, "main   Claude"),
                expected(0),
                "{}",
                skin.name
            );
            assert_eq!(
                colour_of(&drawn, "work   Claude"),
                expected(1),
                "{}",
                skin.name
            );
        }
    }

    #[test]
    fn all_of_a_skin_s_words_are_there_only_where_the_whole_page_fits() {
        let says = |board: &Dashboard, height| {
            page(board, (100, height)).contains("slower than the clock")
        };
        let mut board = opened(panel());
        let lowest = (20..60).find(|height| says(&board, *height)).unwrap();
        assert!((lowest..60).all(|height| says(&board, height)));
        let whole = page(&board, (100, lowest));
        assert!(whole.contains("antigravity") && whole.contains('╰'));
        // Three lines of the header and two of the keys are not the page's.
        let framed = whole.lines().position(|line| line.contains('╰')).unwrap();
        assert_eq!(framed + 1 + 3 + 2, usize::from(lowest), "it fits to a line");

        board.mode = Mode::Usage(3);
        assert!(!says(&board, lowest - 1), "the same all the way down");
    }

    #[test]
    fn it_begins_at_the_profile_it_was_scrolled_to_and_has_the_last_at_the_least() {
        let mut board = with_profiles(opened(SKINS[0]), 30, 0);
        for (first, name) in [(0, "client-00"), (7, "client-07"), (99, "client-29")] {
            board.mode = Mode::Usage(first);
            let page = page(&board, (100, 24));
            let line = page.lines().nth(1).unwrap();
            assert!(line.contains(name), "{first}: {line}");
        }
        board.rows.profiles.clear();
        assert!(page(&board, (100, 24)).contains(NO_PROFILES));
    }

    #[test]
    fn a_limit_used_faster_than_the_clock_is_marked_in_each_skin_with_no_words_under_its_gauges() {
        for skin in every_skin().filter(|skin| skin.name != "panel") {
            let of = |percent: u8, width| {
                let mut board = opened(skin);
                board.rows.profiles.truncate(1);
                let home = board.rows.profiles[0].home.clone();
                let limits = board.seen.limits.get_mut(&home).unwrap();
                let now = crate::core::utc::unix_seconds(board.seen.now);
                for window in [&mut limits.five_hours, &mut limits.week] {
                    window.reported = Some(percent);
                    window.resets = Some(now + 150 * 60);
                }
                page(&board, (width, 40))
            };
            let hurried = of(90, 110);
            let whole = "resets in 2\u{a0}h 30\u{a0}min · faster than the clock";
            assert!(hurried.contains(whole), "{}\n{hurried}", skin.name);
            let narrow = of(90, 80);
            assert!(narrow.contains("min · faster "), "{}\n{narrow}", skin.name);
            assert!(!of(90, 60).contains("min ·"), "the reset goes before it");
            assert!(!of(20, 110).contains("clock"), "{}", skin.name);

            let mut board = board("details", skin, Depth::None);
            let selected = board.rows.current().unwrap().home.clone();
            let limits = board.seen.limits.get_mut(&selected).unwrap();
            limits.five_hours.reported = Some(90);
            limits.five_hours.resets =
                Some(crate::core::utc::unix_seconds(board.seen.now) + 150 * 60);
            let details = rows(&draw(&board, (110, 40))).join("\n");
            assert!(details.contains("90%"), "{}\n{details}", skin.name);
            assert!(!details.contains("faster"), "only on the page of limits");
        }
    }
}
