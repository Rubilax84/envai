//! The look envai starts in: quiet greys, the list beside the details.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Stylize};
use ratatui::text::{Line, Span};

use super::{Arrangement, Heading, Ornament, Skin, Zones, stacked};
use crate::ui::dashboard::paint::Paint;
use crate::ui::dashboard::screen::Screen;
use crate::ui::dashboard::tones::{Role, Tones};
use crate::ui::dashboard::{details, header, list};

pub(super) static SKIN: Skin = Skin {
    name: "classic",
    about: "quiet greys, the list beside the details",
    tones: TONES,
    ornament: &Plain,
    arrangement: &Beside,
};

const TONES: Tones = Tones {
    ground: (0x1a, 0x1d, 0x21),
    selected: (0x23, 0x27, 0x2c),
    text: (0xc5, 0xc8, 0xcc),
    bright: (0xec, 0xee, 0xf0),
    // Not darker: #6b7178 is 3.7 to 1.
    label: (0x8a, 0x90, 0x97),
    accent: (0xe5, 0xb0, 0x4a),
    low: (0xc5, 0xc8, 0xcc),
    amber: (0xe5, 0xb0, 0x4a),
    red: (0xf0, 0x71, 0x6b),
    green: (0x86, 0xc9, 0x8a),
    track: (0x6b, 0x72, 0x7a),
    // It paints no panel and no cap: its entries and keys stand on the ground.
    panel: (0x1a, 0x1d, 0x21),
    cap: (0xe5, 0xb0, 0x4a),
    on_cap: (0x1a, 0x1d, 0x21),
    // Main, work, Codex and Antigravity first, as the issue names them;
    // the rest in order of how far apart they stand.
    hues: [
        (0x6c, 0xb6, 0xff),
        (0xf0, 0xa3, 0x5e),
        (0x7f, 0xd1, 0xa0),
        (0xe3, 0x9b, 0xd4),
        (0x8f, 0xd3, 0xd9),
        (0xe5, 0x8f, 0x95),
        (0xd9, 0xc9, 0x7a),
        (0xa9, 0x9b, 0xf0),
    ],
    shade: (0x0d, 0x0f, 0x11),
};

/// Below this the list stands over the details instead of beside them.
const SIDE_BY_SIDE: u16 = 100;
const LIST_WIDTH: u16 = 30;
const HEADER: u16 = 3;

const RULE: &str = "─";
/// The full part of a gauge is heavy, the empty part light: the gauge reads
/// in a terminal with no colour too.
const FULL: &str = "━";
const EMPTY: &str = "─";

struct Plain;

impl Ornament for Plain {
    /// The words in capitals, a name too, and a rule to the right edge: the parts must read
    /// apart without colour, and a lowercase muted name looks like one more
    /// line of the part above it. The empty line under it sets the part's
    /// first line apart from its name.
    fn heading(&self, of: Heading, width: u16, paint: &Paint) -> Vec<Line<'static>> {
        let name = of.words().to_uppercase();
        let rest = usize::from(width).saturating_sub(name.chars().count() + 1);
        let mut spans = vec![Span::raw(name).fg(paint.role(Role::Text)).bold()];
        if rest > 0 {
            spans.push(Span::raw(" "));
            spans.push(Span::raw(RULE.repeat(rest)).fg(paint.role(Role::Track)));
        }
        vec![Line::from(spans), Line::raw("")]
    }

    fn cap(&self, key: &str, what: &str, paint: &Paint) -> Vec<Span<'static>> {
        vec![
            key.to_owned().fg(paint.role(Role::Bright)).bold(),
            format!(" {what}").fg(paint.label()),
        ]
    }

    fn gauge(&self, share: u8, width: usize, colour: Color, paint: &Paint) -> Line<'static> {
        let Some(room) = width.checked_sub(1) else {
            return Line::default();
        };
        let full = room * usize::from(share.min(100)) / 100;
        Line::from(vec![
            Span::raw(" "),
            FULL.repeat(full).fg(colour),
            EMPTY.repeat(room - full).fg(paint.role(Role::Track)),
        ])
    }

    fn bar(&self) -> &'static str {
        "▌"
    }

    fn pointer(&self) -> &'static str {
        "›"
    }
}

struct Beside;

impl Arrangement for Beside {
    fn zones(&self, area: Rect, message: u16, keys: u16) -> Zones {
        stacked::zones(area, HEADER, message, keys)
    }

    fn draw_header(&self, screen: &Screen, frame: &mut Frame, area: Rect) {
        let [_, area] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
        header::draw(screen, frame, area);
    }

    fn draw_body(&self, screen: &Screen, frame: &mut Frame, area: Rect) {
        if area.width < SIDE_BY_SIDE {
            return stacked::draw_body(screen, frame, area);
        }
        let parts = [Constraint::Length(LIST_WIDTH), Constraint::Min(0)];
        let [list, details] = Layout::horizontal(parts).areas(area);
        list::draw(
            screen,
            frame,
            list,
            list::lines_each(screen.rows, area.height),
        );
        details::draw(screen, frame, details);
    }

    fn page_dims_header(&self) -> bool {
        true
    }

    fn shows_details(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heading(name: &str, width: u16) -> String {
        Plain.heading(Heading::Title(name), width, &Paint::PLAIN)[0].to_string()
    }

    #[test]
    fn a_heading_is_followed_by_an_empty_line() {
        let lines = Plain.heading(Heading::Title("setup"), 10, &Paint::PLAIN);
        assert_eq!(lines[0].to_string(), "SETUP ────");
        assert_eq!((lines.len(), lines[1].width()), (2, 0));
    }

    #[test]
    fn a_heading_fills_the_width_with_a_rule_where_there_is_room_for_one() {
        assert_eq!(heading("limits", 12), "LIMITS ─────");
        assert_eq!(heading("limits", 7), "LIMITS");
        assert_eq!(heading("limits", 3), "LIMITS");
    }

    #[test]
    fn a_gauge_is_full_by_its_share_and_never_past_its_end() {
        let gauge = |share, width| {
            let line = Plain.gauge(share, width, Color::Red, &Paint::PLAIN);
            line.to_string()
        };
        assert_eq!(gauge(0, 11), " ──────────");
        assert_eq!(gauge(39, 11), " ━━━───────");
        assert_eq!(gauge(100, 11), " ━━━━━━━━━━");
        assert_eq!(gauge(150, 11), " ━━━━━━━━━━");
        assert_eq!((gauge(50, 1).as_str(), gauge(50, 0).as_str()), (" ", ""));
    }
}
