//! How the dashboard looks, apart from what it says and does. A skin is its
//! colours, its small shapes and where the parts stand; it is built into
//! envai and read from no file. What the parts say, and what a key does, is
//! the same in all of them.
//!
//! A new skin is a file here with a `SKIN` in it, named below in two lines:
//! its `mod` and its place in `SKINS`. `contracts` then holds it to what
//! every skin owes.

mod calm;
mod classic;
#[cfg(test)]
mod contracts;
mod cyberpunk;
mod digits;
#[cfg(test)]
pub(super) mod drawn;
mod hologram;
mod in_sight;
mod look;
#[cfg(test)]
mod ribbon;
mod room_said;
mod scoreboard;
mod sessions_said;
mod shapes;
mod stacked;

use std::fmt;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Stylize};
use ratatui::text::{Line, Span};

pub use look::Look;

use super::limit_rows::{InALine, LimitRows};
use super::paint::Paint;
use super::screen::Screen;
use super::sessions_view::{InColumns, SessionRows};
use super::tones::{Role, Tones};

/// The skins there are to choose from; the first is the one envai starts in.
pub static SKINS: &[&Skin] = &[
    &classic::SKIN,
    &cyberpunk::SKIN,
    &hologram::SKIN,
    &calm::SKIN,
    &scoreboard::SKIN,
];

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

/// What stands over a part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Heading<'a> {
    /// In envai's own words, which a skin may begin with a capital.
    Title(&'a str),
    /// What something is called: a profile, an agent, envai. It is given no
    /// capital of the skin's own.
    Name(&'a str),
}

impl<'a> Heading<'a> {
    pub(super) fn words(self) -> &'a str {
        match self {
            Self::Title(words) | Self::Name(words) => words,
        }
    }
}

/// The small shapes the shared parts are drawn with. Each character of one
/// takes one cell, and says its part without colour too.
pub(super) trait Ornament: Sync {
    /// A part's heading with the air under it: as many lines for any words
    /// and width. The first is no wider than `width` where the words fit. A
    /// name keeps its letters, unless the skin sets every heading in capitals.
    fn heading(&self, of: Heading, width: u16, paint: &Paint) -> Vec<Line<'static>>;

    /// How many lines a heading takes.
    fn heading_height(&self) -> u16 {
        self.heading(Heading::Title(""), 0, &Paint::PLAIN).len() as u16
    }

    /// A key and what it does.
    fn cap(&self, key: &str, what: &str, paint: &Paint) -> Vec<Span<'static>>;

    /// `share` percent of `width` cells, the full part in `colour`.
    fn gauge(&self, share: u8, width: usize, colour: Color, paint: &Paint) -> Line<'static>;

    /// What stands before the selected entry of a list.
    fn bar(&self) -> &'static str;

    /// What points at the row a key acts on, where rows have no bar.
    fn pointer(&self) -> &'static str;

    /// A key said inside a dialog, in the dialog's own quiet words unless the
    /// skin draws its keys there too.
    fn hint(&self, key: &str, what: &str, paint: &Paint) -> Vec<Span<'static>> {
        vec![format!("{key} {what}").fg(paint.label())]
    }

    /// How the details and the page of limits have the windows.
    fn limits(&self) -> &'static dyn LimitRows {
        &InALine
    }

    /// How the details have the profile's sessions.
    fn sessions(&self) -> &'static dyn SessionRows {
        &InColumns
    }

    /// The line over the keys, where the skin's zones keep a row for it.
    fn rule(&self, _width: u16, _paint: &Paint) -> Line<'static> {
        Line::default()
    }

    /// The ground of the keys, from the row of the rule to the last of the
    /// frame.
    fn foot(&self) -> Role {
        Role::Ground
    }
}

/// A heading with a few words at its side, where there is room for them.
pub(super) fn noted(
    mut heading: Vec<Line<'static>>,
    note: &str,
    width: u16,
    paint: &Paint,
) -> Vec<Line<'static>> {
    let note = format!(" {note}").fg(paint.label());
    if let Some(first) = heading.first_mut()
        && first.width() + note.width() <= width.into()
    {
        first.push_span(note);
    }
    heading
}

/// A heading with `note` at the right end of its line, where it stands apart
/// from the words.
pub(super) fn noted_at_right(
    mut heading: Vec<Line<'static>>,
    note: Line<'static>,
    width: u16,
) -> Vec<Line<'static>> {
    const APART: usize = 2;
    if let Some(first) = heading.first_mut()
        && let Some(air) = usize::from(width).checked_sub(first.width() + note.width())
        && air >= APART
    {
        first.push_span(" ".repeat(air));
        first.extend(note.spans);
    }
    heading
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

    /// Whether the selected profile's details stand on the main screen. Where
    /// they do not, its keys tell of the page that has them.
    fn shows_details(&self) -> bool;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Zones {
    pub header: Rect,
    pub body: Rect,
    /// The message under the body.
    pub said: Rect,
    /// The skin's line over the keys; empty where it has none.
    pub rule: Rect,
    /// The keys.
    pub footer: Rect,
}

impl Zones {
    /// The first row of the footer given to the rule, where the footer has
    /// more than its keys need.
    fn with_rule(self, keys: u16) -> Self {
        let rule = u16::from(self.footer.height > keys);
        Self {
            rule: Rect {
                height: rule,
                ..self.footer
            },
            footer: Rect {
                y: self.footer.y + rule,
                height: self.footer.height - rule,
                ..self.footer
            },
            ..self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_stands_beside_a_heading_only_where_it_fits() {
        let beside = |width| {
            let heading = vec![Line::raw("Rooms"), Line::raw("")];
            let noted = noted(heading, "open", width, &Paint::PLAIN);
            assert_eq!(noted.len(), 2);
            noted[0].to_string()
        };
        assert_eq!(beside(10), "Rooms open");
        assert_eq!(beside(9), "Rooms");
        assert!(noted(Vec::new(), "open", 9, &Paint::PLAIN).is_empty());
    }

    #[test]
    fn a_note_at_the_right_ends_with_the_line_or_is_left_out() {
        let of = |width| {
            let heading = vec![Line::raw("Rooms"), Line::raw("")];
            let noted = noted_at_right(heading, Line::raw("open"), width);
            assert_eq!(noted.len(), 2);
            noted[0].to_string()
        };
        assert_eq!(of(14), "Rooms     open");
        assert_eq!(of(11), "Rooms  open");
        assert_eq!(of(10), "Rooms");
        assert_eq!(of(3), "Rooms");
        assert!(noted_at_right(Vec::new(), Line::raw("open"), 9).is_empty());
    }

    #[test]
    fn the_rule_takes_only_a_row_the_keys_do_not_need() {
        let with = |height, keys| {
            let footer = Rect::new(0, 20, 80, height);
            let zones = Zones {
                header: Rect::ZERO,
                body: Rect::ZERO,
                said: Rect::ZERO,
                rule: Rect::ZERO,
                footer,
            };
            let zones = zones.with_rule(keys);
            let rows = |place: Rect| (place.y, place.height);
            (rows(zones.rule), rows(zones.footer))
        };
        assert_eq!(with(3, 2), ((20, 1), (21, 2)));
        assert_eq!(with(2, 2), ((20, 0), (20, 2)));
        assert_eq!(with(1, 2), ((20, 0), (20, 1)));
    }
}
