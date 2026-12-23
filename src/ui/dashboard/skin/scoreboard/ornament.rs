//! The small shapes: words and keys with nothing round them, gauges half a
//! line high, and a ground of its own under the keys.

use ratatui::style::Color;
use ratatui::text::{Line, Span};

use super::limits::InTheHue;
use crate::ui::dashboard::limit_rows::LimitRows;
use crate::ui::dashboard::paint::Paint;
use crate::ui::dashboard::skin::shapes::{bare_key, low_gauge, words_over_air};
use crate::ui::dashboard::skin::{Heading, Ornament};
use crate::ui::dashboard::tones::Role;

/// Before what is selected, and before a session in its profile's hue.
pub(super) const BAR: &str = "▌";

pub(super) struct Bare;

impl Ornament for Bare {
    fn heading(&self, of: Heading, _: u16, paint: &Paint) -> Vec<Line<'static>> {
        words_over_air(of, paint)
    }

    fn cap(&self, key: &str, what: &str, paint: &Paint) -> Vec<Span<'static>> {
        bare_key(key, what, paint)
    }

    fn gauge(&self, share: u8, width: usize, colour: Color, paint: &Paint) -> Line<'static> {
        low_gauge(share, width, colour, paint)
    }

    fn bar(&self) -> &'static str {
        BAR
    }

    fn pointer(&self) -> &'static str {
        BAR
    }

    fn limits(&self) -> &'static dyn LimitRows {
        &InTheHue
    }

    fn foot(&self) -> Role {
        Role::Panel
    }
}
