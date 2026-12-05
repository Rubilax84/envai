//! iTerm2 draws a badge, a word across the top right of the pane. envai
//! puts the profile's name there while an agent it started runs, so two
//! panes side by side tell which account each one is. Only where envai
//! comes back to take it off: an agent that envai becomes, as `claude` in a
//! folder, would leave the name behind in the shell.

use std::ffi::OsStr;
use std::io::{Stdout, Write};

/// What iTerm2 sets, and keeps over ssh.
const TERMINAL_VAR: &str = "LC_TERMINAL";
const ITERM: &str = "iTerm2";
/// tmux keeps the sequence from the terminal outside it.
const TMUX_VAR: &str = "TMUX";
const CLEAR: &str = "\x1b]1337;SetBadgeFormat=\x07";
const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// The name on the pane; dropping it takes the name off.
pub struct Badge<W: Write> {
    shown_on: Option<W>,
}

/// The badge in the terminal envai runs in.
pub fn in_this_terminal(name: &str) -> Badge<Stdout> {
    let terminal = std::env::var_os(TERMINAL_VAR);
    let tmux = std::env::var_os(TMUX_VAR);
    Badge::show(
        std::io::stdout(),
        name,
        terminal.as_deref(),
        tmux.as_deref(),
    )
}

impl<W: Write> Badge<W> {
    /// Nothing is written to a terminal that draws no badge, or for a
    /// profile with no name.
    pub fn show(mut out: W, name: &str, terminal: Option<&OsStr>, tmux: Option<&OsStr>) -> Self {
        let draws = terminal == Some(OsStr::new(ITERM)) && tmux.is_none();
        if !draws || name.is_empty() {
            return Self { shown_on: None };
        }
        let written = out
            .write_all(set(name).as_bytes())
            .and_then(|()| out.flush());
        Self {
            shown_on: written.is_ok().then_some(out),
        }
    }
}

impl<W: Write> Drop for Badge<W> {
    fn drop(&mut self) {
        if let Some(out) = &mut self.shown_on {
            let _ = out.write_all(CLEAR.as_bytes()).and_then(|()| out.flush());
        }
    }
}

/// The name goes base64-encoded, so nothing in it reaches the terminal as
/// a sequence of its own; its backslashes are doubled, as iTerm2 reads
/// `\(` in a badge as a value to fill in.
fn set(name: &str) -> String {
    let text = name.replace('\\', "\\\\");
    format!("\x1b]1337;SetBadgeFormat={}\x07", base64(text.as_bytes()))
}

fn base64(bytes: &[u8]) -> String {
    let mut encoded = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let at = |index: usize| u32::from(chunk.get(index).copied().unwrap_or_default());
        let triple = at(0) << 16 | at(1) << 8 | at(2);
        for place in 0..4 {
            let sextet = (triple >> (18 - 6 * place)) & 0x3f;
            match place <= chunk.len() {
                true => encoded.push(char::from(BASE64[sextet as usize])),
                false => encoded.push('='),
            }
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_pads_the_last_group() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"work"), "d29yaw==");
        assert_eq!(base64("рабочий".as_bytes()), "0YDQsNCx0L7Rh9C40Lk=");
        assert_eq!(base64(&[0xff, 0xfe, 0x00]), "//4A");
    }
}
