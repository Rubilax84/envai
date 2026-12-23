//! What a shell runs of what other commands print: the files a reading
//! command (`cat`, `sed`) is given, and the text of an `echo`. What a
//! program makes as it runs is no part of this.

use std::collections::HashMap;

use super::super::once::Once;
use super::super::shell::{Parsed, Pipe, Word, is_closing};
use super::fed::{plain, read};
use super::started::{Program, Started, started};
use super::wrappers::value;
use super::{Runner, Use, assignment, given, is_shell, script, wrappers};

/// A program that prints the files it is given, or what it is fed, changed
/// or not.
struct Reader {
    names: &'static [&'static str],
    /// How many of its first words are no files (the pattern of a `grep`).
    words: usize,
    /// The flags that give those another way.
    instead: &'static [&'static str],
    /// Flags with a value of their own.
    values: &'static [&'static str],
    /// The file one of its other words names.
    file: fn(&str) -> Option<&str>,
}

/// One whose words are files.
const PLAIN: Reader = Reader {
    names: &[
        "cat", "gcat", "bat", "tac", "less", "more", "nl", "uniq", "expand", "unexpand", "pv",
        "paste", "strings", "rev", "column",
    ],
    words: 0,
    instead: &[],
    values: &[],
    file: |word| Some(word),
};

const READERS: [Reader; 10] = [
    PLAIN,
    Reader {
        names: &["head", "tail", "ghead", "gtail"],
        values: &["-n", "-c", "-s", "--lines", "--bytes"],
        // `tail +2` starts at a line.
        file: |word| (!word.starts_with('+')).then_some(word),
        ..PLAIN
    },
    Reader {
        names: &["sed", "gsed", "perl"],
        words: 1,
        instead: &["-e", "-f", "--expression", "--file"],
        values: &["-l"],
        ..PLAIN
    },
    Reader {
        names: &["grep", "egrep", "fgrep", "ggrep", "rg"],
        words: 1,
        instead: &["-e", "-f", "--regexp", "--file"],
        values: &["-m", "-A", "-B", "-C", "-d", "-D", "-g", "-t"],
        ..PLAIN
    },
    Reader {
        names: &["awk", "gawk", "mawk", "nawk"],
        words: 1,
        instead: &["-f", "--file"],
        values: &["-F", "-v", "--assign", "--field-separator"],
        file: |word| assignment(word).is_none().then_some(word),
    },
    Reader {
        names: &["sort"],
        values: &["-k", "-t", "-o", "-T", "-S"],
        ..PLAIN
    },
    Reader {
        names: &["cut", "fold", "fmt"],
        values: &["-d", "-f", "-c", "-b", "-w"],
        ..PLAIN
    },
    Reader {
        names: &["iconv"],
        values: &["-f", "-t", "--from-code", "--to-code"],
        ..PLAIN
    },
    // What it reads it only passes on; its words are what it writes.
    Reader {
        names: &["tee", "gtee", "tr", "envsubst", "sponge"],
        words: usize::MAX,
        ..PLAIN
    },
    Reader {
        names: &["dd"],
        file: |word| word.strip_prefix("if="),
        ..PLAIN
    },
];
/// Programs that print their words.
const TELLERS: [&str; 3] = ["echo", "gecho", "printf"];

/// What one command prints.
#[derive(Default)]
struct Printed {
    /// As what a shell runs it.
    uses: Vec<Use>,
    /// What it is fed goes on to where it prints.
    passes: bool,
}

/// The commands of a line by where their output goes. What goes to a pipe is
/// given out once to each kind of those that run it: to the first that reads
/// it.
pub struct Outputs<'a> {
    parsed: &'a Parsed,
    into: HashMap<(Runner, Option<usize>), Vec<usize>>,
}

impl<'a> Outputs<'a> {
    pub fn of(parsed: &'a Parsed) -> Self {
        let mut into: HashMap<_, Vec<usize>> = HashMap::new();
        for (at, pipe) in parsed.pipes.iter().enumerate() {
            for runner in Runner::EACH {
                into.entry((runner, pipe.into)).or_default().push(at);
            }
        }
        Self { parsed, into }
    }

    /// What a `runner` that is joined to others so runs of what it is fed.
    pub fn fed(&mut self, pipe: Pipe, runner: Runner) -> Vec<Use> {
        let from = pipe.from;
        from.map_or_else(Vec::new, |from| self.printed(Some(from), runner))
    }

