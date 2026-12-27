//! How one room is written in the list of rooms.

use std::time::SystemTime;

use console::{measure_text_width, truncate_str};
use ratatui::style::Stylize;
use ratatui::text::{Line, Span};
use ratatui::widgets::ListItem;

use super::paint::Paint;
use super::rooms_view::fit_words;
use super::tones::Role;
use crate::core::room::list::{Details, RoomSummary};
use crate::ui::ago;

/// Said before what was decided, which could pass for the topic.
const DECIDED: &str = "decided: ";

/// What every row of the list is written by.
pub(super) struct Row<'a> {
    pub now: SystemTime,
    pub width: usize,
    /// There is little height: a decided room leaves out how it ended, its
    /// members and the time for a turn, for more rooms to be in sight.
    pub is_low: bool,
    pub paint: &'a Paint,
}

impl Row<'_> {
    pub(super) fn of(
        &self,
        pointer: Span<'static>,
        room: &RoomSummary,
        is_earlier: bool,
    ) -> ListItem<'static> {
        let bright = self.paint.role(Role::Bright);
        let name = room.name.clone().fg(bright).bold();
        match &room.details {
            Err(error) => {
                ListItem::new(Line::from(vec![pointer, name, format!("  {error}").into()]))
                    .fg(self.paint.label())
                    .dim()
            }
            Ok(details) if is_earlier => self.earlier(pointer, &room.name, details),
            Ok(details) => {
                let head = Line::from(vec![pointer, name, "  ".into()]);
                self.whole(head, details)
            }
        }
    }

    /// In one line: its topic, members and limit are those of the room over it.
    fn earlier(&self, pointer: Span<'static>, name: &str, details: &Details) -> ListItem<'static> {
        let said = match &details.decision {
            Some(decision) => format!("{DECIDED}{decision}"),
            None => details.status(),
        };
        let start = Line::from(vec![pointer, format!("└ {name}  ").into()]);
        ListItem::new(self.with_age(start, &said, details)).fg(self.paint.label())
    }

    fn whole(&self, start: Line<'static>, details: &Details) -> ListItem<'static> {
        let label = self.paint.label();
        let mut lines = vec![self.with_age(start, &details.topic, details)];
        if let Some(decision) = &details.decision {
            let mut line = Line::from(vec!["  ".into(), DECIDED.fg(label)]);
            let room = self.width.saturating_sub(line.width());
            line.push_span(fitted(decision, room));
            lines.push(line);
        }
        if self.is_low && details.decision.is_some() {
            return ListItem::new(lines);
        }
        let mut below = Line::from(format!("  {}", details.status()));
        below.push_span(format!(" · {} min a turn", details.turn_limit).fg(label));
        // A long roster can span more than one line. Keep each drop mark
        // beside its member and the limit beside the status.
        for (i, member) in details.members_with_status().enumerate() {
            let comma = if i + 1 == details.members.len() {
                ""
            } else {
                ","
            };
            let space = if i == 0 { "  " } else { " " };
            if below.width() + space.len() + measure_text_width(&member) + comma.len() > self.width
            {
                lines.push(below);
                below = Line::raw("  ");
            } else {
                below.push_span(space);
            }
            below.push_span(format!("{member}{comma}").fg(label));
        }
        lines.push(below);
        ListItem::new(lines)
    }

    /// `start`, as much of `said` as fits, and the last activity at the right.
    fn with_age(&self, start: Line<'static>, said: &str, details: &Details) -> Line<'static> {
        let last = ago::last_message(details.moved_at(), self.now);
        let mut line = start;
        let taken = line.width() + measure_text_width(&last);
        let room = self.width.saturating_sub(taken);
        let said = fitted(said, room.saturating_sub(2));
        let gap = room.saturating_sub(measure_text_width(&said));
        line.push_span(said);
        line.push_span(" ".repeat(gap));
        line.push_span(last.fg(self.paint.label()));
        line
    }
}

/// Whole words, or, where not even the first fits, as in a language that puts
/// no spaces between them, as much of it as does.
pub(super) fn fitted(text: &str, width: usize) -> String {
    match fit_words(text, width) {
        words if words == "…" => truncate_str(text, width, "…").into_owned(),
        words => words,
    }
}
