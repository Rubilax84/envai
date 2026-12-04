//! The agents envai can start that have no profile yet, listed under the
//! profiles: one this Mac lacks is offered with its installer, one installed
//! and never started is started where the person is, and its profile appears
//! once it has run. Claude is not among them: envai brings its own.

use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Padding, Paragraph, Wrap};

use super::offer::Offer;
use super::view::straw;
use super::{Action, Dashboard, Mode};
use crate::core::agent::AgentKind;
use crate::core::fsutil::tilde;

impl Dashboard {
    /// The offered agents envai only starts, of which no profile is listed.
    pub(super) fn absent(&self) -> Vec<AgentKind> {
        let listed = |kind: &AgentKind| self.profiles.iter().any(|p| p.agent == *kind);
        let outside = |kind: &AgentKind| kind.outside().is_some();
        let offered = self.offered.iter().copied();
        offered
            .filter(|kind| outside(kind) && !listed(kind))
            .collect()
    }

    /// The profiles, then the absent agents.
    pub(super) fn rows(&self) -> usize {
        self.profiles.len() + self.absent().len()
    }

    /// The absent agent the selection is on, if it is past the profiles.
    pub(super) fn absent_selected(&self) -> Option<AgentKind> {
        let past = self.selected.checked_sub(self.profiles.len())?;
        self.absent().get(past).copied()
    }

    fn is_missing(&self, kind: AgentKind) -> bool {
        self.missing.contains(&kind)
    }

    /// Enter installs it or starts it; nothing else has a profile to act on.
    pub(super) fn on_absent(&mut self, kind: AgentKind, key: KeyCode) -> Option<Action> {
        match key {
            KeyCode::Enter if self.is_missing(kind) => {
                self.mode = Mode::Offer(Offer::Agent(kind));
                None
            }
            KeyCode::Enter => Some(Action::FirstStart(kind)),
            _ => None,
        }
    }

    /// What Enter does on it, for the keys along the bottom.
    pub(super) fn absent_key(&self, kind: AgentKind) -> (&'static str, &'static str) {
        match self.is_missing(kind) {
            true => ("enter", "install"),
            false => ("enter", "start"),
        }
    }

    pub(super) fn absent_lines(&self, kind: AgentKind, selected: bool) -> Vec<Line<'static>> {
        let bar = match selected {
            true => "▌".fg(straw()),
            false => Span::raw(" "),
        };
        let title = kind.agent().title();
        let name = match selected {
            true => title.bold(),
            false => title.dim(),
        };
        let state = match self.is_missing(kind) {
            true => "not installed",
            false => "installed, never started",
        };
        vec![
            Line::from(vec![bar.clone(), " ○ ".dim(), name]),
            Line::from(vec![bar, Span::raw("   "), state.dim()]),
        ]
    }

    pub(super) fn draw_absent(&self, kind: AgentKind, frame: &mut Frame, area: Rect) {
        let agent = kind.agent();
        let title = agent.title();
        let said = match self.is_missing(kind) {
            true => format!(
                "{title} is not installed on this Mac. Enter shows the command that \
                 installs it, and runs it only on your yes."
            ),
            false => format!(
                "{title} is installed but was never started, so it has no profile yet. \
                 Enter starts {} in {}; its profile is listed once it has run.",
                agent.command(),
                tilde(&self.here.dir, &self.home)
            ),
        };
        let block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(Color::Reset).dim())
            .padding(Padding::horizontal(1))
            .title(Line::from(format!(" {title} ")).bold());
        let text = vec![Line::raw(""), Line::raw(said)];
        let text = Paragraph::new(text).wrap(Wrap { trim: false });
        frame.render_widget(text.block(block), area);
    }
}
