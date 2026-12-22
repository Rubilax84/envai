//! A list that stands over the screen: what it is drawn in.

use ratatui::Frame;
use ratatui::layout::{Constraint, Flex, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{
    Block, BorderType, List, ListItem, ListState, Paragraph, Scrollbar, ScrollbarOrientation,
    ScrollbarState,
};

use super::paint::Paint;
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
    /// How many lines a row takes.
    pub each: u16,
    pub rows: usize,
    pub selected: usize,
}

impl<'a> Panel<'a> {
    /// `row` draws one, for so wide a place.
    pub(super) fn draw(
        self,
        frame: &mut Frame,
        body: Rect,
        row: impl Fn(usize, usize) -> Vec<Line<'a>>,
    ) {
        let head = self.head.len() as u16;
        let rows = (self.rows as u16).saturating_mul(self.each);
        let wanted = rows.saturating_add(head + BORDERS);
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
        let items = (0..self.rows).map(|n| ListItem::new(Text::from(row(n, list.width.into()))));
        let mut state = ListState::default().with_selected(Some(self.selected));
        frame.render_stateful_widget(List::new(items), list, &mut state);
        if rows > list.height {
            let bar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
                .begin_symbol(Some("↑"))
                .end_symbol(Some("↓"))
                .style(Style::new().fg(self.paint.label()));
            let mut state = ScrollbarState::new(self.rows).position(self.selected);
            frame.render_stateful_widget(bar, list, &mut state);
        }
    }
}

pub(super) fn centred(area: Rect, width: u16, height: u16) -> Rect {
    let [row] = Layout::vertical([Constraint::Length(height)])
        .flex(Flex::Center)
        .areas(area);
    let width = width.min(area.width.saturating_sub(2));
    let [place] = Layout::horizontal([Constraint::Length(width)])
        .flex(Flex::Center)
        .areas(row);
    place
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
