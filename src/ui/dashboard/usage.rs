//! The page of every profile's limits, drawn with the gauges the details of
//! one profile have.

use super::limits_display::{Display, display};
use super::limits_view::{body_height, draw_body};
use super::panel::centred;
use super::screen::Screen;
use super::view::clear;
use crate::core::profile::Profile;
use crate::core::text::printable;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Style, Stylize};
use ratatui::text::Line;
use ratatui::widgets::{Block, BorderType, Padding, Paragraph};

const WIDTH: u16 = 106;
/// The borders and the padding inside them.
const AROUND: u16 = 4;
const BORDERS: u16 = 2;
/// The free columns `centred` leaves.
const FREE: u16 = 2;
const TITLE: u16 = 1;
/// Between two profiles.
const GAP: u16 = 1;
const NO_PROFILES: &str = "No profiles yet.";

pub(super) fn draw(first: usize, screen: &Screen, frame: &mut Frame, body: Rect) {
    let profiles = &screen.rows.profiles;
    let first = first.min(profiles.len().saturating_sub(1));
    let shown: Vec<(&Profile, Display)> = profiles[first..]
        .iter()
        .map(|profile| (profile, display(screen.seen, profile)))
        .collect();
    let room = WIDTH
        .min(body.width.saturating_sub(FREE))
        .saturating_sub(AROUND);
    let height = |limits: &Display| TITLE + body_height(limits, room, true);
    let wanted = match shown.len() {
        0 => TITLE,
        _ => {
            shown.iter().fold(0u16, |sum, (_, limits)| {
                sum.saturating_add(height(limits) + GAP)
            }) - GAP
        }
    };
    let wanted = wanted.saturating_add(BORDERS).min(body.height);
    let area = centred(body, WIDTH, wanted);
    let paint = &screen.look.paint;
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(paint.accent()))
        .padding(Padding::horizontal(1))
        .title(" Usage and limits ");
    let inner = block.inner(area);
    clear(frame, area, paint);
    frame.render_widget(block, area);
    if shown.is_empty() {
        frame.render_widget(Paragraph::new(NO_PROFILES), inner);
    }
    let mut y = inner.y;
    for (profile, limits) in &shown {
        let part = Rect {
            y,
            height: height(limits),
            ..inner
        };
        let title = Rect {
            height: TITLE,
            ..part
        };
        let under = Rect {
            y: y.saturating_add(TITLE),
            height: part.height - TITLE,
            ..part
        };
        let name = printable(&profile.name);
        let name = format!("{name}   {}", profile.agent.agent().title());
        let name = Line::from(name).bold().fg(paint.accent());
        frame.render_widget(name, title.intersection(inner));
        let under = under.intersection(inner);
        draw_body(frame, under, limits, screen.seen.now, true, screen.look);
        y = y.saturating_add(part.height + GAP);
        if y >= inner.bottom() {
            break;
        }
    }
}
