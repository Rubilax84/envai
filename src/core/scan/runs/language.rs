//! The languages whose programs run a file: how each is given it, past its
//! flags.

use super::super::shell::Word;
use super::{SHELLS, Use, is_input, names};

/// Flags of `bash` that are a word after one dash too, not letters.
const WORDS: [&str; 11] = [
    "-debugger",
    "-help",
    "-init-file",
    "-login",
    "-noediting",
    "-noprofile",
    "-norc",
    "-posix",
    "-rcfile",
    "-restricted",
    "-verbose",
];

/// The letters of a flag of one sign (`-euo`).
fn letters(flag: &str) -> Option<&str> {
    let word = flag.starts_with("--") || WORDS.contains(&flag);
    flag.get(1..).filter(|_| !word)
}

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
    /// Flags whose value is code, not a file (`-e`); a flag of one dash
    /// holding one of `letters` is one too (`-lc`).
    code: &'static [&'static str],
    letters: &'static [char],
    /// Flags whose value is a file it runs too (`--require ./x.js`).
    files: &'static [&'static str],
    /// Such a value may be a package's name: only a path is a file.
    modules: bool,
    /// Flags with a value of their own.
    values: &'static [&'static str],
    /// Flags after which it reads its program from its input, or a module.
    stdin: &'static [&'static str],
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
    /// It is a shell that runs what it is fed: no word was its script.
    pub fed: bool,
}

impl Language {
    /// What the words `after` this language's `program` are.
    pub fn given(&self, program: &str, after: &[&Word]) -> Given {
        let mut uses = Vec::new();
        let mut rest = after;
        let mut started = self.subcommands.is_empty();
        let mut fed = self.shell;
        while let Some((word, more)) = rest.split_first() {
            let text = word.text.as_str();
            // To a shell `-` is as `--`: what follows is the script.
            if text == "-" && !self.shell {
                break;
            }
            if text.starts_with('-') || (text.starts_with('+') && self.shell) {
                let split = text.split_once('=');
                let (flag, value) = split.map_or((text, None), |(flag, it)| (flag, Some(it)));
                let takes = value.is_none() && self.takes_value(flag);
                if self.is_code(flag) {
                    // `-ceo pipefail 'code'`: the value stands first.
                    let more = more.get(usize::from(takes)..).unwrap_or_default();
                    uses.extend(self.code(program, more));
                    fed = false;
                    break;
                }
                if self.reads_input(flag) {
                    break;
                }
                if self.files.contains(&flag) {
                    uses.extend(self.flagged(word, value, more));
                }
                rest = more.get(usize::from(takes)..).unwrap_or_default();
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
                uses.push(self.runs((*word).clone()));
                uses.extend(names(more));
            }
            fed = self.shell && is_input(text);
            break;
        }
        Given { uses, fed }
    }

    fn runs(&self, word: Word) -> Use {
        match self.shell {
            true => Use::Script(word),
            false => Use::Runs(word),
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
            true => self.runs(file),
            false => Use::Names(file),
        })
    }

    fn takes_value(&self, flag: &str) -> bool {
        // `-euo pipefail`.
        let option = self.shell && letters(flag).is_some_and(|all| all.contains(['o', 'O']));
        option || self.files.contains(&flag) || self.values.contains(&flag)
    }

    fn is_code(&self, flag: &str) -> bool {
        self.code.contains(&flag) || letters(flag).is_some_and(|all| all.contains(self.letters))
    }

    fn reads_input(&self, flag: &str) -> bool {
        let shell = self.shell && letters(flag).is_some_and(|all| all.contains('s'));
        shell || self.stdin.contains(&flag)
    }
}

const SHELL: Language = Language {
    shell: true,
    code: &[],
    letters: &['c'],
    files: &["--rcfile", "--init-file", "-rcfile", "-init-file"],
    modules: false,
    values: &[],
    stdin: &[],
    subcommands: &[],
    named_only: false,
};

const PYTHON: Language = Language {
    shell: false,
    code: &[],
    letters: &['c'],
    files: &[],
    modules: false,
    values: &["-W", "-X", "-Q", "--check-hash-based-pycs"],
    stdin: &["-m"],
    subcommands: &[],
    named_only: false,
};

const NODE: Language = Language {
    shell: false,
    code: &["-e", "--eval", "-p", "--print"],
    letters: &[],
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
    stdin: &[],
    subcommands: &[],
    named_only: false,
};

const RUBY: Language = Language {
    shell: false,
    code: &["-e"],
    letters: &[],
    files: &[],
    modules: false,
    values: &["-I", "-r", "-C", "-E"],
    stdin: &[],
    subcommands: &[],
    named_only: false,
};

const PERL: Language = Language {
    shell: false,
    code: &["-e", "-E"],
    letters: &[],
    files: &[],
    modules: false,
    values: &["-I", "-M", "-m"],
    stdin: &[],
    subcommands: &[],
    named_only: false,
};

const DENO: Language = Language {
    shell: false,
    code: &[],
    letters: &[],
    files: &[],
    modules: false,
    values: &[
        "-c",
        "--config",
        "--import-map",
        "--lock",
        "--cert",
        "--location",
    ],
    stdin: &[],
    subcommands: &["run", "serve"],
    named_only: false,
};

const BUN: Language = Language {
    shell: false,
    code: &["-e", "--eval", "-p", "--print"],
    letters: &[],
    files: &["-r", "--preload"],
    modules: true,
    values: &["--cwd", "--env-file", "-c", "--config"],
    stdin: &[],
    subcommands: &["run"],
    named_only: true,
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
