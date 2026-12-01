//! Text that somebody else wrote, on its way to the terminal.

const REPLACEMENT: char = '\u{FFFD}';

/// A folder's name or an account's company can carry codes that clear the
/// screen, fill the clipboard or turn the line around. None reach the terminal.
pub fn printable(text: &str) -> String {
    text.chars()
        .map(|c| if commands(c) { REPLACEMENT } else { c })
        .collect()
}

/// The same for several lines.
pub fn printable_lines(text: &str) -> String {
    let lines: Vec<String> = text.split('\n').map(printable).collect();
    lines.join("\n")
}

fn commands(c: char) -> bool {
    let turns =
        matches!(c, '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}');
    c.is_control() || turns
}
