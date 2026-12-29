//! The screen the dashboard hands to Claude.

use envai::ui::screen::blank;

/// Claude skips spaces instead of printing them, so the dashboard showed
/// through its words when the screen was handed over as it was.
#[test]
fn the_screen_is_handed_over_empty() {
    let mut out = Vec::new();
    blank(&mut out).unwrap();
    assert_eq!(out, b"\x1b[2J\x1b[1;1H");
}
