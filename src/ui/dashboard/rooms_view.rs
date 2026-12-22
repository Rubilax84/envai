//! Draw only the visible part of the open discussion. All text comes from
//! the worker's snapshot, including the full topic.
use std::time::SystemTime;

use console::measure_text_width;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, List, ListItem, ListState, Padding, Paragraph, Wrap};

use super::Seen;
use super::colours::{Role, hue, role};
use super::rooms::{Item, Page, Position, RoomsView};
use super::view::{clay, clear, label, moss, straw};
use crate::core::room::entry::{Entry, Kind, Stance};
use crate::core::room::list::RoomSummary;
use crate::core::text::{printable, printable_text};
use crate::ui::ago;

impl RoomsView {
    pub(super) fn draw(&self, seen: &Seen, frame: &mut Frame, body: Rect) {
        let block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(hue(0)))
            .padding(Padding::horizontal(1));
        let area = block.inner(body);
        clear(frame, body);
        if area.is_empty() {
            return;
        }
        let page = seen
            .rooms
            .transcript
            .as_deref()
            .zip(self.reader.as_ref())
            .map(|(log, reader)| {
                let page = reader.page(log, seen.now, (area.width, area.height));
                let first = page.first(reader);
                (page, first)
            });
        let title = match &page {
            Some((page, first)) => format!(
                " Rooms / {} · {} {} · {}% ",
                page.log.name,
                page.log.entries.len(),
                if page.log.entries.len() == 1 {
                    "entry"
                } else {
                    "entries"
                },
                page.percent(*first)
            ),
            None => self
                .open_room()
                .map_or_else(|| " Rooms ".into(), |name| format!(" Rooms / {name} ")),
        };
        frame.render_widget(block.title(Line::from(title).bold()), body);
        if let Some((page, first)) = page {
            return read(page, first, frame, area);
        }
        if self.reading() {
            return waiting(seen, frame, area);
        }
        let (items, selected) = self.items(seen);
        if items.is_empty() {
            return match seen.rooms.rows {
                None => unknown(seen, frame, area),
                Some(_) => say("No rooms yet", frame, area),
            };
        }
        let mut rows = Vec::new();
        let mut group = None;
        let mut at = 0;
        for (i, item) in items.iter().enumerate() {
            if let Item::Room(g, _) = item
                && !g.folds()
                && group != Some(g)
            {
                group = Some(g);
                rows.push(ListItem::new(Line::from(g.label()).fg(hue(0)).bold()));
            }
            if i == selected {
                at = rows.len()
            }
            let pointer = if i == selected {
                "› ".fg(straw()).bold()
            } else {
                "  ".into()
            };
            rows.push(match item {
                Item::Fold(g, count, expanded) => {
                    let arrow = if *expanded { "▾" } else { "▸" };
                    ListItem::new(Line::from(vec![
                        pointer,
                        format!("{arrow} {} ({count})", g.label()).fg(hue(0)).bold(),
                    ]))
                }
                Item::Room(_, room) => row(pointer, room, seen.now, area.width),
            });
        }
        let list = List::new(rows).highlight_style(Style::new().bg(role(Role::Selected)).bold());
        frame.render_stateful_widget(
            list,
            area,
            &mut ListState::default().with_selected(Some(at)),
        );
    }
}

/// Both room lists reserve a cell for the ellipsis only when needed.
pub(crate) fn fit_words(text: &str, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    if measure_text_width(text) <= width {
        return text.into();
    }
    let mut used = 0;
    let mut end = 0;
    for part in text.split_inclusive(char::is_whitespace) {
        if used + measure_text_width(part.trim_end()) >= width {
            break;
        }
        end += part.len();
        used += measure_text_width(part);
    }
    format!("{}…", text[..end].trim_end())
}

