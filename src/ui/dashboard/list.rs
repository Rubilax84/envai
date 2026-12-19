//! The list on the left: a profile takes two lines, its name with its 5 h
//! limit, and its plan under it. The selected one has a lighter ground and
//! a bar in its own colour.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Style, Stylize};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{
    List, ListItem, ListState, Scrollbar, ScrollbarOrientation, ScrollbarState,
};

use super::colours::{Role, hue, role};
use super::level::{Level, said};
use super::limits_display::display;
use super::screen::Screen;
use super::view::{COMPACT, clay, straw};
use crate::core::identity::Login;
use crate::core::profile::Profile;
use crate::ui::ending::Ending;
use crate::ui::listing;

/// The bar before a selected entry.
pub(super) const BAR: &str = "▌";
const NOT_SIGNED_IN: &str = "not signed in";
/// A Claude run under `confine` cannot show whether it is signed in; the
/// title says so in full.
const NOT_SEEN: &str = "login not seen";
const LOGIN_ENDS: &str = "  login ends";
const LOGIN_ENDED: &str = "  login ended";

impl Screen<'_> {
    pub(super) fn draw_list(&self, frame: &mut Frame, area: Rect, each: u16) {
        let width = usize::from(area.width);
        let profiles = self.rows.profiles.iter().enumerate();
        let profiles = profiles.map(|(n, profile)| self.list_lines(n, profile, width, each));
        let first = self.rows.profiles.len();
        let absent = self.rows.absent().into_iter().enumerate();
        let absent =
            absent.map(|(n, kind)| self.absent_lines(kind, first + n == self.rows.selected));
        let items = profiles.chain(absent).map(|mut lines| {
            lines.resize(each.into(), Line::raw(""));
            ListItem::new(Text::from(lines))
        });
        let selected = Style::new().bg(role(Role::Selected));
        let mut state = ListState::default().with_selected(Some(self.rows.selected));
        frame.render_stateful_widget(List::new(items).highlight_style(selected), area, &mut state);
        if self.rows.count() as u16 * each > area.height {
            let bar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
                .begin_symbol(Some("↑"))
                .end_symbol(Some("↓"))
                .style(Style::new().fg(role(Role::Label)));
            let mut state = ScrollbarState::new(self.rows.count()).position(self.rows.selected);
            let [bar_area, _] =
                Layout::horizontal([Constraint::Min(0), Constraint::Length(1)]).areas(area);
            frame.render_stateful_widget(bar, bar_area, &mut state);
        }
    }

    /// The five hours' share is `—` where the agent has no limit data.
    fn five_hour_percent(&self, profile: &Profile) -> Option<u8> {
        display(self.seen, profile).five_hours()
    }

    fn list_lines(
        &self,
        n: usize,
        profile: &Profile,
        width: usize,
        each: u16,
    ) -> Vec<Line<'static>> {
        let colour = hue(n);
        let selected = n == self.rows.selected;
        let bar = match selected {
            true => Span::raw(BAR).fg(colour),
            false => Span::raw(" "),
        };
        let at_work = !self.seen.running(&profile.home).is_empty();
        let dot = match at_work {
            true => " ● ".fg(colour),
            false => " ○ ".fg(role(Role::Label)),
        };
        let percent = self.five_hour_percent(profile);
        let level = Level::of(percent);
        let share = said(percent);
        let room = width.saturating_sub(1 + dot.width() + share.len() + 2);
        let name = super::talks::head(&profile.name, room);
        let name = match selected {
            true => name.fg(colour).bold(),
            false => name.fg(colour),
        };
        let under = match profile.identity.login {
            Login::Absent => Span::raw(NOT_SIGNED_IN).fg(role(Role::Red)),
            Login::Unseen => Span::raw(NOT_SEEN).fg(role(Role::Label)),
            Login::Held => Span::raw(listing::tag(profile)).fg(role(Role::Label)),
        };
        let taken = 1 + dot.width() + name.width() + share.chars().count() + 1;
        let beside = match each == COMPACT && taken + 2 + under.width() < width {
            true => vec![Span::raw("  "), under.clone()],
            false => Vec::new(),
        };
        let used = taken + beside.iter().map(Span::width).sum::<usize>();
        let pad = Span::raw(" ".repeat(width.saturating_sub(used).max(1)));
        let mut head = vec![bar.clone(), dot, name];
        head.extend(beside);
        head.extend([pad, share.fg(level.colour())]);
        let head = Line::from(head);
        match each {
            COMPACT => vec![head],
            _ => {
                let mut second = vec![bar, Span::raw("   "), under];
                second.extend(self.warning(profile));
                vec![head, Line::from(second)]
            }
        }
    }

    /// A login that ends soon or has ended is told in the list too, so it is
    /// seen without choosing the profile.
    fn warning(&self, profile: &Profile) -> Option<Span<'static>> {
        match self.seen.ending(profile)? {
            Ending::Soon(_) => Some(Span::raw(LOGIN_ENDS).fg(straw())),
            Ending::Over => Some(Span::raw(LOGIN_ENDED).fg(clay())),
            Ending::Later(_) => None,
        }
    }
}
