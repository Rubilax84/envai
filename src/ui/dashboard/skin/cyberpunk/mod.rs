//! Yellow slabs with a slanted end on deep violet: the limits of all
//! profiles as one table over the whole width, under it the sessions of the
//! selected one and what the rooms decided. The rest of a profile is a page
//! away.

mod header;
mod logo;
mod ornament;
mod rooms;
mod sessions;
mod table;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};

use super::{Arrangement, Skin, Zones, stacked};
use crate::ui::dashboard::details;
use crate::ui::dashboard::screen::Screen;
use crate::ui::dashboard::tones::Tones;
use ornament::Slanted;
use table::Table;

pub(super) static SKIN: Skin = Skin {
    name: "cyberpunk",
    about: "yellow slabs on violet, all limits in a table",
    tones: TONES,
    ornament: &Slanted,
    arrangement: &Rails,
};

const TONES: Tones = Tones {
    ground: (0x0b, 0x0a, 0x24),
    selected: (0x24, 0x1f, 0x5e),
    text: (0xc3, 0xc8, 0xec),
    bright: (0xff, 0xff, 0xff),
    label: (0x8f, 0x93, 0xc9),
    accent: (0xfc, 0xee, 0x0a),
    low: (0x19, 0xe3, 0xff),
    amber: (0xfc, 0xee, 0x0a),
    red: (0xff, 0x4d, 0x6b),
    green: (0x2d, 0xff, 0xa0),
    // Not darker: the empty part of a gauge is 3 to 1 on the selection.
    track: (0x6f, 0x6a, 0xb8),
    panel: (0x15, 0x13, 0x39),
    cap: (0xfc, 0xee, 0x0a),
    on_cap: (0x0b, 0x0a, 0x24),
    hues: [
        (0x19, 0xe3, 0xff),
        (0xff, 0x9a, 0x2e),
        (0x2d, 0xff, 0xa0),
        (0xff, 0x3c, 0xac),
        (0xb4, 0x9c, 0xff),
        (0xff, 0x9d, 0x85),
        (0xc6, 0xff, 0x4a),
        (0x7f, 0xb4, 0xff),
    ],
    shade: (0x02, 0x02, 0x08),
};

/// Narrower than this, neither the logo nor the table has room.
const LEAST_WIDTH: u16 = 100;
/// Lower than this, the logo is one line.
const LOGO_FROM: u16 = 30;
/// Lower than this, no line is spent on air or on the rule over the keys.
const AIR_FROM: u16 = 20;
/// Under the table: a heading with its air, and the sessions.
const LOWER: u16 = 8;
/// The table with its headings and the lower part, at the least.
const LEAST_BODY: u16 = 15;
/// Between the two lower parts.
const APART: u16 = 4;
/// The part of the width the rooms take, and between what it is held.
const ROOMS_SHARE: (u16, u16) = (3, 8);
const ROOMS_WIDTH: (u16, u16) = (36, 64);

struct Rails;

impl Arrangement for Rails {
    fn zones(&self, area: Rect, message: u16, keys: u16) -> Zones {
        let has_air = area.height >= AIR_FROM;
        let has_logo = area.width >= LEAST_WIDTH && area.height >= LOGO_FROM;
        let header = match (has_logo, has_air) {
            (true, _) => logo::HEIGHT + 1,
            (false, true) => 2,
            (false, false) => 1,
        };
        stacked::zones(area, header, message, keys + u16::from(has_air)).with_rule(keys)
    }

    fn draw_header(&self, screen: &Screen, frame: &mut Frame, area: Rect) {
        match area.height < logo::HEIGHT {
            true => header::draw_line(screen, frame, area),
            false => header::draw_logo(screen, frame, area),
        }
    }

    fn draw_body(&self, screen: &Screen, frame: &mut Frame, area: Rect) {
        if screen.rows.count() == 0 {
            return details::draw(screen, frame, area);
        }
        if area.width < LEAST_WIDTH || area.height < LEAST_BODY {
            return stacked::draw_body(screen, frame, area);
        }
        let table = Table::fitting(screen, area.width, area.height - LOWER - 1);
        let is_tall = table.height() + LOWER + 2 <= area.height;
        let parts = [Constraint::Length(table.height()), Constraint::Min(0)];
        let parts = Layout::vertical(parts).spacing(1 + u16::from(is_tall));
        let [upper, lower] = parts.areas(area);
        table.draw(frame, upper);
        draw_lower(screen, frame, lower);
    }

    fn page_dims_header(&self) -> bool {
        false
    }

    fn shows_details(&self) -> bool {
        false
    }
}

/// The rooms have a place only where there are any.
fn draw_lower(screen: &Screen, frame: &mut Frame, area: Rect) {
    let rooms = screen.seen.rooms.rows.as_deref().unwrap_or_default();
    if rooms.is_empty() {
        return sessions::draw(screen, frame, area);
    }
    let (of, all) = ROOMS_SHARE;
    let width = (area.width * of / all).clamp(ROOMS_WIDTH.0, ROOMS_WIDTH.1);
    let parts = [Constraint::Min(0), Constraint::Length(width)];
    let [left, right] = Layout::horizontal(parts).spacing(APART).areas(area);
    sessions::draw(screen, frame, left);
    rooms::draw(screen, rooms, frame, right);
}

#[cfg(test)]
mod tests;
