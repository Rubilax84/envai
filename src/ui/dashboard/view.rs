use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, BorderType, List, ListItem, ListState, Paragraph, Wrap};

use super::{Dashboard, Mode};
use crate::core::fsutil::tilde;
use crate::ui::report;
use crate::ui::theme::{CLAY, MOSS, STRAW};

/// Below this the list stands above the details instead of beside them.
const SIDE_BY_SIDE: u16 = 80;
const LIST_WIDTH: u16 = 34;

impl Dashboard {
    pub fn draw(&self, frame: &mut Frame) {
        let [header, body, footer] = Layout::vertical([
            Constraint::Length(2),
            Constraint::Min(6),
            Constraint::Length(3),
        ])
        .areas(frame.area());
        self.draw_header(frame, header);
        match self.folders.is_empty() {
            true => draw_empty(frame, body),
            false => self.draw_body(frame, body),
        }
        self.draw_footer(frame, footer);
    }

    fn draw_header(&self, frame: &mut Frame, area: Rect) {
        let count = match self.folders.len() {
            1 => "1 folder".into(),
            n => format!("{n} folders"),
        };
        let title = Line::from(vec![
            " ◡ ".fg(straw()).bold(),
            "claude-nest".bold(),
            format!("  {count}").dim(),
        ]);
        frame.render_widget(Paragraph::new(title), area);
    }

    fn draw_body(&self, frame: &mut Frame, area: Rect) {
        let wide = area.width >= SIDE_BY_SIDE;
        let (direction, first) = match wide {
            true => (Direction::Horizontal, Constraint::Length(LIST_WIDTH)),
            false => (
                Direction::Vertical,
                Constraint::Length(self.folders.len().min(6) as u16 + 2),
            ),
        };
        let [list, details] = Layout::new(direction, [first, Constraint::Min(8)]).areas(area);
        self.draw_list(frame, list);
        self.draw_details(frame, details);
    }

    fn draw_list(&self, frame: &mut Frame, area: Rect) {
        let items = self.folders.iter().map(|folder| {
            let name = folder
                .root
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let dot = match &folder.account {
                Some(account) if account.logged_in => "● ".fg(moss()),
                Some(_) => "○ ".fg(clay()),
                None => "◌ ".dim(),
            };
            let parent = folder
                .root
                .parent()
                .map_or(String::new(), |dir| tilde(dir, &self.home));
            ListItem::new(Line::from(vec![
                dot,
                Span::raw(name),
                format!("  {parent}").dim(),
            ]))
        });
        let list = List::new(items)
            .block(panel(" Folders "))
            .highlight_symbol("▌")
            .highlight_style(Style::new().fg(straw()).add_modifier(Modifier::BOLD));
        let mut state = ListState::default().with_selected(Some(self.selected));
        frame.render_stateful_widget(list, area, &mut state);
    }

    fn draw_details(&self, frame: &mut Frame, area: Rect) {
        let Some(folder) = self.current() else { return };
        let mut lines = vec![Line::raw("")];
        for (label, value) in report::facts(&folder.record, folder.account.as_ref(), &self.home) {
            let value = match (label, &folder.account) {
                ("Account", Some(account)) if account.logged_in => value.fg(moss()),
                ("Account", Some(_)) => value.fg(clay()),
                ("Account", None) => value.dim(),
                _ => Span::raw(value),
            };
            lines.push(Line::from(vec![format!(" {label:<10}").dim(), value]));
        }
        let title = format!(" {} ", tilde(&folder.root, &self.home));
        let details = Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(panel(&title));
        frame.render_widget(details, area);
    }

    fn draw_footer(&self, frame: &mut Frame, area: Rect) {
        let line = match (&self.mode, &self.message) {
            (Mode::EditBase(text), _) => Line::from(vec![
                " Base folder: ".fg(straw()),
                Span::raw(text.clone()),
                "▏".fg(straw()),
                "  enter save  esc cancel  empty for none".dim(),
            ]),
            (Mode::ConfirmRemove, _) => Line::from(vec![
                " Sign out and move this folder's Claude to the Trash? ".fg(clay()),
                "y".bold(),
                " yes  any other key cancels".dim(),
            ]),
            (Mode::Browse, Some(Ok(message))) => Line::from(format!(" {message}").fg(moss())),
            (Mode::Browse, Some(Err(message))) => Line::from(format!(" {message}").fg(clay())),
            (Mode::Browse, None) => return frame.render_widget(self.keys(area.width), area),
        };
        frame.render_widget(Paragraph::new(line).wrap(Wrap { trim: false }), area);
    }

    /// A key and its word stay together when the line is too narrow.
    fn keys(&self, width: u16) -> Text<'static> {
        let sign = match self.current().and_then(|folder| folder.account.as_ref()) {
            Some(account) if account.logged_in => "sign out",
            _ => "sign in",
        };
        let on_folder = [
            ("enter", "open"),
            ("l", sign),
            ("b", "base"),
            ("c", "confine"),
            ("u", "update"),
            ("d", "doctor"),
            ("x", "remove"),
        ];
        let always = [("n", "nest here"), ("q", "quit")];
        let shown = on_folder
            .iter()
            .filter(|_| !self.folders.is_empty())
            .chain(&always);
        let mut lines = vec![Line::default()];
        for (key, what) in shown {
            let pair = [format!(" {key}").bold(), format!(" {what} ").dim()];
            let needed = pair.iter().map(Span::width).sum::<usize>();
            let line = lines.last().map_or(0, Line::width);
            if line > 0 && line + needed > width as usize {
                lines.push(Line::default());
            }
            if let Some(line) = lines.last_mut() {
                line.extend(pair);
            }
        }
        Text::from(lines)
    }
}

fn draw_empty(frame: &mut Frame, area: Rect) {
    let text = vec![
        Line::raw(""),
        Line::from(" No folders yet.".bold()),
        Line::from(" Press n to install Claude into the folder you are in.".dim()),
    ];
    frame.render_widget(Paragraph::new(text).block(panel(" Folders ")), area);
}

fn panel(title: &str) -> Block<'static> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().dim())
        .title(Line::from(title.to_owned()).bold())
}

/// `NO_COLOR` is the terminal owner's wish, and the marks read without it.
fn tint(code: u8) -> Color {
    if std::env::var_os("NO_COLOR").is_some_and(|value| !value.is_empty()) {
        Color::Reset
    } else {
        Color::Indexed(code)
    }
}

fn straw() -> Color {
    tint(STRAW)
}

fn moss() -> Color {
    tint(MOSS)
}

fn clay() -> Color {
    tint(CLAY)
}
