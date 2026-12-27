//! The selected profile's windows under their heading, and the note that says
//! where the shares come from.

use std::time::SystemTime;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Wrap};

use super::limit_rows::{self, LimitRow, LimitRows};
use super::limits_display::Display;
use super::skin::{Heading, Look, noted_at_right};
use super::tones::Role;

const LIMITS: &str = "limits";

/// How much is said beyond a line for each window. What can be left out goes
/// where the screen is low.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Much {
    /// All that the skin says in a row.
    pub in_rows: bool,
    /// The note under them.
    pub note: bool,
}

impl Much {
    pub(super) const ALL: Self = Self {
        in_rows: true,
        note: true,
    };
}

pub(super) struct LimitsView<'a> {
    limits: &'a Display<'a>,
    rows: Vec<LimitRow<'a>>,
    now: SystemTime,
    hue: Color,
    look: &'a Look,
}

impl<'a> LimitsView<'a> {
    /// `hue` is the profile's own colour.
    pub(super) fn of(limits: &'a Display, now: SystemTime, hue: Color, look: &'a Look) -> Self {
        Self {
            limits,
            rows: limit_rows::of(limits, now, hue),
            now,
            hue,
            look,
        }
    }

    /// With a word on each limit that is used faster than the clock, for a
    /// page that is opened to see how they stand.
    pub(super) fn warning(mut self) -> Self {
        self.rows.iter_mut().for_each(|row| row.warns = true);
        self
    }

    fn drawn_by(&self) -> &'static dyn LimitRows {
        self.look.skin.ornament.limits()
    }

    /// With the heading over them.
    pub(super) fn height(&self, width: u16, much: Much) -> u16 {
        self.look.skin.ornament.heading_height() + self.body_height(width, much)
    }

    /// The windows and the note under them.
    pub(super) fn body_height(&self, width: u16, much: Much) -> u16 {
        let note = self.limits.note(much.note, self.now).map_or(0, |note| {
            Paragraph::new(note)
                .wrap(Wrap { trim: true })
                .line_count(width) as u16
        });
        self.rows_height(much) + note
    }

    fn rows_height(&self, much: Much) -> u16 {
        match self.limits {
            Display::Empty(_) => 1,
            _ => self.drawn_by().height(&self.rows, much.in_rows),
        }
    }

    pub(super) fn name_colour(&self) -> Color {
        self.drawn_by().name_colour(self.hue, &self.look.paint)
    }

    /// What a sign of the skin's own in the rows means, where one is drawn.
    pub(super) fn legend(&self) -> Option<Line<'static>> {
        self.drawn_by().legend(&self.rows, &self.look.paint)
    }

    pub(super) fn draw(&self, much: Much, frame: &mut Frame, area: Rect) {
        let (ornament, paint) = (self.look.skin.ornament, &self.look.paint);
        let parts = [
            Constraint::Length(ornament.heading_height()),
            Constraint::Fill(1),
        ];
        let [head, body] = Layout::vertical(parts).areas(area);
        let mut heading = ornament.heading(Heading::Title(LIMITS), head.width, paint);
        if let Some(legend) = self.legend() {
            heading = noted_at_right(heading, legend, head.width);
        }
        frame.render_widget(Paragraph::new(heading), head);
        self.draw_body(much, frame, body);
    }

    /// The same under a heading of the caller's own.
    pub(super) fn draw_body(&self, much: Much, frame: &mut Frame, area: Rect) {
        let label = Style::new().fg(self.look.paint.role(Role::Label));
        let parts = [
            Constraint::Length(self.rows_height(much)),
            Constraint::Fill(1),
        ];
        let [body, foot] = Layout::vertical(parts).areas(area);
        match self.limits {
            Display::Empty(text) => {
                frame.render_widget(Paragraph::new(text.as_str()).style(label), body);
            }
            _ => {
                let drawn_by = self.drawn_by();
                drawn_by.draw(&self.rows, much.in_rows, self.look, frame, body);
            }
        }
        if let Some(note) = self.limits.note(much.note, self.now) {
            let note = Paragraph::new(note).style(label).wrap(Wrap { trim: true });
            frame.render_widget(note, foot);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;
    use crate::core::limits::Limits;
    use crate::core::usage::Reported;
    use crate::ui::dashboard::{Depth, SKINS};

    const NO_NOTE: Much = Much {
        in_rows: true,
        note: false,
    };

    fn now() -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_796_000_000)
    }

    fn look() -> Look {
        Look::new(SKINS, SKINS[0], Depth::None)
    }

    #[test]
    fn a_window_told_past_full_is_drawn_full() {
        let window = Reported {
            name: "window".into(),
            group: None,
            percent: 150.0,
            minutes: Some(300),
            resets: None,
        };
        let limits = Display::Reported(vec![&window], String::new());
        let look = look();
        let mut terminal = Terminal::new(TestBackend::new(60, 4)).unwrap();
        let drawn = terminal.draw(|frame| {
            let view = LimitsView::of(&limits, now(), Color::Reset, &look);
            view.draw(NO_NOTE, frame, frame.area());
        });
        let buffer = drawn.unwrap().buffer;
        let row: String = (0..60).map(|x| buffer[(x, 2)].symbol()).collect();
        assert!(row.contains("━ "), "{row}");
        assert!(row.contains("100%") && !row.contains('─'), "{row}");
    }

    #[test]
    fn the_section_is_its_heading_and_one_line_where_there_is_no_data_and_grows_with_its_note() {
        let of = |limits: Display, width, much| {
            LimitsView::of(&limits, now(), Color::Reset, &look()).height(width, much)
        };
        let none = Limits::default();
        let claude = || Display::Claude(&none);
        assert_eq!(of(Display::Empty("none".into()), 60, Much::ALL), 3);
        assert_eq!(of(claude(), 80, Much::ALL), 5);
        assert_eq!(of(claude(), 20, Much::ALL), 7, "the note wraps");
        assert_eq!(of(claude(), 20, NO_NOTE), 4, "or is left out");
    }
}
