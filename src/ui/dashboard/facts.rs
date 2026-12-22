//! The lines under the sessions: where the profile applies, what codeglance
//! did for it, and how it is set up. Each part opens with the skin's heading.

use console::measure_text_width;
use ratatui::style::{Color, Stylize};
use ratatui::text::{Line, Span};

use super::glance;
use super::paint::Paint;
use super::screen::Screen;
use super::tones::Role;
use crate::core::fsutil::tilde;
use crate::core::profile::{Kind, Profile};
use crate::ui::listing::{self, Row};
use crate::ui::report;

const LABEL: usize = 9;
pub(super) const WHERE: &str = "where it applies";
pub(super) const CODEGLANCE: &str = "codeglance";
pub(super) const SETUP: &str = "setup";
/// After the folder the person is in.
const THIS_FOLDER: &str = "(this folder)";

impl Screen<'_> {
    pub(super) fn places(&self, profile: &Profile, colour: Color) -> Vec<Line<'static>> {
        let rows = listing::rows(profile, &self.rows.here.starts, self.home);
        if rows.is_empty() {
            let hint = "Not used in any folder. Press u to use it in this one.";
            return vec![Line::from(Span::raw(hint).fg(self.look.paint.label()))];
        }
        let last = rows.len() - 1;
        let line = |(n, row): (usize, &Row)| {
            let branch = if n == last { "╰ " } else { "├ " };
            let mut spans = vec![branch.fg(colour), Span::raw(row.place.clone())];
            if !row.note.is_empty() {
                spans.push(format!("  {}", row.note).fg(self.look.paint.label()));
            }
            if row.here {
                spans.push(format!("  {THIS_FOLDER}").fg(self.look.paint.role(Role::Bright)));
            }
            Line::from(spans)
        };
        rows.iter().enumerate().map(line).collect()
    }

    pub(super) fn codeglance(&self, profile: &Profile) -> Vec<Line<'static>> {
        let said = glance::code_map(self.seen, profile, &self.look.paint);
        said.into_iter().map(Line::from).collect()
    }

    /// Each setting explains itself where there is room for it.
    pub(super) fn facts(
        &self,
        profile: &Profile,
        explained: bool,
        width: usize,
    ) -> Vec<Line<'static>> {
        let room = width.saturating_sub(LABEL + 1);
        let fact = |label, value| fact(label, value, room, &self.look.paint);
        let mut lines = Vec::new();
        if let Some(company) = profile
            .identity
            .company
            .clone()
            .filter(|_| profile.identity.signed_in())
        {
            lines.extend(fact("Company", Span::raw(company)));
        }
        lines.extend(fact("Home", Span::raw(tilde(&profile.home, self.home))));
        let agent = profile.agent.agent();
        if profile.kind == Kind::Usual {
            lines.extend(fact(
                "",
                report::usual(agent.title()).fg(self.look.paint.label()),
            ));
            return lines;
        }
        if !agent.is_managed() {
            lines.extend(fact(
                "",
                report::plain(agent.title()).fg(self.look.paint.label()),
            ));
            return lines;
        }
        let record = profile.record.clone().unwrap_or_default();
        let mut means = None;
        for (name, value) in report::settings_facts(&record, self.home) {
            if !name.is_empty() {
                lines.extend(means.take().into_iter().flatten());
            }
            lines.extend(fact(name, Span::raw(value)));
            let found = report::meaning(name).filter(|_| explained);
            means = means.or(found.map(|means| fact("", means.fg(self.look.paint.label()))));
        }
        lines.extend(means.into_iter().flatten());
        lines
    }
}

/// What does not fit goes on under the value, not under the label.
fn fact(
    name: &'static str,
    value: Span<'static>,
    room: usize,
    paint: &Paint,
) -> Vec<Line<'static>> {
    let line = |(n, text): (usize, String)| {
        let name = if n == 0 { name } else { "" };
        let name = format!("{name:<LABEL$} ").fg(paint.label());
        Line::from(vec![name, Span::styled(text, value.style)])
    };
    let rows = in_rows(&value.content, room).into_iter().enumerate();
    rows.map(line).collect()
}

/// A word wider than the room is a row of its own.
pub(super) fn in_rows(text: &str, room: usize) -> Vec<String> {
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
