//! A secret passed by a switch that says secret only to the program it is
//! given to: `docker login -p x`, `mysql -px`, `curl -u user:x`, `az login
//! -p x`, `redis-cli -a x`, `sshpass -p x`, `aws configure set
//! aws_secret_access_key x`. The program (after `sudo`, by its file name)
//! and its subcommand are read back from the command's start; elsewhere
//! the same switch is a port, a folder or a user (`docker run -p 8080:80`,
//! `mkdir -p dir`, `docker run --user 1000:1000`) and stays.

use super::flags::{mask_argument, starts_argument};
use super::key_value::is_unquoted_value_char;
use super::quote::{Quote, mask_rest, quoted_content};
use super::{Found, MASKED, masked_at, scan_while, skip_blanks};

/// How far back the program of a switch is looked for. A command whose
/// start is further away keeps its switch: the bound keeps the scan linear.
const COMMAND_LOOKBACK: usize = 256;

/// Wrappers skipped before the program's name.
const WRAPPERS: &[&str] = &["sudo"];

const LONG: &str = "--";

/// Which part of the value is the secret.
#[derive(Clone, Copy)]
enum Part {
    Whole,
    /// `user:password`: what follows the first `:`.
    AfterColon,
}

/// A switch, the programs (and the subcommand) it holds a secret for, and
/// how its value is written: as the next word, attached (`-px`), or after
/// `=` when the switch is long.
struct Switch {
    programs: &'static [&'static str],
    subcommand: &'static [&'static str],
    names: &'static [&'static str],
    separate: bool,
    attached: bool,
    part: Part,
}

const MYSQL: &[&str] = &["mysql", "mysqladmin", "mysqldump", "mariadb"];

const SWITCHES: &[Switch] = &[
    Switch {
        programs: &["docker", "podman"],
        subcommand: &["login"],
        names: &["-p"],
        separate: true,
        attached: false,
        part: Part::Whole,
    },
    // `-p x` asks MySQL for the password and names a database.
    Switch {
        programs: MYSQL,
        subcommand: &[],
        names: &["-p"],
        separate: false,
        attached: true,
        part: Part::Whole,
    },
    Switch {
        programs: &["curl"],
        subcommand: &[],
        names: &["-u", "--user"],
        separate: true,
        attached: false,
        part: Part::AfterColon,
    },
    Switch {
        programs: &["az"],
        subcommand: &["login"],
        names: &["-p"],
        separate: true,
        attached: false,
        part: Part::Whole,
    },
    Switch {
        programs: &["redis-cli"],
        subcommand: &[],
        names: &["-a"],
        separate: true,
        attached: false,
        part: Part::Whole,
    },
    Switch {
        programs: &["sshpass"],
        subcommand: &[],
        names: &["-p"],
        separate: true,
        attached: true,
        part: Part::Whole,
    },
    Switch {
        programs: &["aws"],
        subcommand: &["configure", "set"],
        names: &["aws_secret_access_key", "aws_session_token"],
        separate: true,
        attached: false,
        part: Part::Whole,
    },
];

pub(super) fn try_switch(text: &str, i: usize, before: &str) -> Found {
    if !starts_argument(before) {
        return None;
    }
    let rest = &text[i..];
    let mut command = None;
    for switch in SWITCHES {
        let Some(name) = switch.names.iter().find(|name| rest.starts_with(**name)) else {
            continue;
        };
        let Some(value_start) = switch.value_start(text, i + name.len(), name) else {
            continue;
        };
        // The command is read back only once a switch with a value is here:
        // most are not worth reading back for.
        let command = *command.get_or_insert_with(|| Command::read(before));
        if !command.is_some_and(|command| switch.given_to(command)) {
            continue;
        }
        return match switch.part {
            Part::Whole => mask_argument(text, i, value_start),
            Part::AfterColon => mask_after_colon(text, i, value_start),
        };
    }
    None
}

impl Switch {
    /// Where the value of this switch, ending at `after`, starts; none when
    /// it is not written the way this switch takes it.
    fn value_start(&self, text: &str, after: usize, name: &str) -> Option<usize> {
        let bytes = text.as_bytes();
        let start = match *bytes.get(after)? {
            b'=' if name.starts_with(LONG) => after + 1,
            b' ' | b'\t' if self.separate => skip_blanks(bytes, after),
            b if self.attached && !b.is_ascii_whitespace() => after,
            _ => return None,
        };
        bytes.get(start).is_some().then_some(start)
    }

    /// Whether the command's words name one of its programs, then its
    /// subcommand.
    fn given_to(&self, command: Command) -> bool {
        let mut words = command.args.split_ascii_whitespace();
        self.programs.contains(&command.program)
            && self
                .subcommand
                .iter()
                .all(|expected| words.next() == Some(*expected))
    }
}

/// `user:password`, quoted or not, the part after the first `:` masked;
/// none without a `:` or anything after it, or for another flag.
fn mask_after_colon(text: &str, i: usize, value_start: usize) -> Found {
    let bytes = text.as_bytes();
    if let Some(quote) = Quote::at(bytes, value_start) {
        let colon = quoted_content(text, value_start)?.find(':')?;
        return mask_rest(text, i, quote, value_start + quote.len() + colon + 1);
    }
    let value_end = scan_while(text, value_start, is_unquoted_value_char);
    if text[value_start..value_end].starts_with('-') {
        return None;
    }
    let secret = value_start + text[value_start..value_end].find(':')? + 1;
    if secret == value_end || masked_at(text, secret) {
        return None;
    }
    Some((format!("{}{MASKED}", &text[i..secret]), value_end))
}

/// The command a switch belongs to: its program, by its file name and past
/// `sudo`, and the words after it up to the switch.
#[derive(Clone, Copy)]
struct Command<'a> {
    program: &'a str,
    args: &'a str,
}

impl<'a> Command<'a> {
    /// Read in what was written before the switch, from the command's
    /// start: past the last line end, `;`, `|`, `&`, `(`, backquote or
    /// quote within `COMMAND_LOOKBACK` bytes, or the text's start within
    /// them.
    fn read(before: &'a str) -> Option<Self> {
        let from = before.len().saturating_sub(COMMAND_LOOKBACK);
        let window = &before.as_bytes()[from..];
        let start = match window.iter().rposition(|&b| is_command_start(b)) {
            Some(at) => from + at + 1,
            None if from == 0 => 0,
            None => return None,
        };
        let mut rest = before.get(start..)?;
        loop {
            rest = rest.trim_start();
            let word_end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            let (word, args) = rest.split_at(word_end);
            if !WRAPPERS.contains(&word) {
                let program = word.rsplit('/').next()?;
                return (!program.is_empty()).then_some(Self { program, args });
            }
            rest = args;
        }
    }
}

fn is_command_start(b: u8) -> bool {
    matches!(
        b,
        b'\n' | b'\r' | b';' | b'|' | b'&' | b'(' | b'`' | b'"' | b'\''
    )
}
