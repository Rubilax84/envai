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
use super::paint::Paint;
use super::rooms::{Item, Page, Position, RoomsView};
use super::tones::Role;
use super::view::clear;
use crate::core::room::entry::{Entry, Kind, Stance};
use crate::core::room::list::RoomSummary;
use crate::core::text::{printable, printable_text};
use crate::ui::ago;

impl RoomsView {
    pub(super) fn draw(&self, seen: &Seen, paint: &Paint, frame: &mut Frame, body: Rect) {
        let block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(paint.hue(0)))
            .padding(Padding::horizontal(1));
        let area = block.inner(body);
        clear(frame, body, paint);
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
            return read(page, first, paint, frame, area);
        }
        if self.reading() {
            return waiting(seen, paint, frame, area);
        }
        let (items, selected) = self.items(seen);
        if items.is_empty() {
            return match seen.rooms.rows {
                None => unknown(seen, paint, frame, area),
                Some(_) => say("No rooms yet", paint, frame, area),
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
                rows.push(ListItem::new(Line::from(g.label()).fg(paint.hue(0)).bold()));
            }
            if i == selected {
                at = rows.len()
            }
            let pointer = if i == selected {
                "› ".fg(paint.accent()).bold()
            } else {
                "  ".into()
            };
            rows.push(match item {
                Item::Fold(g, count, expanded) => {
                    let arrow = if *expanded { "▾" } else { "▸" };
                    ListItem::new(Line::from(vec![
                        pointer,
                        format!("{arrow} {} ({count})", g.label())
                            .fg(paint.hue(0))
                            .bold(),
                    ]))
                }
                Item::Room(_, room) => row(pointer, room, seen.now, area.width, paint),
            });
        }
        let list =
            List::new(rows).highlight_style(Style::new().bg(paint.role(Role::Selected)).bold());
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
    paint: &Paint,
) -> ListItem<'static> {
    let name = room.name.clone().fg(paint.role(Role::Bright)).bold();
    let details = match &room.details {
        Err(error) => {
            return ListItem::new(Line::from(vec![pointer, name, format!("  {error}").into()]))
                .fg(paint.label())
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
    head.push_span(last.fg(paint.label()));
    let mut below = Line::from(format!("  {}", details.status()));
    below.push_span(format!(" · {} min a turn", details.turn_limit).fg(paint.label()));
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
        below.push_span(format!("{member}{comma}").fg(paint.label()));
    }
    lines.push(below);
    ListItem::new(lines)
}

/// Not looked yet, or the look failed, and why.
fn unknown(seen: &Seen, paint: &Paint, frame: &mut Frame, area: Rect) {
    match &seen.rooms.unreadable {
        Some(why) => {
            let told = Paragraph::new(why.as_str()).wrap(Wrap { trim: false });
            frame.render_widget(told.fg(paint.clay()), area);
        }
        None => say("looking…", paint, frame, area),
    }
}

fn say(message: &str, paint: &Paint, frame: &mut Frame, area: Rect) {
    frame.render_widget(Paragraph::new(message).fg(paint.label()), area);
}

fn waiting(seen: &Seen, paint: &Paint, frame: &mut Frame, area: Rect) {
    let Some(rows) = seen.rooms.rows.as_deref() else {
        return unknown(seen, paint, frame, area);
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
    say(message, paint, frame, area);
}

fn read(page: Page<'_>, first: Position, paint: &Paint, frame: &mut Frame, mut area: Rect) {
    for index in first.block..=page.log.entries.len() {
        let part = page.paragraph(index, paint);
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
    /// How many it takes, whatever they are painted in.
    pub(super) fn lines(&self, block: usize) -> usize {
        self.paragraph(block, &Paint::PLAIN)
            .line_count(self.width)
            .max(1)
    }

    fn paragraph(&self, block: usize, paint: &Paint) -> Paragraph<'static> {
        let mut lines = Vec::new();
        let text = if block == 0 {
            lines.push(
                Line::from(format!("Topic · {} min a turn", self.log.turn_limit))
                    .fg(paint.hue(0))
                    .bold(),
            );
            &self.log.topic
        } else {
            let entry = &self.log.entries[block - 1];
            lines.push(heading(entry, self.now, paint));
            &entry.text
        };
        for line in printable_text(text).replace('\t', "    ").lines() {
            markdown(&mut lines, line, self.width.into(), paint);
        }
        if block < self.log.entries.len() {
            lines.push(Line::default());
        }
        Paragraph::new(lines).wrap(Wrap { trim: false })
    }
}

fn heading(entry: &Entry, now: SystemTime, paint: &Paint) -> Line<'static> {
    let (kind, colour): (&str, Color) = match entry.kind {
        Kind::Dropped => ("dropped", paint.clay()),
        Kind::Program => ("program", paint.label()),
        Kind::Human => ("person", paint.hue(3)),
        Kind::Summary => ("summary", paint.moss()),
        Kind::Say => match entry.stance {
            Some(s) => (
                s.word(),
                match s {
                    Stance::Agree => paint.moss(),
                    Stance::Amend => paint.straw(),
                    Stance::Object => paint.clay(),
                    Stance::Open => paint.hue(0),
                },
            ),
            None => ("message", paint.role(Role::Text)),
        },
    };
    Line::from(vec![
        format!("#{}  ", entry.id).fg(paint.label()),
        printable(&entry.from).fg(paint.role(Role::Bright)).bold(),
        format!("  {kind}").fg(colour).bold(),
        format!("  ·  {}", ago::last_message(Some(entry.at), now)).fg(paint.label()),
    ])
}

/// Parse only balanced, same-line markers in already printable text.
fn inline(mut text: &str, paint: &Paint) -> Line<'static> {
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
                inside.to_owned().fg(paint.hue(4)).italic()
            });
            text = after;
        } else {
            line.push_span(marker);
            text = rest;
        }
    }
    line
}

fn markdown(lines: &mut Vec<Line<'static>>, text: &str, width: usize, paint: &Paint) {
    if text.starts_with('#')
        && let Some(title) = text.trim_start_matches('#').strip_prefix(' ')
    {
        lines.push(inline(title, paint).bold());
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
    let line = inline(text, paint);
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
