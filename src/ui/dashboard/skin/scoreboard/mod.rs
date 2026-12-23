//! Plum dark and one card to a profile, its tightest limit in digits that
//! read from across the room; under the cards what all of them work on, and
//! what the rooms decided.

mod cards;
mod header;
mod limits;
mod ornament;
mod rooms;
mod windows;
mod work;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};

use super::{Arrangement, Skin, Zones, stacked};
use crate::ui::dashboard::details;
use crate::ui::dashboard::screen::Screen;
use crate::ui::dashboard::tones::Tones;
use ornament::Bare;

pub(super) static SKIN: Skin = Skin {
    name: "scoreboard",
    about: "a card a profile, its limit in large digits",
    tones: TONES,
    ornament: &Bare,
    arrangement: &Cards,
};

const TONES: Tones = Tones {
    ground: (0x24, 0x1d, 0x33),
    // Not lighter: red is 4.5 to 1 on it, and has to stay red in 256 colours.
    selected: (0x3c, 0x32, 0x4e),
    text: (0xd3, 0xcb, 0xe0),
    bright: (0xfb, 0xf8, 0xff),
    // Not darker: it is read on the selection too.
    label: (0xa6, 0x9a, 0xbb),
    accent: (0x7c, 0xc0, 0xff),
    low: (0xd3, 0xcb, 0xe0),
    amber: (0xf2, 0xc1, 0x4e),
    red: (0xff, 0x7d, 0x7d),
    green: (0x8b, 0xdc, 0x9f),
    // Not darker: a gauge is 3 to 1 on the selection too.
    track: (0x83, 0x7c, 0x95),
    panel: (0x2f, 0x27, 0x42),
    cap: (0x3c, 0x32, 0x4e),
    on_cap: (0xfb, 0xf8, 0xff),
    hues: [
        (0x7c, 0xc0, 0xff),
        (0xff, 0xb2, 0x6b),
        (0x86, 0xdf, 0xae),
        (0xf0, 0xa5, 0xdf),
        (0x7f, 0xdb, 0xe0),
        (0xff, 0x9a, 0x9a),
        (0xe2, 0xd2, 0x7c),
        (0xb9, 0xa8, 0xff),
    ],
    shade: (0x0d, 0x0a, 0x14),
};

/// Free at both sides of the frame.
const EDGE: u16 = 2;
/// Between two cards, and between the two lower parts.
const APART: u16 = 4;
/// Two cards have room in it, and under them both lists.
const LEAST_WIDTH: u16 = 80;
/// From this height on the header and the keys have air on both sides.
const AIRY_FROM: u16 = 30;
/// The line that counts the cards out of sight.
const COUNTED: u16 = 1;
/// Of the lower part: a heading with its air and three lines.
const LEAST_LOWER: u16 = 5;
const LEAST_BODY: u16 = cards::HEIGHT + COUNTED + LEAST_LOWER;
/// From this height on a line of air stands over the lower part.
const AIR_FROM: u16 = LEAST_BODY + 2;
/// The rooms' part of the width: 28 cells at the least width, 64 at the widest.
const ROOMS_SHARE: (u16, u16) = (3, 8);
/// As wide as four of the widest cards: wider, the ends of a line are too far
/// from each other.
const LOWER_WIDEST: u16 = 4 * cards::WIDEST + 3 * APART;

fn is_airy(area: Rect) -> bool {
    area.width >= LEAST_WIDTH && area.height >= AIRY_FROM
}

struct Cards;

impl Arrangement for Cards {
    /// The free line under the keys belongs to none of the zones.
    fn zones(&self, area: Rect, message: u16, keys: u16) -> Zones {
        if !is_airy(area) {
            return stacked::zones(area, 1, message, keys);
        }
        let above = Rect {
            height: area.height - 1,
            ..area
        };
        stacked::zones(above, header::HEIGHT, message, keys + 1).with_rule(keys)
    }

    fn draw_header(&self, screen: &Screen, frame: &mut Frame, area: Rect) {
        header::draw(screen, frame, area);
    }

    fn draw_body(&self, screen: &Screen, frame: &mut Frame, area: Rect) {
        if screen.rows.count() == 0 {
            return details::draw(screen, frame, area);
        }
        if area.width < LEAST_WIDTH || area.height < LEAST_BODY {
            return stacked::draw_body(screen, frame, area);
        }
        let area = within_edges(area);
        cards::draw(screen, frame, area);
        let air = u16::from(area.height >= AIR_FROM);
        let parts = [
            Constraint::Length(cards::HEIGHT + COUNTED + air),
            Constraint::Min(0),
        ];
        let [_, lower] = Layout::vertical(parts).areas(area);
        let width = lower.width.min(LOWER_WIDEST);
        draw_lower(screen, frame, Rect { width, ..lower });
    }

    fn page_dims_header(&self) -> bool {
        true
    }

    fn shows_details(&self) -> bool {
        false
    }
}

fn within_edges(area: Rect) -> Rect {
    area.inner(ratatui::layout::Margin::new(EDGE, 0))
}

/// The rooms have a place only where there are any.
fn draw_lower(screen: &Screen, frame: &mut Frame, area: Rect) {
    let rooms = screen.seen.rooms.rows.as_deref().unwrap_or_default();
    if rooms.is_empty() {
        return work::draw(screen, frame, area);
    }
    let (of, all) = ROOMS_SHARE;
    let parts = [
        Constraint::Min(0),
        Constraint::Length(area.width * of / all),
    ];
    let [left, right] = Layout::horizontal(parts).spacing(APART).areas(area);
    work::draw(screen, frame, left);
    rooms::draw(screen, rooms, frame, right);
}

#[cfg(test)]
mod tests;
