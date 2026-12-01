use cliclack::{Theme, ThemeState};
use console::{Style, style};

/// Three colours with a meaning each: straw leads the eye, moss is well,
/// clay is wrong. Everything else is the terminal's own foreground.
pub const STRAW: u8 = 179;
pub const MOSS: u8 = 108;
pub const CLAY: u8 = 167;

struct NestTheme;

impl Theme for NestTheme {
    fn bar_color(&self, state: &ThemeState) -> Style {
        match state {
            ThemeState::Active => Style::new().color256(STRAW),
            ThemeState::Error(_) => Style::new().color256(CLAY),
            _ => Style::new().dim(),
        }
    }

    fn info_symbol(&self) -> String {
        accent("●")
    }

    fn active_symbol(&self) -> String {
        good("◆")
    }

    fn state_symbol_color(&self, state: &ThemeState) -> Style {
        match state {
            ThemeState::Active => Style::new().color256(STRAW),
            ThemeState::Submit => Style::new().color256(MOSS),
            ThemeState::Cancel | ThemeState::Error(_) => Style::new().color256(CLAY),
        }
    }
}

pub fn install() {
    cliclack::set_theme(NestTheme);
}

/// Every profile has a colour of its own, the same in each list and in the
/// dashboard. The order is by how far apart they are, not by the rainbow.
pub const HUES: [u8; 8] = [75, 215, 114, 176, 80, 204, 222, 141];

pub fn hue(index: usize) -> u8 {
    HUES[index % HUES.len()]
}

/// The mark: a nest with an egg for every profile, in its colour.
fn mark(profiles: usize) -> String {
    let eggs: String = (0..profiles.min(HUES.len()))
        .map(|index| style("●").color256(hue(index)).to_string())
        .collect();
    format!(
        "{}{eggs}{}",
        style("╰").color256(STRAW),
        style("╯").color256(STRAW)
    )
}

pub fn banner(profiles: usize) -> String {
    format!("{} {}", mark(profiles), style("envai").bold())
}

pub fn tinted(index: usize, text: impl std::fmt::Display) -> String {
    style(text).color256(hue(index)).bold().to_string()
}

/// A word on a block of colour. Without colours it is a word in brackets, as
/// wide as the block.
pub fn badge(index: usize, text: &str) -> String {
    if console::colors_enabled() {
        style(format!(" {text} "))
            .on_color256(hue(index))
            .color256(16)
            .bold()
            .to_string()
    } else {
        format!("[{text}]")
    }
}

pub fn accent(text: impl std::fmt::Display) -> String {
    style(text).color256(STRAW).to_string()
}

pub fn good(text: impl std::fmt::Display) -> String {
    style(text).color256(MOSS).to_string()
}

pub fn bad(text: impl std::fmt::Display) -> String {
    style(text).color256(CLAY).to_string()
}

pub fn dim(text: impl std::fmt::Display) -> String {
    style(text).dim().to_string()
}

/// The error first, what caused it under it.
pub fn print_error(error: &anyhow::Error) {
    eprintln!("{} {error}", style("✗").color256(CLAY).for_stderr());
    for cause in error.chain().skip(1) {
        eprintln!("  {}", style(cause).dim().for_stderr());
    }
}
