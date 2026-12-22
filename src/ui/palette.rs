//! The colours, for a dark terminal and for a light one. Each is readable as
//! text on its own background, at 4.5 to 1 or better.

use std::io::IsTerminal;
use std::sync::OnceLock;
use std::time::Duration;

use terminal_colorsaurus::{QueryOptions, ThemeMode, theme_mode};

/// Three colours with a meaning each: straw leads the eye, moss is well,
/// clay is wrong. Every profile has one of the hues, the same in each list;
/// their order is by how far apart they are. The dashboard has colours of its
/// own, in each of its skins.
#[derive(Debug, PartialEq, Eq)]
pub struct Palette {
    pub straw: u8,
    pub moss: u8,
    pub clay: u8,
    pub hues: [u8; 8],
    /// Text on a block of a hue.
    pub ink: u8,
    /// The block a key stands on, where every hue and straw still read on
    /// it; with none, the key stands in brackets.
    pub cap: Option<u8>,
}

pub const DARK: Palette = Palette {
    straw: 179,
    moss: 108,
    clay: 167,
    hues: [75, 215, 114, 176, 80, 204, 222, 141],
    ink: 16,
    cap: Some(236),
};

/// A grey light enough for its dark hues is too close to white to be seen.
pub const LIGHT: Palette = Palette {
    straw: 94,
    moss: 22,
    clay: 160,
    hues: [25, 130, 28, 127, 23, 161, 58, 92],
    ink: 231,
    cap: None,
};

/// A terminal that answers does so at once; one far away gets the dark one.
const PATIENCE: Duration = Duration::from_millis(200);

/// The terminal is asked once, and only when a person is looking at colours.
pub fn current() -> &'static Palette {
    static CURRENT: OnceLock<&Palette> = OnceLock::new();
    CURRENT.get_or_init(|| {
        let mut options = QueryOptions::default();
        options.timeout = PATIENCE;
        let asked = wants_colours() && std::io::stdout().is_terminal();
        of(asked.then(|| theme_mode(options).ok()).flatten())
    })
}

pub fn of(mode: Option<ThemeMode>) -> &'static Palette {
    match mode {
        Some(ThemeMode::Light) => &LIGHT,
        Some(ThemeMode::Dark) | None => &DARK,
    }
}

/// `NO_COLOR` is the terminal owner's wish, and the marks read without it.
pub fn wants_colours() -> bool {
    std::env::var_os("NO_COLOR").is_none_or(|value| value.is_empty())
}

pub fn hue(index: usize) -> u8 {
    let hues = &current().hues;
    hues[index % hues.len()]
}
