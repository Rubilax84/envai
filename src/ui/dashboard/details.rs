//! The selected profile: its facts and where it is used.

use console::measure_text_width;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Paragraph, Wrap};

use super::Dashboard;
use super::view::{badge, clay, moss, straw};
use crate::core::fsutil::tilde;
use crate::core::identity::Login;
use crate::core::profile::{Kind, Profile};
use crate::ui::ending::{Ending, RENEW};
use crate::ui::listing::{self, Row, running};
use crate::ui::report;

const LABEL: usize = 10;

impl Dashboard {
    pub(super) fn draw_details(&self, frame: &mut Frame, area: Rect) {
        let Some(profile) = self.rows.current() else {
            if let Some(kind) = self.rows.absent_selected() {
                self.draw_absent(kind, frame, area);
            }
            return;
        };
        let colour = self.colour();
        let mut title = vec![
            Span::raw(" "),
            profile.name.clone().fg(colour).bold(),
            Span::raw(" "),
        ];
        if let Some(plan) = listing::tag(profile) {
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
            lines.extend(self.facts(profile, explained, inner.width.into()));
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
        let scroll = self.rows.scroll.get().min(hidden);
        self.rows.scroll.set(scroll);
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
    fn facts(&self, profile: &Profile, explained: bool, width: usize) -> Vec<Line<'static>> {
        let fact = |label, value| fact(label, value, width.saturating_sub(LABEL + 1));
        let signed_in = profile.identity.signed_in();
        let account = listing::account(profile);
        let account = match profile.identity.login {
            Login::Held => account.fg(moss()),
            Login::Absent => account.fg(clay()),
            Login::Unseen => account.dim(),
        };
        let mut lines = Vec::new();
        for (n, session) in self.seen.running(&profile.home).iter().enumerate() {
            let label = if n == 0 { "Running" } else { "" };
            let value = running(session, self.seen.now, &self.home);
            lines.extend(fact(label, value.fg(moss())));
            if let Some(restart) = listing::restart(session) {
                lines.extend(fact("", restart.fg(straw())));
            }
        }
        lines.extend(fact("Account", account));
        if let Some(ending) = self.seen.ending(profile) {
            let text = match ending {
                Ending::Later(_) => Span::raw(ending.text()),
                Ending::Soon(_) => ending.text().fg(straw()),
                Ending::Over => ending.text().fg(clay()),
            };
            lines.extend(fact("Login", text));
            if ending.is_pressing() {
                lines.extend(fact("", RENEW.dim()));
            }
        }
        if let Some(company) = profile.identity.company.clone().filter(|_| signed_in) {
            lines.extend(fact("Company", Span::raw(company)));
        }
        lines.extend(fact("Home", Span::raw(tilde(&profile.home, &self.home))));
        lines.extend(fact("Code map", self.codeglance_state(profile)));
        let agent = profile.agent.agent();
        if profile.kind == Kind::Usual {
            lines.extend(fact("", report::usual(agent.title()).dim()));
            return lines;
        }
        if !agent.is_managed() {
            lines.extend(fact("", report::plain(agent.title()).dim()));
            return lines;
        }
        let record = profile.record.clone().unwrap_or_default();
        let mut means = None;
        for (label, value) in report::settings_facts(&record, &self.home) {
            if !label.is_empty() {
                lines.extend(means.take().into_iter().flatten());
            }
            lines.extend(fact(label, Span::raw(value)));
            let found = report::meaning(label).filter(|_| explained);
            means = means.or(found.map(|means| fact("", means.dim())));
        }
        lines.extend(means.into_iter().flatten());
        lines
    }

    fn codeglance_state(&self, profile: &Profile) -> Span<'static> {
        match (
            self.seen.codeglance.installed,
            self.seen.codeglance.on.contains(&profile.home),
        ) {
            (false, _) => "codeglance is not installed".dim(),
            (true, true) => "codeglance, on".fg(moss()),
            (true, false) => Span::raw("codeglance, off"),
        }
    }

    fn places(&self, profile: &Profile, colour: Color) -> Vec<Line<'static>> {
        let rows = listing::rows(profile, &self.rows.here.starts, &self.home);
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

/// What does not fit goes on under the value, not under the label.
fn fact(label: &'static str, value: Span<'static>, room: usize) -> Vec<Line<'static>> {
    let line = |(n, text): (usize, String)| {
        let label = if n == 0 { label } else { "" };
        let label = format!(" {label:<LABEL$}").dim();
        Line::from(vec![label, Span::styled(text, value.style)])
    };
    let rows = in_rows(&value.content, room).into_iter().enumerate();
    rows.map(line).collect()
}

/// A word wider than the room is a row of its own.
fn in_rows(text: &str, room: usize) -> Vec<String> {
    let mut rows = vec![String::new()];
    for word in text.split(' ') {
        let row = rows.last_mut().expect("there is always one");
        if row.is_empty() {
            row.push_str(word);
        } else if measure_text_width(row) + 1 + measure_text_width(word) > room {
            rows.push(word.into());
        } else {
            row.push(' ');
            row.push_str(word);
        }
    }
    rows
}
