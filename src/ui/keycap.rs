//! A key as the dashboard shows it, ahead of what it does.

use ratatui::style::{Color, Style, Stylize};
use ratatui::text::Span;

/// On a block of its own where the terminal has colours and the palette a
/// block every key colour reads on; in brackets everywhere else.
pub fn keycap(key: &str, colour: Color, cap: Option<Color>) -> Span<'static> {
    match cap {
        Some(cap) if colour != Color::Reset && cap != Color::Reset => {
            Span::styled(key.to_string(), Style::new().fg(colour).bg(cap).bold())
        }
        _ => format!("({key})").fg(colour).bold(),
    }
}
