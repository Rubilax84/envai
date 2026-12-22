//! The header: beside the logo the folder, what starts in it, what there is
//! to look at and the time; on a small screen the same in one line.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Stylize;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::logo;
use super::ornament::slab;
use crate::ui::dashboard::header;
use crate::ui::dashboard::screen::Screen;
use crate::ui::dashboard::tones::Role;

/// The lines of the header the folder and what starts in it stand on.
const FOLDER: u16 = 1;
const STARTS: u16 = 3;
/// Kept free at the right edge.
const EDGE: u16 = 2;
/// Between the folder and what stands at the right of its line.
const APART: u16 = 2;

pub(super) fn draw_logo(screen: &Screen, frame: &mut Frame, area: Rect) {
    let paint = &screen.look.paint;
    logo::draw(paint, frame, area);
    let beside = Rect {
        x: area.x + logo::WIDTH,
        width: area.width - logo::WIDTH - EDGE,
        ..area
    };
    let row = |n: u16| beside.rows().nth(n.into()).unwrap_or_default();
    let notices: Vec<Line> = header::notices(screen.seen)
        .into_iter()
        .map(|(said, _)| Line::from(said.fg(paint.accent())))
        .collect();
    // One stands beside the folder; of three the first goes over it.
    let first = u16::from(usize::from(STARTS - FOLDER) >= notices.len());
    let widest = notices.iter().map(Line::width).max().unwrap_or(0) as u16;
    for (n, notice) in (first..).zip(notices) {
        frame.render_widget(notice.right_aligned(), row(n));
    }
    let room = beside.width.saturating_sub(widest + APART);
    let folder = header::folder(screen, room.into());
    let folder = folder.fg(paint.role(Role::Bright)).bold();
    frame.render_widget(Line::from(folder), row(FOLDER));

    let mut starts = Line::default();
    for name in header::starting(screen) {
        let before = if starts.width() == 0 { "starts " } else { "  " };
        starts.extend([before.fg(paint.label()), name]);
    }
    let time = Line::from(
        header::time(screen.seen)
            .unwrap_or_default()
            .fg(paint.label()),
    );
    let parts = [Constraint::Min(0), Constraint::Length(time.width() as u16)];
    let parts = Layout::horizontal(parts).spacing(APART);
    let [left, right] = parts.areas(row(STARTS));
    frame.render_widget(starts, left);
    frame.render_widget(time, right);
}

pub(super) fn draw_line(screen: &Screen, frame: &mut Frame, area: Rect) {
    let paint = &screen.look.paint;
    let mut said = Line::from_iter(slab(" envai ".into(), paint));
    for (notice, _) in header::notices(screen.seen) {
        said.push_span(format!("  {notice}").fg(paint.accent()));
    }
    let time = header::time(screen.seen).map(|time| format!(" {time} "));
    let time = Span::from(time.unwrap_or_default()).fg(paint.label());
    let parts = [
        Constraint::Length(said.width() as u16),
        Constraint::Min(0),
        Constraint::Length(time.width() as u16),
    ];
    let [left, middle, right] = Layout::horizontal(parts).areas(area);
    frame.render_widget(said, left);
    let place = Paragraph::new(header::place(screen, middle.width.into()));
    frame.render_widget(place.right_aligned(), middle);
    frame.render_widget(time, right);
}
