//! Thin bright lines on deep blue: the profiles as a network that begins at
//! the folder, a line from the selected one to its sessions, and under both
//! what the rooms decided. The rest of a profile is a page away.

mod header;
mod logo;
mod ornament;
mod panel;
mod profiles;
mod rooms;
mod sessions;
mod tree;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Stylize;

use super::room_said::newest_first;
use super::sessions_said::SessionsSaid;
use super::shapes::spot;
use super::{Arrangement, Skin, Zones, stacked};
use crate::ui::dashboard::details;
use crate::ui::dashboard::screen::Screen;
use crate::ui::dashboard::scrollbar;
use crate::ui::dashboard::tones::Tones;
use ornament::Lines;
use profiles::Profiles;

pub(super) static SKIN: Skin = Skin {
    name: "hologram",
    about: "thin light lines on deep blue, a network",
    tones: TONES,
    ornament: &Lines,
    arrangement: &Network,
};

const TONES: Tones = Tones {
    ground: (0x06, 0x20, 0x3a),
    // Not greener: in 256 colours it is then too light for the labels on it.
    selected: (0x0e, 0x2f, 0x66),
    text: (0x9f, 0xd4, 0xe6),
    bright: (0xd8, 0xfb, 0xff),
    label: (0x6e, 0xa9, 0xc4),
    accent: (0x4f, 0xe3, 0xf7),
    low: (0x4f, 0xe3, 0xf7),
    amber: (0xff, 0xc8, 0x61),
    red: (0xff, 0x6b, 0x74),
    green: (0x5f, 0xf0, 0xb0),
    // Not darker: a line is 3 to 1 on the selection too.
    track: (0x2a, 0x82, 0xaf),
    panel: (0x0a, 0x2c, 0x4c),
    cap: (0x0e, 0x2f, 0x66),
    on_cap: (0xd8, 0xfb, 0xff),
    hues: [
        (0x4f, 0xe3, 0xf7),
        (0xff, 0xb0, 0x66),
        (0x5f, 0xf0, 0xb0),
        (0xff, 0x9a, 0xd5),
        (0xb3, 0xb4, 0xff),
        (0xff, 0x9d, 0x85),
        (0xc8, 0xf0, 0x5f),
        (0x7f, 0xb8, 0xff),
    ],
    shade: (0x01, 0x08, 0x12),
};

/// Narrower than this, neither the logo nor two panels have room.
const LEAST_WIDTH: u16 = 100;
/// Lower than this, the header is one line.
const LOGO_FROM: u16 = 30;
/// Lower than this, no line is spent on air.
const AIR_FROM: u16 = 20;
/// Between the two panels.
const APART: u16 = 4;
/// The part of the width the profiles take, and the most of it.
const PROFILES_SHARE: (u16, u16) = (15, 32);
const PROFILES_WIDEST: u16 = 84;

struct Network;

impl Arrangement for Network {
    fn zones(&self, area: Rect, message: u16, keys: u16) -> Zones {
        let has_logo = area.width >= LEAST_WIDTH && area.height >= LOGO_FROM;
        let header = match (has_logo, area.height >= AIR_FROM) {
            (true, _) => logo::HEIGHT + 1,
            (false, true) => 2,
            (false, false) => 1,
        };
        stacked::zones(area, header, message, keys)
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
        if area.width < LEAST_WIDTH || area.height < profiles::LEAST_HEIGHT {
            return stacked::draw_body(screen, frame, area);
        }
        let sessions = screen.rows.current();
        let sessions = sessions.map(|profile| SessionsSaid::of(screen, profile));
        let of_sessions = sessions.as_ref().map_or(0, sessions::wanted);
        let wanted = profiles::wanted(screen.rows.count()).max(of_sessions);
        let rooms = screen.seen.rooms.rows.as_deref().unwrap_or_default();
        let (upper, lower) = shared_out(area, wanted, !rooms.is_empty());
        draw_upper(screen, sessions, frame, upper);
        if let Some(lower) = lower {
            rooms::draw(screen, &newest_first(rooms), frame, lower);
        }
    }

    fn page_dims_header(&self) -> bool {
        false
    }

    fn shows_details(&self) -> bool {
        false
    }
}

/// The panels over the rooms and the rooms, which have a place only where
/// there are any and the panels keep the least they need.
fn shared_out(area: Rect, wanted: u16, has_rooms: bool) -> (Rect, Option<Rect>) {
    let with_air = wanted.saturating_add(1 + rooms::HEIGHT) <= area.height;
    let (rooms, gap) = match has_rooms {
        true if with_air => (rooms::HEIGHT, 1),
        true if profiles::LEAST_HEIGHT + rooms::LOW <= area.height => (rooms::LOW, 0),
        _ => (0, 0),
    };
    let upper = Rect {
        height: wanted.min(area.height - rooms - gap),
        ..area
    };
    let lower = Rect {
        y: upper.bottom() + gap,
        height: rooms,
        ..area
    };
    (upper, (rooms > 0).then_some(lower))
}

fn draw_upper(screen: &Screen, sessions: Option<SessionsSaid>, frame: &mut Frame, area: Rect) {
    let (of, all) = PROFILES_SHARE;
    let width = (area.width * of / all).min(PROFILES_WIDEST);
    let parts = [Constraint::Length(width), Constraint::Min(0)];
    let [left, right] = Layout::horizontal(parts).spacing(APART).areas(area);
    let profiles = Profiles::fitting(screen, left.height);
    profiles.draw(frame, left);
    let joined = profiles.selected_row();
    let paint = &screen.look.paint;
    let end = match sessions {
        Some(said) => {
            sessions::draw(paint, &said, (profiles.first_row(), joined), frame, right);
            right.x + sessions::SPINE_AT
        }
        None => {
            panel::draw(paint, frame, right);
            details::draw(screen, frame, panel::inside(right));
            frame.render_widget("┥".fg(paint.accent()), spot(right, 0, joined));
            right.x
        }
    };
    // It goes through the bar of a list that is cut, but not over what the bar
    // says: where in the list one is.
    for x in left.right() - 1..end {
        let cell = spot(area, x - area.x, joined);
        if frame.buffer_mut()[(cell.x, cell.y)].symbol() != scrollbar::THUMB {
            frame.render_widget("━".fg(paint.accent()), cell);
        }
    }
}

#[cfg(test)]
mod tests;
