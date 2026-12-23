//! The languages whose programs run a file: how each is given it, past its
//! flags.

use super::super::shell::Word;
use super::letters::{Letters, Valued, letters};
use super::runner::Runner;
use super::{SHELLS, Use, is_input, names};

/// A word that names a file by a path, not a package's name.
fn is_path(text: &str) -> bool {
    text.starts_with(['.', '/', '~', '$'])
}

/// A word that may name a file: a path, or a name with an ending.
fn is_file(text: &str) -> bool {
    is_path(text) || text.contains('.')
}

/// How a program that runs a file is given it.
pub struct Language {
    /// Reads `-c` as a command line, read in its turn.
    shell: bool,
    /// Flags whose value is code, not a file (`--eval`).
    code: &'static [&'static str],
    letters: Letters,
    /// Flags whose value is a file it runs too (`--require ./x.js`).
    files: &'static [&'static str],
    /// Such a value may be a package's name: only a path is a file.
    modules: bool,
    /// Flags with a value of their own.
    values: &'static [&'static str],
    /// Flags with which it runs nothing: it looks its program over.
    checks: &'static [&'static str],
    /// Its first word may be a subcommand (`bun run x.ts`); a first word
    /// that is no path and no file's name is a script or a task, not a file.
    subcommands: &'static [&'static str],
    /// After a subcommand too, only a word with a path or an ending is a
    /// file.
    named_only: bool,
}

/// What the words after a program are.
#[derive(Default)]
pub struct Given {
    pub uses: Vec<Use>,
    /// Who runs what it is fed: no word was the file it runs.
    pub fed: Option<Runner>,
}

/// What a flag leaves of the words after it.
enum Past<'a> {
    /// These, still to be looked at.
    Words(&'a [&'a Word]),
    /// None that names a file it runs; and who runs what it is fed.
    Nothing(Option<Runner>),
}

impl Language {
    /// What the words `after` this language's `program` are.
    pub fn given(&self, program: &str, after: &[&Word]) -> Given {
        let mut uses = Vec::new();
        let mut rest = after;
        let mut started = self.subcommands.is_empty();
        let mut fed = (!self.named_only).then_some(self.runner());
        let mut checked = false;
        while let Some((word, more)) = rest.split_first() {
            let text = word.text.as_str();
            // To a shell `-` is as `--`: what follows is the script.
            if text == "-" && !self.shell {
                fed = Some(self.runner());
                break;
            }
            if text.starts_with('-') || (text.starts_with('+') && self.shell) {
                checked |= self.checks.contains(&text);
                match self.past(program, word, more, &mut uses) {
                    Past::Words(words) => rest = words,
                    Past::Nothing(runner) => {
                        fed = runner;
                        break;
                    }
                }
                continue;
            }
            if !started && self.subcommands.contains(&text) {
                started = true;
                rest = more;
                continue;
            }
            // Else a script of package.json, a task: no file.
            let any = started && !self.named_only;
            if any || is_file(text) {
                uses.push(Use::Runs((*word).clone(), self.runner()));
                uses.extend(names(more));
            }
            fed = is_input(text).then_some(self.runner());
            break;
        }
        let fed = fed.filter(|_| !checked);
        Given { uses, fed }
    }

