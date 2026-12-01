//! The selected profile: its facts and where it is used.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Paragraph, Wrap};

use super::Dashboard;
use super::view::{badge, clay, moss, straw};
use crate::core::claude::Login;
use crate::core::fsutil::tilde;
use crate::core::profile::{Kind, Profile};
use crate::ui::listing::{self, Row};
use crate::ui::report;

const LABEL: usize = 10;

impl Dashboard {
    pub(super) fn draw_details(&self, frame: &mut Frame, area: Rect) {
        let Some(profile) = self.current() else {
            return;
        };
        let colour = self.colour();
        let mut title = vec![
            Span::raw(" "),
            profile.name.clone().fg(colour).bold(),
            Span::raw(" "),
        ];
        if let Some(plan) = listing::plan(profile) {
            title.extend([badge(plan, colour), Span::raw(" ")]);
        }
        let inner = Block::bordered().inner(area);
        let height = |lines: &[Line]| {
            let text = Paragraph::new(lines.to_vec()).wrap(Wrap { trim: false });
            text.line_count(inner.width)
        };
        let page = |explained: bool| {
            let mut lines = self.places(profile, colour);
            lines.push(Line::raw(""));
            lines.extend(self.facts(profile, explained));
            lines
        };
        let mut lines = page(true);
        if height(&lines) > inner.height.into() {
            lines = page(false);
        }
        if height(&lines) < inner.height.into() {
            lines.insert(0, Line::raw(""));
        }
        let hidden = height(&lines).saturating_sub(inner.height.into()) as u16;
        let text = Paragraph::new(lines).wrap(Wrap { trim: false });
        let scroll = self.scroll.get().min(hidden);
        self.scroll.set(scroll);
        let mut block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(colour))
            .title(Line::from(title));
        if hidden > 0 {
            let more = match hidden - scroll {
                0 => " pgup back ".to_owned(),
                1 => " pgdn 1 more line ".to_owned(),
                more => format!(" pgdn {more} more lines "),
            };
            block = block.title_bottom(Line::from(more).fg(Color::Reset).right_aligned());
        }
        frame.render_widget(text.block(block).scroll((scroll, 0)), area);
    }

    /// Each setting explains itself where there is room for it.
    fn facts(&self, profile: &Profile, explained: bool) -> Vec<Line<'static>> {
        let signed_in = profile.identity.signed_in();
        let account = listing::account(profile);
        let account = match profile.identity.login {
            Login::Held => account.fg(moss()),
            Login::Absent => account.fg(clay()),
            Login::Unseen => account.dim(),
        };
        let mut lines = vec![fact("Account", account)];
        if let Some(company) = profile.identity.company.clone().filter(|_| signed_in) {
            lines.push(fact("Company", Span::raw(company)));
        }
        lines.push(fact("Home", Span::raw(tilde(&profile.home, &self.home))));
        if profile.kind == Kind::Usual {
            lines.push(fact("", report::USUAL.dim()));
            return lines;
        }
        let record = profile.record.clone().unwrap_or_default();
        let mut means = None;
        for (label, value) in report::settings_facts(&record, &self.home) {
            if !label.is_empty() {
                lines.extend(means.take());
            }
            lines.push(fact(label, Span::raw(value)));
            let found = report::meaning(label).filter(|_| explained);
            means = means.or(found.map(|means| fact("", means.dim())));
        }
        lines.extend(means);
        lines
    }

    fn places(&self, profile: &Profile, colour: Color) -> Vec<Line<'static>> {
        let rows = listing::rows(profile, &self.here.starts, &self.home);
        if rows.is_empty() {
            let hint = "Not used in any folder. Press u to use it in this one.";
            return vec![Line::from(format!(" {hint}").dim())];
        }
        let last = rows.len() - 1;
        let line = |(n, row): (usize, &Row)| {
            let branch = if n == last { " ╰ " } else { " ├ " };
            let mut spans = vec![branch.fg(colour), Span::raw(row.place.clone())];
            if !row.note.is_empty() {
                spans.push(format!("  {}", row.note).dim());
            }
            if row.here {
                spans.push("  ◀ you are here".fg(straw()));
            }
            Line::from(spans)
        };
        rows.iter().enumerate().map(line).collect()
    }
}

fn fact(label: &'static str, value: Span<'static>) -> Line<'static> {
    Line::from(vec![format!(" {label:<LABEL$}").dim(), value])
}
