//! Where a command starts its program: past the variables it is given, the
//! keywords before it, and the programs that only run another.

use super::super::shell::{Word, is_reserved};
use super::wrappers::{self, Wrapped};
use super::{Use, assignment};

/// Lines that hold no simple command to look into.
const NO_COMMAND: [&str; 3] = ["for", "case", "select"];
/// The variable that names a file a shell reads before it runs anything.
const SOURCED: &str = "BASH_ENV";

/// Where a command comes to, past what stands before its program.
pub enum Started<'a> {
    Program(Program<'a>),
    /// It is a command line, as text.
    Code(String),
    /// Words of no simple command.
    Words(&'a [&'a Word]),
    /// A shell that runs what it is fed (`sudo -s`).
    Shell,
    Nothing,
}

/// The program a command runs in the end.
pub struct Program<'a> {
    pub first: &'a Word,
    /// Its name, without a path.
    pub name: &'a str,
    pub after: &'a [&'a Word],
    /// It is given its last words by what the program that runs it reads.
    pub by_input: bool,
}

impl Program<'_> {
    /// The files it is given so, which no word of the line names.
    pub fn input(&self) -> Option<Use> {
        let unknown = || Word {
            globbed: true,
            ..self.first.clone()
        };
        self.by_input.then(|| Use::Script(unknown()))
    }
}

/// Where the command of these `words` starts; to `uses`, what the words
/// before it are.
pub fn started<'a>(words: &'a [&'a Word], uses: &mut Vec<Use>) -> Started<'a> {
    let mut rest = words;
    let mut by_input = false;
    while let Some((first, after)) = rest.split_first() {
        let name = first.text.as_str();
        if let Some((variable, value)) = assignment(name) {
            uses.push(assigned(variable, value, first));
            rest = after;
            continue;
        }
        if NO_COMMAND.contains(&name) {
            return Started::Words(rest);
        }
        let program = program_of(first);
        let Some(wrapped) = wrappers::of(program, after) else {
            // After `time`, which a shell knows itself, with its flags.
            if is_reserved(name) {
                rest = after;
                continue;
            }
            return Started::Program(Program {
                first,
                name: program,
                after,
                by_input,
            });
        };
        if name.contains('/') {
            uses.push(Use::Program((*first).clone()));
        }
        by_input |= wrappers::by_input(program);
        match wrapped {
            Wrapped::Rest(given, more) => {
                uses.extend(given.into_iter().filter_map(sourced));
                rest = more;
            }
            Wrapped::Code(code) => return Started::Code(code),
            Wrapped::Shell => return Started::Shell,
            Wrapped::Nothing => return Started::Words(after),
        }
    }
    Started::Nothing
}

/// The file `xargs` or `parallel` among `words` reads its lines from.
pub fn read_by_line(words: &[&Word]) -> Option<Word> {
    let file = |at: usize| match wrappers::value(&words[at].text, &["-a", "--arg-file"])? {
        Some(file) => Some(Word {
            text: file.to_owned(),
            ..words[at].clone()
        }),
        None => words.get(at + 1).map(|word| (*word).clone()),
    };
    let by_input = |word: &&Word| wrappers::by_input(program_of(word));
    let start = words.iter().position(by_input)?;
    (start + 1..words.len()).find_map(file)
}

/// The name of the program a word names, without a path.
fn program_of(word: &Word) -> &str {
    word.text.rsplit('/').next().unwrap_or(&word.text)
}

/// What the `value` a `variable` is given in `word` is.
fn assigned(variable: &str, value: &str, word: &Word) -> Use {
    let value = Word {
        text: value.to_owned(),
        ..word.clone()
    };
    match variable == SOURCED {
        true => Use::Script(value),
        false => Use::Names(value),
    }
}

/// The file `word` has each shell read first, where it sets that.
pub fn sourced(word: &Word) -> Option<Use> {
    let (name, value) = assignment(&word.text)?;
    (name == SOURCED).then(|| assigned(name, value, word))
}