    /// What a `runner` given all that goes to `pipe`, or out of the line where
    /// that is none, runs.
    pub fn printed(&mut self, pipe: Option<usize>, runner: Runner) -> Vec<Use> {
        let mut uses = Once::default();
        let mut next = vec![pipe];
        while let Some(pipe) = next.pop() {
            for at in self.into.remove(&(runner, pipe)).unwrap_or_default() {
                let printed = printed(&self.parsed.commands[at]);
                uses.extend(printed.uses);
                let from = self.parsed.pipes[at].from.filter(|_| printed.passes);
                next.extend(from.map(Some));
            }
        }
        runner.fed(uses.into_all())
    }

    /// What a `runner` given all that the command `at` prints runs.
    pub fn of_one(&mut self, at: usize, runner: Runner) -> Vec<Use> {
        let printed = printed(&self.parsed.commands[at]);
        let mut uses = runner.fed(printed.uses);
        if printed.passes {
            uses.extend(self.fed(self.parsed.pipes[at], runner));
        }
        uses
    }
}

/// What `command` prints.
fn printed(command: &[Word]) -> Printed {
    let words: Vec<&Word> = plain(command).collect();
    let mut printed = by_words(&words);
    if printed.passes {
        printed.uses.extend(read(command));
    }
    printed
}

fn by_words(words: &[&Word]) -> Printed {
    match started(words, &mut Vec::new()) {
        Started::Program(program) if wrappers::is_finder(program.name) => {
            let (commands, _) = wrappers::found(program.after);
            let each = commands.into_iter().flat_map(|words| {
                let run = started(words, &mut Vec::new());
                by_start(words, &run).uses
            });
            Printed {
                uses: each.collect(),
                passes: false,
            }
        }
        start => by_start(words, &start),
    }
}

/// What the command of these `words` prints, which starts so: of a `find`,
/// nothing.
fn by_start(words: &[&Word], start: &Started) -> Printed {
    let passes = |passes| Printed {
        uses: Vec::new(),
        passes,
    };
    match start {
        // `$(< file)`, or the end of a group with what it reads.
        Started::Nothing => passes(true),
        Started::Program(program) if is_closing(program.name) => passes(true),
        Started::Program(program) if TELLERS.contains(&program.name) => told(program),
        Started::Program(program) if is_shell(program.name) => {
            by_code(given(words).uses.into_iter().filter_map(code))
        }
        Started::Program(program) => named_by(program),
        Started::Code(code) => by_code([code.clone()]),
        Started::Words(_) | Started::Shell => passes(false),
    }
}

/// What a shell prints that is given these lines.
fn by_code(lines: impl IntoIterator<Item = String>) -> Printed {
    Printed {
        uses: lines
            .into_iter()
            .map(|line| Use::Printed(line, Runner::SHELL))
            .collect(),
        passes: false,
    }
}

fn code(used: Use) -> Option<String> {
    match used {
        Use::Inner(code, _) => Some(code),
        _ => None,
    }
}

/// The text an `echo` prints: a command line, or each word of it where it is
/// a `printf`, which puts them in where it says.
fn told(program: &Program) -> Printed {
    let texts = program
        .after
        .iter()
        .map(|word| word.text.replace("\\n", "\n").replace("\\t", "\t"));
    let texts: Vec<String> = match program.name {
        "printf" => texts.collect(),
        _ => {
            let words = texts.skip_while(|text| matches!(text.as_str(), "-n" | "-e" | "-E"));
            vec![words.collect::<Vec<_>>().join(" ")]
        }
    };
    let uses = texts.into_iter().map(|text| Use::Inner(text, None));
    Printed {
        uses: uses.collect(),
        passes: false,
    }
}

/// The files `program` prints, where it is one that does.
fn named_by(program: &Program) -> Printed {
    let Some(reader) = READERS
        .iter()
        .find(|each| each.names.contains(&program.name))
    else {
        return Printed::default();
    };
    let mut skip = reader.words;
    let mut uses = Vec::new();
    let mut rest = program.after;
    let mut flags = true;
    while let Some((word, more)) = rest.split_first() {
        rest = more;
        let text = word.text.as_str();
        if text == "-" {
            continue;
        }
        if flags && text == "--" {
            flags = false;
            continue;
        }
        if flags && text.starts_with('-') {
            let instead = value(text, reader.instead);
            if instead.is_some() {
                skip = 0;
            }
            if instead.or_else(|| value(text, reader.values)) == Some(None) {
                rest = more.get(1..).unwrap_or_default();
            }
            continue;
        }
        if skip > 0 {
            skip -= 1;
            continue;
        }
        uses.extend((reader.file)(text).map(|file| {
            script(Word {
                text: file.to_owned(),
                ..(*word).clone()
            })
        }));
    }
    uses.extend(program.input().map(script));
    Printed {
        uses,
        passes: !program.by_input,
    }
}
