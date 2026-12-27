//! A list that stands over the screen: what it is drawn in.

use ratatui::Frame;
use ratatui::layout::{Constraint, Flex, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, BorderType, List, ListItem, ListState, Paragraph};

use super::paint::Paint;
use super::scrollbar;
use super::skin::Look;

/// How wide a panel is where it asks for nothing else.
pub(super) const WIDTH: u16 = 68;
const BORDERS: u16 = 2;

pub(super) struct Panel<'a> {
    pub title: String,
    pub colour: Color,
    pub paint: &'a Paint,
    /// The most it takes of the screen's width.
    pub width: u16,
    /// What stands above the rows and does not move with them.
    pub head: Vec<Line<'a>>,
    pub rows: usize,
    /// Lines kept for the rows also where they take fewer, so that a list that
    /// is being narrowed stays where it is.
    pub keeps: u16,
    pub selected: usize,
}

impl<'a> Panel<'a> {
    /// `row` draws one, for so wide a place, in as many lines as it needs. The
    /// panel's place is what comes back.
    pub(super) fn draw(
        self,
        frame: &mut Frame,
        body: Rect,
        row: impl Fn(usize, usize) -> Vec<Line<'a>>,
    ) -> Rect {
        let head = self.head.len() as u16;
        let width = inner_width(body, self.width);
        let rows: Vec<_> = (0..self.rows).map(|n| row(n, width)).collect();
        let lines: usize = rows.iter().map(Vec::len).sum();
        let lines = u16::try_from(lines).unwrap_or(u16::MAX);
        let wanted = lines.max(self.keeps).saturating_add(head + BORDERS);
        let area = centred(body, self.width, wanted);
        let block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(self.colour))
            .title(Line::from(self.title).bold());
        let inner = block.inner(area);
        super::view::clear(frame, area, self.paint);
        frame.render_widget(block, area);
        let parts = [Constraint::Length(head), Constraint::Min(1)];
        let [above, list] = Layout::vertical(parts).areas(inner);
        frame.render_widget(Paragraph::new(self.head), above);
        let items = rows.into_iter().map(|row| ListItem::new(Text::from(row)));
        let mut state = ListState::default().with_selected(Some(self.selected));
        frame.render_stateful_widget(List::new(items), list, &mut state);
        if lines > list.height {
            scrollbar::draw(self.rows, self.selected, self.paint, frame, list);
        }
        area
    }
}

/// How wide a line may be in a panel that asks for `width`.
pub(super) fn inner_width(body: Rect, width: u16) -> usize {
    within(body, width).saturating_sub(BORDERS).into()
}

/// As wide as `width`, with the screen's edges left free.
fn within(area: Rect, width: u16) -> u16 {
    width.min(area.width.saturating_sub(2))
}

pub(super) fn centred(area: Rect, width: u16, height: u16) -> Rect {
    let [row] = Layout::vertical([Constraint::Length(height)])
        .flex(Flex::Center)
        .areas(area);
    let [place] = Layout::horizontal([Constraint::Length(within(area, width))])
        .flex(Flex::Center)
        .areas(row);
    place
}

/// What points at a row among lines of text; the others keep as much room.
pub(super) fn pointer(selected: bool, look: &Look) -> Span<'static> {
    let pointer = Span::raw(format!("{} ", look.skin.ornament.pointer()));
    match selected {
        true => pointer.fg(look.paint.accent()).bold(),
        false => " ".repeat(pointer.width()).into(),
    }
}

/// The selected row is marked by more than its weight; the others keep as
/// much room.
pub(super) fn bar(selected: bool, colour: Color, look: &Look) -> Span<'static> {
    let bar = Span::raw(look.skin.ornament.bar());
    match selected {
        true => bar.fg(colour),
        false => " ".repeat(bar.width()).into(),
    }
}
