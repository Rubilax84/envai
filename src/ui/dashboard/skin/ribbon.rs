//! A skin of another shape, for the tests alone: the profiles in a row above
//! the details, a tall header, wide keys. It proves that the parts take their
//! shapes and their places from the skin, and nothing from `classic`.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, Paragraph};

use super::{Arrangement, Heading, Ornament, Skin, Zones, stacked};
use crate::ui::dashboard::paint::Paint;
use crate::ui::dashboard::screen::Screen;
use crate::ui::dashboard::tones::{Role, Tones};
use crate::ui::dashboard::{details, header, list};

pub(super) static SKIN: Skin = Skin {
    name: "ribbon",
    about: "the profiles in a row above the details",
    tones: Tones {
        ground: (0x08, 0x10, 0x1c),
        selected: (0x16, 0x26, 0x3a),
        text: (0xd0, 0xe4, 0xf0),
        bright: (0xff, 0xff, 0xff),
        label: (0x92, 0xb0, 0xc4),
        accent: (0x4c, 0xe0, 0xe0),
        low: (0x5c, 0xd8, 0x9c),
        amber: (0xff, 0xc8, 0x40),
        red: (0xff, 0x80, 0x90),
        green: (0x70, 0xe0, 0x80),
        track: (0x68, 0x80, 0x98),
        panel: (0x0e, 0x1a, 0x2a),
        cap: (0x4c, 0xe0, 0xe0),
        on_cap: (0x08, 0x10, 0x1c),
        hues: [
            (0x60, 0xd0, 0xff),
            (0xff, 0xb0, 0x60),
            (0x80, 0xf0, 0xa0),
            (0xff, 0x9c, 0xe0),
            (0x90, 0xe8, 0xf0),
            (0xff, 0x9c, 0xa0),
            (0xf0, 0xe0, 0x70),
            (0xc0, 0xb0, 0xff),
        ],
        shade: (0x02, 0x04, 0x08),
    },
    ornament: &Wide,
    arrangement: &Row,
};

const LEAST_WIDTH: u16 = 100;
const LEAST_HEIGHT: u16 = 28;
const HEADER: u16 = 5;
const HEADER_WHEN_SMALL: u16 = 1;
const CARD: u16 = 32;
const CARD_LINES: u16 = 2;

struct Wide;

impl Ornament for Wide {
    fn heading(&self, of: Heading, _: u16, paint: &Paint) -> Vec<Line<'static>> {
        vec![Line::from(
            format!("◆ {}", of.words()).fg(paint.accent()).bold(),
        )]
    }

    fn cap(&self, key: &str, what: &str, paint: &Paint) -> Vec<Span<'static>> {
        let (bright, ground) = (paint.role(Role::Bright), paint.role(Role::Selected));
        let cap = match ground {
            Color::Reset => format!("[ {key} ]"),
            _ => format!("  {key}  "),
        };
        let cap = Span::styled(cap, Style::new().fg(bright).bg(ground));
        vec![cap, format!(" {what}").fg(paint.label())]
    }

    fn gauge(&self, share: u8, width: usize, colour: Color, paint: &Paint) -> Line<'static> {
        let full = (width * usize::from(share.min(100))).div_ceil(100);
        Line::from(vec![
            "▰".repeat(full).fg(colour),
            "▱".repeat(width - full).fg(paint.role(Role::Track)),
        ])
    }

    fn bar(&self) -> &'static str {
        "█▌"
    }

    fn pointer(&self) -> &'static str {
        "▸"
    }

    fn rule(&self, width: u16, paint: &Paint) -> Line<'static> {
        Line::from("═".repeat(width.into()).fg(paint.accent()))
    }
}

struct Row;

impl Arrangement for Row {
    fn zones(&self, area: Rect, message: u16, keys: u16) -> Zones {
        let is_small = area.width < LEAST_WIDTH || area.height < LEAST_HEIGHT;
        let header = if is_small { HEADER_WHEN_SMALL } else { HEADER };
        stacked::zones(area, header, message, keys + 1).with_rule(keys)
    }

    fn draw_header(&self, screen: &Screen, frame: &mut Frame, area: Rect) {
        if area.height < HEADER {
            return header::draw(screen, frame, area);
        }
        let place = header::place(screen, area.width.into());
        let lines = [Line::raw(""), header::news(screen), Line::raw(""), place];
        frame.render_widget(Paragraph::new(Text::from_iter(lines)), area);
    }

    /// One row that goes on past the edge: it moves until the selected one
    /// stands in it.
    fn draw_body(&self, screen: &Screen, frame: &mut Frame, area: Rect) {
        if area.width < LEAST_WIDTH {
            return stacked::draw_body(screen, frame, area);
        }
        let parts = [Constraint::Length(CARD_LINES), Constraint::Min(0)];
        let [row, details] = Layout::vertical(parts).spacing(1).areas(area);
        let fit = usize::from(area.width / CARD);
        let selected = screen.rows.selected;
        let first = (selected + 1).saturating_sub(fit);
        let cards = list::entries(screen, CARD.into(), CARD_LINES);
        for (n, card) in cards.into_iter().enumerate().skip(first).take(fit) {
            let x = row.x + CARD * (n - first) as u16;
            let place = Rect {
                x,
                width: CARD,
                ..row
            };
            let ground = match n == selected {
                true => Role::Selected,
                false => Role::Ground,
            };
            let ground = Style::new().bg(screen.look.paint.role(ground));
            frame.render_widget(Block::new().style(ground), place);
            frame.render_widget(Paragraph::new(card), place);
        }
        details::draw(screen, frame, details);
    }

    fn page_dims_header(&self) -> bool {
        false
    }

    fn shows_details(&self) -> bool {
        true
    }
}
