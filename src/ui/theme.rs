use cliclack::{Theme, ThemeState};
use console::{Style, style};

use super::palette::{self, hue};
use crate::core::text::printable_lines;

pub struct NestTheme;

impl Theme for NestTheme {
    fn bar_color(&self, state: &ThemeState) -> Style {
        match state {
            ThemeState::Active => Style::new().color256(palette::current().straw),
            ThemeState::Error(_) => Style::new().color256(palette::current().clay),
            _ => Style::new().dim(),
        }
    }

    /// The ones not chosen yet are read to choose by, so they are not dim.
    fn radio_item(&self, state: &ThemeState, selected: bool, label: &str, hint: &str) -> String {
        let asking = matches!(state, ThemeState::Active | ThemeState::Error(_));
        if !asking && !selected {
            return String::new();
        }
        let radio = self.radio_symbol(state, selected);
        let gap = if radio.is_empty() { "" } else { " " };
        let label = match selected {
            true => self.input_style(state).apply_to(label).to_string(),
            false => label.to_owned(),
        };
        let hint = match asking && selected && !hint.is_empty() {
            true => dim(format!("  {hint}")),
            false => String::new(),
        };
        format!("{radio}{gap}{label}{hint}")
    }

    fn info_symbol(&self) -> String {
        accent("●")
    }

    fn active_symbol(&self) -> String {
        good("◆")
    }

    fn state_symbol_color(&self, state: &ThemeState) -> Style {
        match state {
            ThemeState::Active => Style::new().color256(palette::current().straw),
            ThemeState::Submit => Style::new().color256(palette::current().moss),
            ThemeState::Cancel | ThemeState::Error(_) => {
                Style::new().color256(palette::current().clay)
            }
        }
    }
}

pub fn install() {
    cliclack::set_theme(NestTheme);
}

/// The mark: a nest with an egg for every profile, in its colour.
fn mark(profiles: usize) -> String {
    let eggs: String = (0..profiles.min(palette::current().hues.len()))
        .map(|index| style("●").color256(hue(index)).to_string())
        .collect();
    format!(
        "{}{eggs}{}",
        style("╰").color256(palette::current().straw),
        style("╯").color256(palette::current().straw)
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
            .color256(palette::current().ink)
            .bold()
            .to_string()
    } else {
        format!("[{text}]")
    }
}

pub fn accent(text: impl std::fmt::Display) -> String {
    style(text).color256(palette::current().straw).to_string()
}

pub fn good(text: impl std::fmt::Display) -> String {
    style(text).color256(palette::current().moss).to_string()
}

pub fn bad(text: impl std::fmt::Display) -> String {
    style(text).color256(palette::current().clay).to_string()
}

pub fn dim(text: impl std::fmt::Display) -> String {
    style(text).dim().to_string()
}

/// The error first, what caused it under it.
pub fn print_error(error: &anyhow::Error) {
    let mark = style("✗").color256(palette::current().clay).for_stderr();
    for (n, line) in said(error).into_iter().enumerate() {
        match n {
            0 => eprintln!("{mark} {line}"),
            _ => eprintln!("  {}", style(line).dim().for_stderr()),
        }
    }
}

/// The same without colours, and without what others may have put into it.
pub fn said(error: &anyhow::Error) -> Vec<String> {
    let chain = error.chain();
    chain
        .map(|error| printable_lines(&error.to_string()))
        .collect()
}
