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

pub fn banner() -> String {
    format!(
        "{} {}",
        style("◡").color256(STRAW).bold(),
        style("claude-nest").bold()
    )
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
