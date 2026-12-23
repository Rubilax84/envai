//! Quiet grey blue and much air: envai's pages as tabs in a line of words,
//! the profiles on a panel of their own at the left, and beside it all of the
//! selected one, open on the ground.

mod header;
mod limits;
mod ornament;
mod profiles;
mod sessions;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};

use super::{Arrangement, Skin, Zones, stacked};
use crate::ui::dashboard::details;
use crate::ui::dashboard::screen::Screen;
use crate::ui::dashboard::tones::Tones;
use ornament::Quiet;

pub(super) static SKIN: Skin = Skin {
    name: "panel",
    about: "calm grey blue, the profiles on a panel",
    tones: TONES,
    ornament: &Quiet,
    arrangement: &Beside,
};

const TONES: Tones = Tones {
    ground: (0x0f, 0x1f, 0x2a),
    selected: (0x1f, 0x3e, 0x51),
    text: (0xc3, 0xd0, 0xd8),
    bright: (0xf3, 0xf7, 0xf9),
    // Not darker: #86a0ae is 4.1 to 1 on the selection.
    label: (0x8d, 0xa8, 0xb7),
    accent: (0x6c, 0xb6, 0xff),
    low: (0xc3, 0xd0, 0xd8),
    amber: (0xe8, 0xb6, 0x4c),
    red: (0xff, 0x7d, 0x6e),
    green: (0x86, 0xd3, 0x9a),
    // Not darker: a gauge is 3 to 1 on the selection too.
    track: (0x5e, 0x8a, 0xa3),
    panel: (0x15, 0x2a, 0x38),
    cap: (0x1f, 0x3e, 0x51),
    on_cap: (0xf3, 0xf7, 0xf9),
    hues: [
        (0x6c, 0xb6, 0xff),
        (0xf0, 0xa3, 0x5e),
        (0x7f, 0xd1, 0xa0),
        (0xe3, 0x9b, 0xd4),
        (0x8f, 0xd3, 0xd9),
        (0xec, 0x8f, 0x95),
        (0xd9, 0xc9, 0x7a),
        (0xa9, 0x9c, 0xf0),
    ],
    shade: (0x05, 0x0b, 0x0f),
};

/// Narrower than this, a gauge beside the panel has no room for its words.
const LEAST_WIDTH: u16 = 100;
/// From this height on the header has a line of air on both sides, and from
/// the lower one only under it.
const AIRY_FROM: u16 = 30;
const AIR_FROM: u16 = 20;
/// Between the panel and the ground of the details, which keep air of their
/// own.
const APART: u16 = 2;
/// Wider, the ends of a line are too far from each other.
const DETAILS_WIDEST: u16 = 114;

struct Beside;

impl Arrangement for Beside {
    fn zones(&self, area: Rect, message: u16, keys: u16) -> Zones {
        let header = match area.height {
            AIRY_FROM.. if area.width >= LEAST_WIDTH => 3,
            AIR_FROM.. => 2,
            _ => 1,
        };
        stacked::zones(area, header, message, keys)
    }

    fn draw_header(&self, screen: &Screen, frame: &mut Frame, area: Rect) {
        let line = Rect {
            y: area.y + area.height / 3,
            height: area.height.min(1),
            ..area
        };
        header::draw(screen, frame, line);
    }

    fn draw_body(&self, screen: &Screen, frame: &mut Frame, area: Rect) {
        if screen.rows.count() == 0 {
            return details::draw(screen, frame, area);
        }
        if area.width < LEAST_WIDTH || area.height < profiles::LEAST_HEIGHT {
            return stacked::draw_body(screen, frame, area);
        }
        let parts = [
            Constraint::Length(profiles::WIDTH),
            Constraint::Max(DETAILS_WIDEST),
            Constraint::Fill(1),
        ];
        let [left, right, _] = Layout::horizontal(parts).areas(area);
        profiles::draw(screen, frame, left);
        let [_, right] =
            Layout::horizontal([Constraint::Length(APART), Constraint::Min(0)]).areas(right);
        details::draw(screen, frame, right);
    }

    fn page_dims_header(&self) -> bool {
        false
    }

    fn shows_details(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests;
