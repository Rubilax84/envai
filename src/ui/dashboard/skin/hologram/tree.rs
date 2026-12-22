//! The network of the folder: a line from "this folder starts" to each
//! profile that does start here, and the node before every name.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Stylize;
use ratatui::text::Line;

use super::ornament::{OFF, ON};
use crate::ui::dashboard::header::starting;
use crate::ui::dashboard::screen::Screen;
use crate::ui::dashboard::skin::in_sight::InSight;
use crate::ui::dashboard::skin::shapes::spot;

const LINE_AT: u16 = 4;
/// Two cells before the names.
pub(super) const NODE_AT: u16 = 8;
const WORDS_AT: u16 = 6;
const STARTS: &str = "this folder starts";
/// It goes on to one that is out of sight.
const GOES_ON: &str = "┊";

/// `first` is the line of `area`, the whole panel, the entries begin on.
pub(super) fn draw(screen: &Screen, sight: &InSight, first: u16, frame: &mut Frame, area: Rect) {
    let paint = &screen.look.paint;
    let rows = screen.rows;
    let starts_here = |n: &usize| {
        let profile = rows.profiles.get(*n);
        profile.is_some_and(|profile| rows.here.starts(&profile.home))
    };
    let mut joined = Vec::new();
    for (n, y) in sight.rows() {
        let y = first + y;
        let node = match starts_here(&n) {
            true => {
                joined.push(y);
                ON.fg(paint.accent())
            }
            false => OFF.fg(paint.label()),
        };
        frame.render_widget(node, spot(area, NODE_AT, y));
    }
    if !(0..rows.profiles.len()).any(|n| starts_here(&n)) {
        return;
    }
    // In the middle of the lines over the first entry.
    let begins = first / 2;
    let mut said = Line::from(STARTS.fg(paint.label()));
    if joined.is_empty() {
        for name in starting(screen) {
            said.extend(["  ".into(), name]);
        }
    }
    frame.render_widget(ON.fg(paint.accent()), spot(area, LINE_AT, begins));
    frame.render_widget(said, spot(area, WORDS_AT, begins));
    let Some(last) = joined.last().copied() else {
        return;
    };
    let goes_on = (sight.shown().end..rows.profiles.len()).any(|n| starts_here(&n));
    let end = first + sight.height() - 1;
    for y in begins + 1..=if goes_on { end } else { last } {
        let shape = match joined.contains(&y) {
            true if y == last && !goes_on => "└───",
            true => "├───",
            false if y == end => GOES_ON,
            false => "│",
        };
        frame.render_widget(shape.fg(paint.accent()), spot(area, LINE_AT, y));
    }
}
