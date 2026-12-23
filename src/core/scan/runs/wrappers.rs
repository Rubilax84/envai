//! Programs that run the rest of their words as a command: past which words
//! of their own it starts, or which of these holds it as text.

use super::super::shell::Word;
use super::assignment;

struct Wrapper {
    names: &'static [&'static str],
    /// Flags with a value of their own.
    values: &'static [&'static str],
    /// Flags whose value is a command line.
    code: &'static [&'static str],
    /// How many words that are no flags stand before the command.
    words: usize,
    /// The words of the command are put together and read as a line.
    line: bool,
    /// Alone it starts a shell: always, or with one of these flags.
    shell: Option<&'static [&'static str]>,
}

/// One that runs what follows it, with nothing of its own.
const PLAIN: Wrapper = Wrapper {
    names: &[
        "nohup", "builtin", "command", "coproc", "noglob", "setsid", "busybox", "toybox",
        "unbuffer", "chronic",
    ],
    values: &[],
    code: &[],
    words: 0,
    line: false,
    shell: None,
};

const WRAPPERS: [Wrapper; 21] = [
    PLAIN,
    Wrapper {
        names: &["env"],
        values: &["-u", "-C", "-P", "--unset", "--chdir"],
        code: &["-S", "--split-string"],
        ..PLAIN
    },
    Wrapper {
        names: &["sudo", "doas"],
        values: &[
            "-u", "-g", "-h", "-p", "-C", "-r", "-t", "-U", "-D", "-R", "-T", "-a", "--user",
            "--group", "--host", "--prompt", "--chdir", "--chroot", "--role", "--type",
        ],
        shell: Some(&["-s", "-i", "--shell", "--login"]),
        ..PLAIN
    },
    Wrapper {
        names: &["eval"],
        line: true,
        ..PLAIN
    },
    Wrapper {
        names: &["watch"],
        values: &["-n", "--interval"],
        line: true,
        ..PLAIN
    },
    Wrapper {
        names: &["arch"],
        values: &["-arch", "-d", "-e"],
        ..PLAIN
    },
    Wrapper {
        names: &["exec"],
        values: &["-a"],
        ..PLAIN
    },
    Wrapper {
        names: &["nice"],
        values: &["-n", "--adjustment"],
        ..PLAIN
    },
    Wrapper {
        names: &["ionice"],
        values: &["-c", "-n", "--class", "--classdata"],
        ..PLAIN
    },
    Wrapper {
        names: &["timeout", "gtimeout"],
        values: &["-s", "-k", "--signal", "--kill-after"],
        words: 1,
        ..PLAIN
    },
    Wrapper {
        names: &["time", "gtime"],
        values: &["-f", "-o", "--format", "--output"],
        ..PLAIN
    },
    Wrapper {
        names: &["stdbuf", "gstdbuf"],
        values: &["-i", "-o", "-e", "--input", "--output", "--error"],
        ..PLAIN
    },
    Wrapper {
        names: &["caffeinate"],
        values: &["-t", "-w"],
        ..PLAIN
    },
    Wrapper {
        // `function f { a; }` runs nothing yet, but holds what will.
        names: &["chrt", "taskset", "function"],
        words: 1,
        ..PLAIN
    },
    Wrapper {
        names: &["strace"],
        values: &["-o", "-e", "-p", "-u", "-s", "-a", "-E", "-P"],
        ..PLAIN
    },
    Wrapper {
        names: &["flock"],
        values: &["-w", "-E", "--timeout", "--conflict-exit-code"],
        code: &["-c", "--command"],
        words: 1,
        ..PLAIN
    },
    Wrapper {
        names: &["script"],
        values: &["-t", "-T", "-E", "-I", "-O", "-B", "-m", "-o"],
        code: &["-c", "--command"],
        words: 1,
        shell: Some(&[]),
        ..PLAIN
    },
    Wrapper {
        names: &["chroot"],
        words: 1,
        shell: Some(&[]),
        ..PLAIN
    },
    Wrapper {
        names: &["su"],
        values: &["-s", "-g", "-G", "-w", "--shell", "--group"],
        code: &["-c", "--command"],
        // Who it is run as: what follows goes to that one's shell.
        words: 1,
        shell: Some(&[]),
        ..PLAIN
    },
    Wrapper {
        names: &["parallel"],
        values: &["-j", "--jobs", "-a", "--arg-file", "-I", "--colsep"],
        line: true,
        // Each line it reads is a command.
        shell: Some(&[]),
        ..PLAIN
    },
    Wrapper {
        names: &["xargs", "gxargs"],
        values: &[
            "-I",
            "-J",
            "-R",
            "-S",
            "-n",
            "-P",
            "-L",
            "-s",
            "-d",
            "-E",
            "-a",
            "--max-args",
            "--max-procs",
            "--max-lines",
            "--max-chars",
            "--delimiter",
            "--arg-file",
        ],
        ..PLAIN
    },
];

/// Those that run what they are fed names of.
const BY_INPUT: [&str; 3] = ["xargs", "gxargs", "parallel"];

