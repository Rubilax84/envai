//! How the dashboard looks, apart from what it says and does. A skin is its
//! colours, its small shapes and where the parts stand; it is built into
//! envai and read from no file. What the parts say, and what a key does, is
//! the same in all of them.
//!
//! A new skin is a file here with a `SKIN` in it, named below in two lines:
//! its `mod` and its place in `SKINS`. `contracts` then holds it to what
//! every skin owes.

mod classic;
#[cfg(test)]
mod contracts;
#[cfg(test)]
pub(super) mod drawn;
mod look;
#[cfg(test)]
mod ribbon;
mod stacked;

use std::fmt;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Color;
use ratatui::text::{Line, Span};

pub use look::Look;

use super::paint::Paint;
use super::screen::Screen;
use super::tones::Tones;

/// The skins there are to choose from; the first is the one envai starts in.
pub static SKINS: &[&Skin] = &[&classic::SKIN];

/// Known by its name: no two in a list share one.
pub struct Skin {
    /// One lowercase word, as it is typed after `envai skin`.
    pub name: &'static str,
    /// What it is like, in one short line.
    pub about: &'static str,
    pub(super) tones: Tones,
    pub(super) ornament: &'static dyn Ornament,
    pub(super) arrangement: &'static dyn Arrangement,
}

impl Skin {
    /// The one of this very name among them.
    pub fn named(skins: &[&'static Skin], name: &str) -> Option<&'static Skin> {
        skins.iter().copied().find(|skin| skin.name == name)
    }
}

impl PartialEq for Skin {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

impl Eq for Skin {}

impl fmt::Debug for Skin {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Skin({})", self.name)
    }
}

/// The small shapes the shared parts are drawn with. Each character of one
/// takes one cell, and says its part without colour too.
pub(super) trait Ornament: Sync {
    /// A part's heading with the air under it: as many lines for any name
    /// and width. The first is no wider than `width` where the name fits.
    fn heading(&self, name: &str, width: u16, paint: &Paint) -> Vec<Line<'static>>;

    /// How many lines a heading takes.
    fn heading_height(&self) -> u16 {
        self.heading("", 0, &Paint::PLAIN).len() as u16
    }

    /// A key and what it does.
    fn cap(&self, key: &str, what: &str, paint: &Paint) -> Vec<Span<'static>>;

    /// `share` percent of `width` cells, the full part in `colour`.
    fn gauge(&self, share: u8, width: usize, colour: Color, paint: &Paint) -> Line<'static>;

    /// What stands before the selected entry of a list.
    fn bar(&self) -> &'static str;
}

/// Where the parts stand: the whole of the frame but what stands over it.
pub(super) trait Arrangement: Sync {
    /// The frame cut into its zones, none over another. `message` and `keys`
    /// are the lines those two need at this width.
    fn zones(&self, area: Rect, message: u16, keys: u16) -> Zones;

    fn draw_header(&self, screen: &Screen, frame: &mut Frame, area: Rect);

    fn draw_body(&self, screen: &Screen, frame: &mut Frame, area: Rect);

    /// Whether the header fades while a page stands over the body.
    fn page_dims_header(&self) -> bool;

    /// How many lines the keys used less often may take on a screen so high.
    fn lines_of_more_keys(&self, height: u16) -> usize;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Zones {
    pub header: Rect,
    pub body: Rect,
    /// The message under the body.
    pub said: Rect,
    /// The keys.
    pub footer: Rect,
}
