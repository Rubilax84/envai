//! A program a key needs and this Mac lacks, offered with what it is and the
//! command that installs it: codeglance, or the agent a profile starts; and
//! a newer codeglance, brought up to date the way it was installed.

use std::path::PathBuf;

use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;
use ratatui::style::{Style, Stylize};
use ratatui::text::Line;
use ratatui::widgets::{Block, BorderType, Padding, Paragraph, Wrap};

use super::footer::{BETWEEN, Pair, hints};
use super::next::Next;
use super::panel::centred;
use super::skin::Look;
use super::{Action, Glance};
use crate::core::agent::AgentKind;
use crate::core::codeglance;
use crate::core::os::THIS_COMPUTER;
use crate::core::programs::Getting;
use crate::core::release::Version;

const WIDTH: u16 = 60;
/// The borders and the padding beside the text.
const AROUND: u16 = 4;
const BORDERS: u16 = 2;
const HINT: [Pair; 2] = [("y", "install"), ("any other key", "cancels")];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Offer {
    /// codeglance, then given to this profile's agent where one asked.
    Codeglance(Option<PathBuf>),
    /// The agent's own command, which its profiles start.
    Agent(AgentKind),
    /// A newer codeglance than the one installed.
    Upgrade { from: Version, to: Version },
}

impl Offer {
    /// `y` installs or upgrades it; any other key leaves it.
    pub(super) fn press(self, key: KeyCode) -> Next {
        if key != KeyCode::Char('y') {
            return Next::default();
        }
        Next::act(match self {
            Offer::Codeglance(asked) => Action::InstallCodeglance(asked),
            Offer::Agent(kind) => Action::InstallAgent(kind),
            Offer::Upgrade { .. } => Action::UpgradeCodeglance,
        })
    }

    fn said(&self, glance: &Glance) -> (String, String, Getting) {
        match self {
            Offer::Codeglance(_) => (
                " Install codeglance? ".into(),
                codeglance::WHAT.into(),
                glance.install,
            ),
            Offer::Agent(kind) => {
                let agent = kind.agent();
                let title = agent.title();
                let means = format!(
                    "{title} is not installed on {THIS_COMPUTER}, so its profiles cannot start. \
                     Its own command is {}.",
                    agent.command()
                );
                (format!(" Install {title}? "), means, agent.getting())
            }
            Offer::Upgrade { from, to } => (
                " Upgrade codeglance? ".into(),
                format!("codeglance {to} is out; {THIS_COMPUTER} has {from}."),
                glance.upgrade,
            ),
        }
    }
}

/// What it is and how it is installed, before it is.
pub(super) fn draw(offer: &Offer, glance: &Glance, look: &Look, frame: &mut Frame, body: Rect) {
    let paint = &look.paint;
    let (title, means, getting) = offer.said(glance);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(paint.accent()))
        .padding(Padding::horizontal(1))
        .title(Line::from(title).bold());
    let runs = format!("It runs: {}", getting.line());
    // The command is copied from here: as wide as it, where the screen is.
    let wide = u16::try_from(runs.chars().count()).unwrap_or(u16::MAX);
    let text = vec![
        Line::raw(means),
        Line::raw(""),
        Line::raw(runs).fg(paint.label()),
        Line::raw(""),
        hints(&HINT, BETWEEN, look),
    ];
    let text = Paragraph::new(text).wrap(Wrap { trim: true });
    let width = WIDTH
        .max(wide.saturating_add(AROUND))
        .min(body.width.saturating_sub(2));
    let lines = text.line_count(width.saturating_sub(AROUND)) as u16;
    let area = centred(body, width, lines.saturating_add(BORDERS).min(body.height));
    super::view::clear(frame, area, paint);
    frame.render_widget(text.block(block), area);
}