/// What the words after such a program hold.
pub enum Wrapped<'a> {
    /// The command it runs starts at the last of these, after the variables
    /// it is given.
    Rest(Vec<&'a Word>, &'a [&'a Word]),
    /// A command line, as text.
    Code(String),
    /// A shell, which runs what it is fed.
    Shell,
    /// It runs nothing (`command -v`).
    Nothing,
}

/// Whether `program` is given by what it reads the last words of the command
/// it runs.
pub fn by_input(program: &str) -> bool {
    BY_INPUT.contains(&program)
}

/// What `program` runs of the words `after` it, if it is such a program.
pub fn of<'a>(program: &str, after: &'a [&'a Word]) -> Option<Wrapped<'a>> {
    let named = |each: &&Wrapper| each.names.contains(&program);
    let wrapper = WRAPPERS.iter().find(named)?;
    let env = program == "env";
    let mut rest = after;
    let mut given = Vec::new();
    let mut words = wrapper.words;
    let mut shell = wrapper.shell.is_some_and(<[_]>::is_empty);
    while let Some((word, more)) = rest.split_first() {
        let text = word.text.as_str();
        if program == "command" && (text == "-v" || text == "-V") {
            return Some(Wrapped::Nothing);
        }
        if text == "--" {
            rest = more.get(words..).unwrap_or_default();
            break;
        }
        if env && assignment(text).is_some() {
            given.push(*word);
            rest = more;
        } else if text.starts_with('-') {
            if let Some(code) = value(text, wrapper.code) {
                return Some(coded(env, code, more));
            }
            shell |= wrapper
                .shell
                .is_some_and(|flags| value(text, flags).is_some());
            let takes = value(text, wrapper.values) == Some(None);
            rest = more.get(usize::from(takes)..).unwrap_or_default();
        } else if words > 0 {
            words -= 1;
            rest = more;
        } else {
            break;
        }
    }
    Some(match wrapper.line {
        _ if shell && rest.is_empty() => Wrapped::Shell,
        true => Wrapped::Code(line(rest)),
        false => Wrapped::Rest(given, rest),
    })
}

/// The command line a flag gives, here or as the first word of `more`. That
/// of `env` is its own words, and goes on with those after.
fn coded<'a>(env: bool, here: Option<&str>, more: &[&Word]) -> Wrapped<'a> {
    let (code, after) = match (here, more.split_first()) {
        (Some(code), _) => (code, more),
        (None, Some((word, after))) => (word.text.as_str(), after),
        (None, None) => return Wrapped::Nothing,
    };
    Wrapped::Code(match env {
        true => format!("env {code} {}", line(after)),
        false => code.to_owned(),
    })
}

/// These words put together, as a line.
fn line(words: &[&Word]) -> String {
    let words: Vec<&str> = words.iter().map(|word| word.text.as_str()).collect();
    words.join(" ")
}

/// The value of the first of `flags` in `text`: in it (`--a=b`, `-nb`), or
/// the next word. None where it holds none of them.
pub(super) fn value<'a>(text: &'a str, flags: &[&str]) -> Option<Option<&'a str>> {
    if let Some((flag, value)) = text.split_once('=')
        && flags.contains(&flag)
    {
        return Some(Some(value));
    }
    if flags.contains(&text) {
        return Some(None);
    }
    let group = text.strip_prefix('-').filter(|it| !it.starts_with('-'))?;
    let is = |letter: char| {
        let known = |flag: &&str| flag.len() == 2 && flag.ends_with(letter);
        flags.iter().any(known)
    };
    let (at, letter) = group.char_indices().find(|(_, letter)| is(*letter))?;
    let value = &group[at + letter.len_utf8()..];
    Some((!value.is_empty()).then_some(value))
}

/// Whether `program` looks for files and runs a command for each.
pub fn is_finder(program: &str) -> bool {
    matches!(program, "find" | "gfind" | "fd" | "fdfind")
}

/// The commands `find` runs for what it finds, each up to its end, and the
/// words that are of none.
pub fn found<'a>(after: &'a [&'a Word]) -> (Vec<&'a [&'a Word]>, Vec<&'a Word>) {
    let (mut commands, mut own) = (Vec::new(), Vec::new());
    let mut rest = after;
    while let Some((word, more)) = rest.split_first() {
        rest = more;
        // Of `fd`, whose last command needs no end.
        let endless = matches!(word.text.as_str(), "-x" | "-X" | "--exec" | "--exec-batch");
        if !endless && !matches!(word.text.as_str(), "-exec" | "-execdir" | "-ok" | "-okdir") {
            own.push(*word);
            continue;
        }
        let ends = |at: &usize| match more[*at].text.as_str() {
            ";" => true,
            "+" => *at > 0 && more[at - 1].text == "{}",
            _ => false,
        };
        // Without its end `find` runs nothing.
        let end = (0..more.len()).find(ends);
        let Some(end) = end.or(endless.then_some(more.len())) else {
            own.extend(more);
            break;
        };
        commands.push(&more[..end]);
        rest = more.get(end + 1..).unwrap_or_default();
    }
    (commands, own)
}
