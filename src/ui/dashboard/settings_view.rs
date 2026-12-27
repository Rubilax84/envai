//! The settings as they are drawn: a heading over envai's own and over the
//! profile's, and for each setting its name, its value and what it does. What
//! is open over the page is drawn over it as over the main screen.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Stylize};
use ratatui::text::{Line, Span};

use super::facts::in_rows;
use super::next::Facts;
use super::panel::{Panel, bar};
use super::screen::Screen;
use super::settings::{Section, Setting};
use super::skin::Heading;
use super::tones::Role;
use super::{Mode, Settings, dialog, shade};
use crate::core::text::printable;

/// Wide enough for the longest help beside its value.
const WIDTH: u16 = 128;
const NAME: usize = 20;
const VALUE: usize = 26;
/// Between the columns.
const APART: usize = 2;
/// The least that is left for the help beside them; with less it goes under.
const HELP: usize = 48;

/// A line of the list that a key stands on, or the heading over some.
enum Row {
    Heading(Section),
    Setting(Setting),
}

pub(super) fn draw(open: &Settings, screen: &Screen, frame: &mut Frame, body: Rect) {
    // One chooses a skin by the main screen, not by this page.
    let is_seen = !matches!(open.over.as_deref(), Some(Mode::Skins(_)));
    let page = is_seen.then(|| draw_page(open, screen, frame, body));
    let Some(over) = &open.over else {
        return;
    };
    if let Some(page) = page {
        shade::behind(frame.buffer_mut(), page, &screen.look.paint);
    }
    let over = Screen {
        mode: over,
        ..*screen
    };
    dialog::draw(&over, frame, body);
}

/// Where the page stands.
fn draw_page(open: &Settings, screen: &Screen, frame: &mut Frame, body: Rect) -> Rect {
    let facts = Facts::shown_on(screen);
    let (settings, at) = open.rows(&facts);
    let mut rows = Vec::new();
    let mut selected = 0;
    let mut section = None;
    for (n, setting) in settings.into_iter().enumerate() {
        if section != Some(setting.section()) {
            rows.push(Row::Heading(setting.section()));
            section = Some(setting.section());
        }
        if n == at {
            selected = rows.len();
        }
        rows.push(Row::Setting(setting));
    }
    let accent = screen.look.paint.role(Role::Accent);
    let panel = Panel {
        title: " Settings ".into(),
        colour: accent,
        paint: &screen.look.paint,
        width: WIDTH,
        head: Vec::new(),
        keeps: 0,
        rows: rows.len(),
        selected,
    };
    panel.draw(frame, body, |n, width| match &rows[n] {
        Row::Heading(section) => heading(*section, n > 0, screen, width),
        Row::Setting(setting) => {
            let row = Written {
                name: setting.name(),
                value: printable(&setting.value(&facts)),
                help: setting.help(),
            };
            let colour = match setting.section() {
                Section::Envai => accent,
                Section::Profile => screen.colour(),
            };
            row.lines((n == selected).then_some(colour), screen, width)
        }
    })
}

/// The skin's own heading, parted from what stands over it.
fn heading(section: Section, parted: bool, screen: &Screen, width: usize) -> Vec<Line<'static>> {
    let look = screen.look;
    let name = match section {
        Section::Envai => "envai",
        Section::Profile => screen.rows.current().map_or("", |profile| &profile.name),
    };
    let width = u16::try_from(width).unwrap_or(u16::MAX);
    let heading = look
        .skin
        .ornament
        .heading(Heading::Name(name), width, &look.paint);
    let air = parted.then(|| Line::raw(""));
    air.into_iter().chain(heading).collect()
}

struct Written {
    name: &'static str,
    value: String,
    help: &'static str,
}

impl Written {
    /// In three columns where there is room for them, else what it does goes
    /// under the rest. `selected` is the colour of the bar.
    fn lines(&self, selected: Option<Color>, screen: &Screen, width: usize) -> Vec<Line<'static>> {
        let paint = &screen.look.paint;
        let mark = || {
            let bar = bar(
                selected.is_some(),
                selected.unwrap_or_default(),
                screen.look,
            );
            vec![bar, Span::raw(" ")]
        };
        let edge: usize = mark().iter().map(Span::width).sum();
        // The scroll bar takes the last cell.
        let room = width.saturating_sub(edge + 1);
        let name = format!("{:<NAME$}", self.name);
        let name = match selected {
            Some(_) => name.fg(paint.role(Role::Bright)).bold(),
            None => name.into(),
        };
        let beside = room.saturating_sub(NAME + VALUE + 2 * APART);
        let gap = || Span::raw(" ".repeat(APART));
        let line = |spans: Vec<Span<'static>>| Line::from([mark(), spans].concat());
        if beside < HELP {
            let value = cut(&self.value, room.saturating_sub(NAME + APART));
            let help = in_rows(self.help, room.saturating_sub(APART));
            let help = help
                .into_iter()
                .map(|row| line(vec![gap(), row.fg(paint.label())]));
            let first = line(vec![name, gap(), value.into()]);
            return std::iter::once(first).chain(help).collect();
        }
        let value = format!("{:<VALUE$}", cut(&self.value, VALUE));
        let mut help = in_rows(self.help, beside).into_iter();
        let first = help.next().unwrap_or_default().fg(paint.label());
        let first = line(vec![name, gap(), value.into(), gap(), first]);
        let under = " ".repeat(NAME + VALUE + 2 * APART);
        let rest = help.map(|row| line(vec![under.clone().into(), row.fg(paint.label())]));
        std::iter::once(first).chain(rest).collect()
    }
}

fn cut(text: &str, width: usize) -> String {
    console::truncate_str(text, width, "…").into_owned()
}
