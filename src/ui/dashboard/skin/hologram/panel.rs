//! A frame of thin lines, bright at its corners, with a title set into the
//! upper one.

use ratatui::Frame;
use ratatui::layout::{Margin, Rect};
use ratatui::style::Stylize;
use ratatui::text::{Line, Span};

use crate::ui::dashboard::paint::Paint;
use crate::ui::dashboard::skin::shapes::{capitalised, spot};
use crate::ui::dashboard::tones::Role;

/// The two lines of a frame.
pub(super) const BORDERS: u16 = 2;
/// The bright part of a line beside its corner.
const ARM: &str = "━━━";
const TITLE_AT: u16 = 6;

pub(super) fn draw(paint: &Paint, frame: &mut Frame, area: Rect) {
    let line = |first: &'static str, last: &'static str| {
        let ends = 2 * (ARM.chars().count() as u16 + 1);
        let between = "─".repeat(area.width.saturating_sub(ends).into());
        Line::from(vec![
            first.fg(paint.accent()),
            ARM.fg(paint.accent()),
            between.fg(paint.role(Role::Track)),
            ARM.fg(paint.accent()),
            last.fg(paint.accent()),
        ])
    };
    let last = area.height.saturating_sub(1);
    let side = "│".fg(paint.role(Role::Track));
    for y in 1..last {
        frame.render_widget(side.clone(), spot(area, 0, y));
        frame.render_widget(side.clone(), spot(area, area.width - 1, y));
    }
    frame.render_widget(line("┏", "┓"), spot(area, 0, 0));
    frame.render_widget(line("┗", "┛"), spot(area, 0, last));
}

pub(super) fn inside(area: Rect) -> Rect {
    area.inner(Margin::new(1, 1))
}

/// How many cells the words of a title have beside a note at the right.
pub(super) fn title_room(width: u16, note: Option<&str>) -> usize {
    let note = note.map_or(0, |note| Span::raw(note).width() + 3);
    usize::from(width.saturating_sub(2 * TITLE_AT + 2)).saturating_sub(note)
}

/// In envai's own words, so with a capital.
pub(super) fn draw_title(
    words: &str,
    note: Option<&str>,
    paint: &Paint,
    frame: &mut Frame,
    area: Rect,
) {
    let title = format!(" {} ", capitalised(words));
    let title = title.fg(paint.role(Role::Bright)).bold();
    let place = Rect {
        width: area.width.saturating_sub(TITLE_AT),
        ..area
    };
    frame.render_widget(title, spot(place, TITLE_AT, 0));
    if let Some(note) = note {
        let note = Line::from(format!(" {note} ").fg(paint.accent()));
        frame.render_widget(note.right_aligned(), spot(place, 0, 0));
    }
}
