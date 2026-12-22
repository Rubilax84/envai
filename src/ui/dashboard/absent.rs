//! The agents envai can start that have no profile yet, listed under the
//! profiles: one this Mac lacks is offered with its installer, one installed
//! and never started is started where the person is, and its profile appears
//! once it has run. Claude is not among them: envai brings its own.

use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::{Margin, Rect};
use ratatui::style::Stylize;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};

use super::next::{Facts, Next};
use super::offer::Offer;
use super::panel::bar;
use super::screen::Screen;
use super::tones::Role;
use super::{Action, Mode};
use crate::core::agent::AgentKind;
use crate::core::fsutil::tilde;
use crate::core::os::THIS_COMPUTER;

/// Enter installs it or starts it; nothing else has a profile to act on.
pub(super) fn press(facts: &Facts, kind: AgentKind, key: KeyCode) -> Next {
    match key {
        KeyCode::Enter if facts.seen.is_missing(kind) => Next::to(Mode::Offer(Offer::Agent(kind))),
        KeyCode::Enter => Next::act(Action::FirstStart(kind)),
        _ => Next::default(),
    }
}

impl Screen<'_> {
    /// What Enter does on it, for the keys along the bottom.
    pub(super) fn absent_key(&self, kind: AgentKind) -> (&'static str, &'static str) {
        match self.seen.is_missing(kind) {
            true => ("enter", "install"),
            false => ("enter", "start"),
        }
    }

    pub(super) fn absent_lines(&self, kind: AgentKind, selected: bool) -> Vec<Line<'static>> {
        let bar = bar(selected, self.look.paint.role(Role::Bright), self.look);
        let title = kind.agent().title();
        let name = match selected {
            true => title.fg(self.look.paint.role(Role::Bright)).bold(),
            false => title.fg(self.look.paint.label()),
        };
        let state = match self.seen.is_missing(kind) {
            true => "not installed",
            false => "installed, never started",
        };
        vec![
            Line::from(vec![bar.clone(), " ○ ".fg(self.look.paint.label()), name]),
            Line::from(vec![
                bar,
                Span::raw("   "),
                state.fg(self.look.paint.label()),
            ]),
        ]
    }

    pub(super) fn draw_absent(&self, kind: AgentKind, frame: &mut Frame, area: Rect) {
        let agent = kind.agent();
        let title = agent.title();
        let (state, said) = match self.seen.is_missing(kind) {
            true => (
                "not installed",
                vec![
                    format!("{title} is not installed on {THIS_COMPUTER}."),
                    "Enter shows the command that installs it, and runs it only on your yes."
                        .to_owned(),
                ],
            ),
            false => (
                "installed, never started",
                vec![
                    format!(
                        "{title} is installed but was never started, so it has no profile yet."
                    ),
                    format!(
                        "Enter starts {} in {}; its profile is listed once it has run.",
                        agent.command(),
                        tilde(&self.rows.here.dir, self.home)
                    ),
                ],
            ),
        };
        let head = Line::from(vec![
            title.fg(self.look.paint.role(Role::Bright)).bold(),
            Span::raw("  "),
            state.fg(self.look.paint.label()),
        ]);
        let mut text = vec![head, Line::raw("")];
        text.extend(said.into_iter().map(Line::from));
        let text = Paragraph::new(text).wrap(Wrap { trim: false });
        frame.render_widget(text, area.inner(Margin::new(2, 1)));
    }
}
