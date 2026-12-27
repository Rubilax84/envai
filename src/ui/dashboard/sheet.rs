//! A framed text over the screen, as tall as it needs to be. Where the screen
//! is lower it is scrolled, and its frame says how much is still to come: no
//! part of it is cut without a word.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, BorderType, Padding, Paragraph, Wrap};

use super::details::more_lines;
use super::paint::Paint;
use super::panel::centred;
use super::scroll::Scroll;
use super::view::clear;

const BORDERS: u16 = 2;
/// The columns of the screen `centred` leaves free.
const FREE: u16 = 2;

pub(super) struct Sheet<'a> {
    pub title: Line<'static>,
    pub colour: Color,
    pub paint: &'a Paint,
    /// The most it takes of the screen's width.
    pub width: u16,
}

impl Sheet<'_> {
    /// Its place is what comes back.
    pub(super) fn draw(
        self,
        lines: Vec<Line<'static>>,
        scroll: &Scroll,
        frame: &mut Frame,
        body: Rect,
    ) -> Rect {
        let block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(self.colour))
            .padding(Padding::horizontal(1))
            .title(self.title);
        let width = self.width.min(body.width.saturating_sub(FREE));
        let inside = block.inner(Rect::new(0, 0, width, body.height)).width;
        let text = Paragraph::new(lines).wrap(Wrap { trim: false });
        // A place in a text is told to the screen in 16 bits.
        let count = text.line_count(inside).min(u16::MAX.into());
        let wanted = (count as u16).saturating_add(BORDERS);
        let area = centred(body, width, wanted.min(body.height));
        let shown = usize::from(block.inner(area).height);
        let top = scroll.held_to(count, shown);
        let block = match count > shown {
            true => {
                let below = (count - shown - top) as u16;
                block.title_bottom(more_lines(below, self.paint))
            }
            false => block,
        };
        clear(frame, area, self.paint);
        frame.render_widget(text.block(block).scroll((top as u16, 0)), area);
        area
    }
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::crossterm::event::KeyCode;

    use super::*;
    use crate::ui::dashboard::skin::drawn::rows;
    use crate::ui::dashboard::{BOTH, Depth};

    fn drawn(count: usize, scroll: &Scroll, size: (u16, u16)) -> String {
        let paint = Paint::new(&BOTH[0].tones, Depth::None);
        let mut terminal = Terminal::new(TestBackend::new(size.0, size.1)).unwrap();
        let lines = (0..count)
            .map(|n| Line::raw(format!("line {n}.")))
            .collect();
        let sheet = Sheet {
            title: " Said ".into(),
            colour: Color::Reset,
            paint: &paint,
            width: 40,
        };
        let done = terminal.draw(|frame| {
            sheet.draw(lines, scroll, frame, frame.area());
        });
        rows(done.unwrap().buffer).join("\n")
    }

    #[test]
    fn what_fits_says_nothing_of_more() {
        let shown = drawn(6, &Scroll::default(), (50, 8));
        assert!(
            shown.contains("line 0.") && shown.contains("line 5."),
            "{shown}"
        );
        assert!(
            !shown.contains("more line") && !shown.contains("pgup"),
            "{shown}"
        );
    }

    #[test]
    fn what_does_not_fit_is_counted_and_reached() {
        let scroll = Scroll::default();
        let shown = drawn(9, &scroll, (50, 8));
        assert!(shown.contains("pgdn 3 more lines") && !shown.contains("line 6."));
        scroll.press(KeyCode::End);
        let shown = drawn(9, &scroll, (50, 8));
        assert!(
            shown.contains("line 8.") && shown.contains("pgup back"),
            "{shown}"
        );
        assert!(!shown.contains("line 2."), "{shown}");
    }

    #[test]
    fn no_size_is_too_small_and_no_text_too_long() {
        for size in [(1, 1), (3, 2), (5, 3), (50, 8)] {
            drawn(9, &Scroll::default(), size);
        }
        let scroll = Scroll::default();
        scroll.press(KeyCode::End);
        drawn(70_000, &scroll, (50, 8));
    }
}
