//! What the header says: envai and what is new with it at the left, the
//! folder the person is in and what starts there at the right.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Stylize;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::screen::Screen;
use super::tones::Role;
use super::view::tail;
use crate::core::fsutil::tilde;
use crate::core::release::Version;

impl Screen<'_> {
    /// Both on one line. The folder gives way to the rest.
    pub(super) fn draw_headline(&self, frame: &mut Frame, area: Rect) {
        let news = self.news();
        let halves = [Constraint::Length(news.width() as u16), Constraint::Min(0)];
        let [left, right] = Layout::horizontal(halves).areas(area);
        frame.render_widget(Paragraph::new(news), left);
        let place = Paragraph::new(self.place(right.width.into()));
        frame.render_widget(place.right_aligned(), right);
    }

    /// envai, its version, and what there is to look at.
    pub(super) fn news(&self) -> Line<'static> {
        let paint = &self.look.paint;
        let mut said = vec![
            Span::raw(" "),
            "envai".fg(paint.role(Role::Bright)).bold(),
            format!(" {}", Version::of_envai()).fg(paint.label()),
        ];
        if let Some(installed) = &self.seen.installed {
            said.push(format!("  {installed} is installed").fg(paint.straw()));
        } else if let Some(newer) = &self.seen.newer {
            said.push(format!("  {newer} is out").fg(paint.straw()));
        }
        if let Some(hint) = self.seen.quarantine.hint() {
            said.push(format!("  {hint}").fg(paint.clay()));
        }
        if let Some(badge) = super::rooms::badge(self.seen.rooms.rows.as_deref()) {
            said.push(format!("  {badge}").fg(paint.clay()));
        }
        Line::from(said)
    }

    /// The folder and the profiles that start in it, in `width`; the end of
    /// the folder is what is kept of it.
    pub(super) fn place(&self, width: usize) -> Line<'static> {
        let paint = &self.look.paint;
        let mut uses = Vec::new();
        for starts in &self.rows.here.starts {
            let mut profiles = self.rows.profiles.iter();
            let Some(n) = profiles.position(|p| p.home == starts.profile) else {
                continue;
            };
            let joint = if uses.is_empty() { " uses " } else { " and " };
            let name = self.rows.profiles[n].name.clone();
            uses.extend([joint.fg(paint.label()), name.fg(paint.hue(n)).bold()]);
        }
        uses.push(Span::raw(" "));
        let taken: usize = uses.iter().map(Span::width).sum();
        let room = width.saturating_sub(taken + 1);
        let dir = tail(&tilde(&self.rows.here.dir, self.home), room);
        Line::from_iter(std::iter::once(dir.fg(paint.label())).chain(uses))
    }
}
