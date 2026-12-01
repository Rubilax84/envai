//! How the folders to give are drawn.

use std::path::Path;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Clear, List, ListItem, ListState, Paragraph, Scrollbar,
    ScrollbarOrientation, ScrollbarState,
};

use super::dialog::centred;
use super::picker::Picker;
use super::view::{moss, straw, tail};
use crate::core::folders::Right;
use crate::core::fsutil::tilde;
use crate::core::text::printable;

const WIDTH: u16 = 68;
/// The borders, the totals and the line under them.
const AROUND_ROWS: u16 = 4;

pub(super) struct Around<'a> {
    pub name: &'a str,
    pub colour: Color,
    pub here: &'a Path,
    pub home: &'a Path,
    pub confined: bool,
}

pub(super) fn draw(picker: &Picker, around: &Around, frame: &mut Frame, body: Rect) {
    let wanted = picker.rows.len() as u16 + AROUND_ROWS;
    let area = centred(body, WIDTH, wanted.min(body.height));
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(around.colour))
        .title(Line::from(format!(" Folders {} may use ", around.name)).bold());
    let inner = block.inner(area);
    frame.render_widget(Clear, area);
    frame.render_widget(block, area);
    let [head, list] = Layout::vertical([Constraint::Length(2), Constraint::Min(1)]).areas(inner);
    frame.render_widget(Paragraph::new(heading(picker, around.confined)), head);
    let width = usize::from(list.width);
    let rows = (0..picker.rows.len()).map(|n| ListItem::new(row(picker, n, around, width)));
    let mut state = ListState::default().with_selected(Some(picker.selected));
    frame.render_stateful_widget(List::new(rows), list, &mut state);
    if picker.rows.len() > list.height.into() {
        let bar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(Some("↑"))
            .end_symbol(Some("↓"))
            .style(Style::new().dim());
        let mut state = ScrollbarState::new(picker.rows.len()).position(picker.selected);
        frame.render_stateful_widget(bar, list, &mut state);
    }
}

fn heading(picker: &Picker, confined: bool) -> Vec<Line<'static>> {
    let (edit, read) = (picker.folders.edit.len(), picker.folders.read.len());
    let off = match confined {
        true => "",
        false => " confine is off: all is open",
    };
    vec![
        Line::from(format!(" {edit} to edit, {read} to read")),
        Line::from(off.fg(straw())),
    ]
}

fn row(picker: &Picker, n: usize, around: &Around, width: usize) -> Line<'static> {
    let folder = &picker.rows[n];
    let bar = match n == picker.selected {
        true => "▌".fg(around.colour),
        false => Span::raw(" "),
    };
    let name = match n {
        0 => tilde(folder, around.home),
        _ => format!("  {}", name_of(folder)),
    };
    let note = match picker.folders.inherited(folder) {
        Some((_, above)) if n == picker.selected && picker.folders.given(folder).is_none() => {
            format!("  as {}", tilde(above, around.home))
        }
        _ if n == 0 => "  and all in it".into(),
        _ => String::new(),
    };
    let here = match folder == around.here {
        true => "  ◀ you are here",
        false => "",
    };
    let mark = mark(picker, folder);
    let taken = bar.width() + mark.width() + note.chars().count() + here.chars().count();
    let name = Span::raw(tail(&name, width.saturating_sub(taken + 1)));
    let name = match n == picker.selected {
        true => name.bold(),
        false => name,
    };
    Line::from(vec![bar, mark, name, note.dim(), here.fg(straw())])
}

/// What a folder has from one above stands in brackets.
fn mark(picker: &Picker, folder: &Path) -> Span<'static> {
    let word = |right| match right {
        Right::Edit => "edit",
        Right::Read => "read",
    };
    if let Some(right) = picker.folders.given(folder) {
        return format!("  {}   ", word(right)).fg(moss()).bold();
    }
    match picker.folders.inherited(folder) {
        Some((right, _)) => format!(" ({})  ", word(right)).dim(),
        None => "   -     ".dim(),
    }
}

fn name_of(folder: &Path) -> String {
    let name = folder.file_name().unwrap_or(folder.as_os_str());
    printable(&name.to_string_lossy())
}
