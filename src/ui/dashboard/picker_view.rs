//! How the folders to give are drawn.

use std::path::Path;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Stylize};
use ratatui::text::{Line, Span};

use super::paint::Paint;
use super::panel::{Panel, bar};
use super::picker::Picker;
use super::skin::Look;
use super::view::tail;
use crate::core::folders::Right;
use crate::core::fsutil::tilde;
use crate::core::text::printable;

pub(super) struct Around<'a> {
    pub name: &'a str,
    pub colour: Color,
    pub look: &'a Look,
    pub here: &'a Path,
    pub home: &'a Path,
    pub confined: bool,
}

pub(super) fn draw(picker: &Picker, around: &Around, frame: &mut Frame, body: Rect) {
    let panel = Panel {
        title: match &picker.group {
            Some(group) => format!(" Folders of the group {group} "),
            None => format!(" Folders {} may use ", around.name),
        },
        colour: around.colour,
        paint: &around.look.paint,
        width: super::panel::WIDTH,
        head: heading(picker, around.confined, &around.look.paint),
        each: 1,
        rows: picker.rows.len(),
        selected: picker.selected,
    };
    panel.draw(frame, body, |n, width| vec![row(picker, n, around, width)]);
}

fn heading(picker: &Picker, confined: bool, paint: &Paint) -> Vec<Line<'static>> {
    let (edit, read) = (picker.folders.edit.len(), picker.folders.read.len());
    let below = match (confined, &picker.group) {
        (false, _) => " confine is off: all is open".fg(paint.straw()),
        (true, None) => "".into(),
        (true, Some(_)) => " A session in an edit folder may use them all".fg(paint.label()),
    };
    vec![
        Line::from(format!(" {edit} to edit, {read} to read")),
        Line::from(below),
    ]
}

fn row(picker: &Picker, n: usize, around: &Around, width: usize) -> Line<'static> {
    let folder = &picker.rows[n];
    let bar = bar(n == picker.selected, around.colour, around.look);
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
    let paint = &around.look.paint;
    let mark = mark(picker, folder, paint);
    let taken = bar.width() + mark.width() + note.chars().count() + here.chars().count();
    let name = Span::raw(tail(&name, width.saturating_sub(taken + 1)));
    let name = match n == picker.selected {
        true => name.bold(),
        false => name,
    };
    Line::from(vec![
        bar,
        mark,
        name,
        note.fg(paint.label()),
        here.fg(paint.accent()),
    ])
}

/// What a folder has from one above stands in brackets.
fn mark(picker: &Picker, folder: &Path, paint: &Paint) -> Span<'static> {
    let word = |right| match right {
        Right::Edit => "edit",
        Right::Read => "read",
    };
    if let Some(right) = picker.folders.given(folder) {
        return format!("  {}   ", word(right)).fg(paint.moss()).bold();
    }
    match picker.folders.inherited(folder) {
        Some((right, _)) => format!(" ({})  ", word(right)).fg(paint.label()),
        None => "   -     ".fg(paint.label()),
    }
}

fn name_of(folder: &Path) -> String {
    let name = folder.file_name().unwrap_or(folder.as_os_str());
    printable(&name.to_string_lossy())
}