fn row(
    pointer: Span<'static>,
    room: &RoomSummary,
    now: SystemTime,
    width: u16,
) -> ListItem<'static> {
    let name = room.name.clone().fg(role(Role::Bright)).bold();
    let details = match &room.details {
        Err(error) => {
            return ListItem::new(Line::from(vec![pointer, name, format!("  {error}").into()]))
                .fg(label())
                .dim();
        }
        Ok(details) => details,
    };
    let width = usize::from(width);
    let last = ago::last_message(details.last_at, now);
    let mut head = Line::from(vec![pointer, name, "  ".into()]);
    let remaining = width.saturating_sub(head.width() + measure_text_width(&last));
    let topic = fit_words(&details.topic, remaining.saturating_sub(2));
    let gap = remaining.saturating_sub(measure_text_width(&topic));
    head.push_span(topic);
    head.push_span(" ".repeat(gap));
    head.push_span(last.fg(label()));
    let mut below = Line::from(format!("  {}", details.status()));
    below.push_span(format!(" · {} min a turn", details.turn_limit).fg(label()));
    let mut lines = vec![head];
    // A long roster can span more than one line. Keep each drop mark
    // beside its member and the limit beside the status.
    for (i, member) in details.members_with_status().enumerate() {
        let comma = if i + 1 == details.members.len() {
            ""
        } else {
            ","
        };
        let space = if i == 0 { "  " } else { " " };
        if below.width() + space.len() + measure_text_width(&member) + comma.len() > width {
            lines.push(below);
            below = Line::raw("  ");
        } else {
            below.push_span(space);
        }
        below.push_span(format!("{member}{comma}").fg(label()));
    }
    lines.push(below);
    ListItem::new(lines)
}

/// Not looked yet, or the look failed, and why.
fn unknown(seen: &Seen, frame: &mut Frame, area: Rect) {
    match &seen.rooms.unreadable {
        Some(why) => {
            let told = Paragraph::new(why.as_str()).wrap(Wrap { trim: false });
            frame.render_widget(told.fg(clay()), area);
        }
        None => say("looking…", frame, area),
    }
}

fn say(message: &str, frame: &mut Frame, area: Rect) {
    frame.render_widget(Paragraph::new(message).fg(label()), area);
}

fn waiting(seen: &Seen, frame: &mut Frame, area: Rect) {
    let Some(rows) = seen.rooms.rows.as_deref() else {
        return unknown(seen, frame, area);
    };
    let name = seen.rooms.request().0;
    let message = match rows.iter().find(|r| Some(r.name.as_str()) == name) {
        Some(room) => room
            .details
            .as_ref()
            .err()
            .map_or("looking…", String::as_str),
        None => "Room no longer available",
    };
    say(message, frame, area);
}

fn read(page: Page<'_>, first: Position, frame: &mut Frame, mut area: Rect) {
    for index in first.block..=page.log.entries.len() {
        let part = page.paragraph(index);
        let skip = if index == first.block { first.line } else { 0 };
        let lines = (part.line_count(area.width) - skip).min(area.height.into()) as u16;
        frame.render_widget(
            part.scroll((skip as u16, 0)),
            Rect {
                height: lines,
                ..area
            },
        );
        area.y += lines;
        area.height -= lines;
        if area.height == 0 {
            break;
        }
    }
}

impl Page<'_> {
    pub(super) fn lines(&self, block: usize) -> usize {
        self.paragraph(block).line_count(self.width).max(1)
    }

    fn paragraph(&self, block: usize) -> Paragraph<'static> {
        let mut lines = Vec::new();
        let text = if block == 0 {
            lines.push(
                Line::from(format!("Topic · {} min a turn", self.log.turn_limit))
                    .fg(hue(0))
                    .bold(),
            );
            &self.log.topic
        } else {
            let entry = &self.log.entries[block - 1];
            lines.push(heading(entry, self.now));
            &entry.text
        };
        for line in printable_text(text).replace('\t', "    ").lines() {
            markdown(&mut lines, line, self.width.into());
        }
        if block < self.log.entries.len() {
            lines.push(Line::default());
        }
        Paragraph::new(lines).wrap(Wrap { trim: false })
    }
}

