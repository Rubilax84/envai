use super::panel::centred;
use super::screen::Screen;
use super::view::clear;
use crate::core::text::printable;
use crate::ui::limits;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Style, Stylize};
use ratatui::text::Line;
use ratatui::widgets::{Block, BorderType, Padding, Paragraph, Wrap};

impl Screen<'_> {
    pub(super) fn draw_usage(&self, first: usize, frame: &mut Frame, body: Rect) {
        let profiles = &self.rows.profiles;
        let mut lines = Vec::new();
        for p in profiles
            .iter()
            .skip(first.min(profiles.len().saturating_sub(1)))
        {
            let title = format!("{}   {}", printable(&p.name), p.agent.agent().title());
            lines.push(Line::from(title).bold().fg(self.look.paint.accent()));
            let summary = self
                .seen
                .usage
                .get(&p.home)
                .map(|usage| limits::describe(usage, self.seen.now))
                .unwrap_or_else(|| "Reading usage…".to_owned());
            lines.push(Line::from(summary));
            lines.push(Line::raw(""));
        }
        if profiles.is_empty() {
            lines.push(Line::raw("No profiles yet."));
        }
        let block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(self.look.paint.accent()))
            .padding(Padding::horizontal(1))
            .title(" Usage and limits · UTC ");
        let text = Paragraph::new(lines).wrap(Wrap { trim: true });
        let width = body.width.min(106);
        let height = (text.line_count(width.saturating_sub(4)) as u16).saturating_add(2);
        let area = centred(body, width, height.min(body.height));
        clear(frame, area, &self.look.paint);
        frame.render_widget(text.block(block), area);
    }
}