    /// What stands past the flag `word`; to `uses`, what the flag has run.
    fn past<'a>(
        &self,
        program: &str,
        word: &Word,
        more: &'a [&'a Word],
        uses: &mut Vec<Use>,
    ) -> Past<'a> {
        let split = word.text.split_once('=');
        let (flag, value) = split.map_or((word.text.as_str(), None), |(flag, it)| (flag, Some(it)));
        let valued = self.letters.valued_in(&word.text);
        let takes = value.is_none() && (self.takes_value(flag) || self.takes_next(&valued));
        let after = more.get(usize::from(takes)..).unwrap_or_default();
        let here = match valued {
            // The letters of a shell after it are flags too, and the code
            // stands past their values (`-ceo pipefail 'code'`).
            Some(Valued::Code(value)) => Some(!self.shell && !value.is_empty()),
            Some(Valued::Module) => return Past::Nothing(None),
            _ => self.code.contains(&flag).then_some(value.is_some()),
        };
        if let Some(here) = here {
            match here {
                true => uses.extend(names(after)),
                false => uses.extend(self.code(program, after)),
            }
            return Past::Nothing(None);
        }
        if self.reads_input(flag) {
            return Past::Nothing(Some(self.runner()));
        }
        if self.files.contains(&flag) {
            uses.extend(self.flagged(word, value, more));
        }
        Past::Words(after)
    }

    fn runner(&self) -> Runner {
        match self.shell {
            true => Runner::SHELL,
            false => Runner::Language,
        }
    }

    /// Code given as text, and the words after it.
    fn code(&self, program: &str, more: &[&Word]) -> Vec<Use> {
        let code = more.first().filter(|_| self.shell);
        let inner = code.map(|code| Use::Inner(code.text.clone(), Some(program.to_owned())));
        let rest = more.get(1..).unwrap_or_default();
        inner.into_iter().chain(names(rest)).collect()
    }

    /// The file a flag `word` has it run too: the `value` after its `=`, or
    /// the next word.
    fn flagged(&self, word: &Word, value: Option<&str>, more: &[&Word]) -> Option<Use> {
        let file = match value {
            Some(value) => Word {
                text: value.to_owned(),
                ..word.clone()
            },
            None => (*more.first()?).clone(),
        };
        Some(match !self.modules || is_path(&file.text) {
            true => Use::Runs(file, self.runner()),
            false => Use::Names(file),
        })
    }

    fn takes_value(&self, flag: &str) -> bool {
        // `-euo pipefail`.
        let option = self.shell && letters(flag).is_some_and(|all| all.contains(['o', 'O']));
        option || self.files.contains(&flag) || self.values.contains(&flag)
    }

    /// Whether the last letter of a flag has the next word as its value.
    fn takes_next(&self, valued: &Option<Valued>) -> bool {
        let Some(Valued::Other(Some(letter))) = valued else {
            return false;
        };
        let mut flags = self.values.iter().filter_map(|flag| flag.strip_prefix('-'));
        flags.any(|flag| flag.chars().eq([*letter]))
    }

    fn reads_input(&self, flag: &str) -> bool {
        self.shell && letters(flag).is_some_and(|all| all.contains('s'))
    }
}

/// One that is given its file as its first word, and has no flag of note.
const PLAIN: Language = Language {
    shell: false,
    code: &[],
    letters: Letters::NONE,
    files: &[],
    modules: false,
    values: &[],
    checks: &[],
    subcommands: &[],
    named_only: false,
};

const SHELL: Language = Language {
    shell: true,
    letters: Letters {
        code: &['c'],
        ..Letters::NONE
    },
    files: &["--rcfile", "--init-file", "-rcfile", "-init-file"],
    ..PLAIN
};

const PYTHON: Language = Language {
    letters: Letters {
        code: &['c'],
        module: &['m'],
        valued: &['W', 'X', 'Q'],
        ..Letters::NONE
    },
    values: &["-W", "-X", "-Q", "--check-hash-based-pycs"],
    ..PLAIN
};

const NODE: Language = Language {
    code: &["-e", "--eval", "-p", "--print", "-pe"],
    files: &[
        "-r",
        "--require",
        "--import",
        "--loader",
        "--experimental-loader",
    ],
    modules: true,
    values: &[
        "--env-file",
        "-C",
        "--conditions",
        "--input-type",
        "--title",
        "--inspect-port",
    ],
    checks: &["-c", "--check"],
    ..PLAIN
};

const RUBY: Language = Language {
    values: &["-I", "-r", "-C", "-E"],
    letters: Letters {
        code: &['e'],
        valued: &['C', 'E', 'F', 'I', 'K', 'T', 'i', 'r', 'x'],
        by_colon: &['W'],
        ..Letters::NONE
    },
    checks: &["-c", "-wc"],
    ..PLAIN
};

const PERL: Language = Language {
    values: &["-I", "-M", "-m"],
    letters: Letters {
        code: &['e', 'E'],
        valued: &['C', 'D', 'F', 'I', 'M', 'V', 'i', 'm', 'x'],
        by_colon: &['d'],
        ..Letters::NONE
    },
    ..PLAIN
};

const DENO: Language = Language {
    values: &[
        "-c",
        "--config",
        "--import-map",
        "--lock",
        "--cert",
        "--location",
    ],
    subcommands: &["run", "serve"],
    ..PLAIN
};

const BUN: Language = Language {
    code: &["-e", "--eval", "-p", "--print"],
    files: &["-r", "--preload"],
    modules: true,
    values: &["--cwd", "--env-file", "-c", "--config"],
    subcommands: &["run"],
    named_only: true,
    ..PLAIN
};

/// How `program` is given the file it runs, if it is one that runs a file.
pub fn of(program: &str) -> Option<&'static Language> {
    let python = program
        .strip_prefix("python")
        .is_some_and(|version| version.chars().all(|c| c.is_ascii_digit() || c == '.'));
    match program {
        _ if SHELLS.contains(&program) => Some(&SHELL),
        _ if python => Some(&PYTHON),
        "node" | "nodejs" => Some(&NODE),
        "ruby" => Some(&RUBY),
        "perl" => Some(&PERL),
        "deno" => Some(&DENO),
        "bun" => Some(&BUN),
        _ => None,
    }
}