fn heading(entry: &Entry, now: SystemTime) -> Line<'static> {
    let (kind, colour): (&str, Color) = match entry.kind {
        Kind::Dropped => ("dropped", clay()),
        Kind::Program => ("program", label()),
        Kind::Human => ("person", hue(3)),
        Kind::Summary => ("summary", moss()),
        Kind::Say => match entry.stance {
            Some(s) => (
                s.word(),
                match s {
                    Stance::Agree => moss(),
                    Stance::Amend => straw(),
                    Stance::Object => clay(),
                    Stance::Open => hue(0),
                },
            ),
            None => ("message", role(Role::Text)),
        },
    };
    Line::from(vec![
        format!("#{}  ", entry.id).fg(label()),
        printable(&entry.from).fg(role(Role::Bright)).bold(),
        format!("  {kind}").fg(colour).bold(),
        format!("  ·  {}", ago::last_message(Some(entry.at), now)).fg(label()),
    ])
}

/// Parse only balanced, same-line markers in already printable text.
fn inline(mut text: &str) -> Line<'static> {
    let mut line = Line::default();
    while !text.is_empty() {
        let marker = match (text.find("**"), text.find('`')) {
            (Some(a), Some(b)) if b < a => "`",
            (Some(_), _) => "**",
            (_, Some(_)) => "`",
            _ => {
                line.push_span(text.to_owned());
                break;
            }
        };
        let (before, rest) = text.split_once(marker).unwrap();
        line.push_span(before.to_owned());
        if let Some((inside, after)) = rest.split_once(marker).filter(|(s, _)| !s.is_empty()) {
            line.push_span(if marker == "**" {
                inside.to_owned().bold()
            } else {
                inside.to_owned().fg(hue(4)).italic()
            });
            text = after;
        } else {
            line.push_span(marker);
            text = rest;
        }
    }
    line
}

fn markdown(lines: &mut Vec<Line<'static>>, text: &str, width: usize) {
    if text.starts_with('#')
        && let Some(title) = text.trim_start_matches('#').strip_prefix(' ')
    {
        lines.push(inline(title).bold());
        return;
    }
    let indent = if text.starts_with("- ") || text.starts_with("* ") {
        2
    } else if let Some((n, _)) = text.split_once(". ")
        && !n.is_empty()
        && n.bytes().all(|b| b.is_ascii_digit())
    {
        n.len() + 2
    } else {
        0
    };
    let line = inline(text);
    if indent == 0 || indent >= width || line.width() <= width {
        lines.push(line);
        return;
    }

    // Wrap list items at spaces, keeping each grapheme's inline style.
    let glyphs: Vec<_> = line.styled_graphemes(Style::default()).collect();
    let mut row = Line::default();
    let mut used = 0;
    for word in glyphs.split_inclusive(|g| g.symbol == " ") {
        let length: usize = word
            .iter()
            .filter(|g| g.symbol != " ")
            .map(|g| measure_text_width(g.symbol))
            .sum();
        if used > indent && used + length > width {
            lines.push(row);
            row = Line::raw(" ".repeat(indent));
            used = indent;
        }
        for g in word {
            let cells = measure_text_width(g.symbol);
            if used + cells > width {
                if g.symbol == " " {
                    continue;
                }
                lines.push(row);
                row = Line::raw(" ".repeat(indent));
                used = indent;
            }
            row.push_span(Span::styled(g.symbol.to_owned(), g.style));
            used += cells;
        }
    }
    lines.push(row);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn room_topics_fit_whole_words_in_terminal_cells() {
        assert_eq!(fit_words("語 語 abc", 0), "");
        assert_eq!(fit_words("語 語 abc", 1), "…");
        assert_eq!(fit_words("語 語 abc", 5), "語…");
        assert_eq!(fit_words("語 語 abc", 6), "語 語…");
        assert_eq!(fit_words("語 語 abc", 9), "語 語 abc");
    }
}
