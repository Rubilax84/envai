//! What `make` is told to read by name: a file whose recipes are a shell's
//! lines. The one it finds by itself is no word of a command.

use super::super::shell::Word;
use super::language::Given;
use super::runner::Runner;
use super::{Use, is_input};

/// The letters of its flags that take a value.
const VALUES: [char; 6] = ['f', 'C', 'I', 'o', 'W', 'E'];

/// The bytes of a folder's name past which no other is put after it: no
/// path is longer.
const LONGEST: usize = 4096;

/// What the words `after` it are.
pub fn given(after: &[&Word]) -> Given {
    let mut files = Vec::new();
    let mut folder: Option<Word> = None;
    let mut rest = after;
    while let Some((word, more)) = rest.split_first() {
        rest = more;
        if word.text == "--" {
            break;
        }
        let Some((letter, here)) = flag(&word.text) else {
            continue;
        };
        let value = match here {
            Some(value) => Word {
                text: value.to_owned(),
                ..(*word).clone()
            },
            None => {
                let Some((value, more)) = more.split_first() else {
                    break;
                };
                rest = more;
                (*value).clone()
            }
        };
        match letter {
            'f' => files.push(value),
            'C' => folder = Some(within(folder.as_ref(), value)),
            _ => {}
        }
    }
    let (input, files): (Vec<Word>, Vec<Word>) = files
        .into_iter()
        .partition(|file| file.text == "-" || is_input(&file.text));
    let files = files.into_iter().map(|file| within(folder.as_ref(), file));
    Given {
        uses: files.map(|file| Use::Runs(file, Runner::MAKE)).collect(),
        fed: (!input.is_empty()).then_some(Runner::MAKE),
    }
}

/// The letter of the flag with a value in `text`, and the value where it
/// stands in the same word.
fn flag(text: &str) -> Option<(char, Option<&str>)> {
    if text.starts_with("--") {
        let split = text.split_once('=');
        let (name, value) = split.map_or((text, None), |(name, value)| (name, Some(value)));
        let letter = match name {
            "--file" | "--makefile" => 'f',
            "--directory" => 'C',
            _ => return None,
        };
        return Some((letter, value));
    }
    let letters = text.strip_prefix('-')?;
    let at = letters.find(VALUES)?;
    let value = &letters[at + 1..];
    let letter = letters[at..].chars().next()?;
    Some((letter, (!value.is_empty()).then_some(value)))
}

/// `file` as it is named from the folder that `make` goes to first. Past
/// `LONGEST` it is not known.
fn within(folder: Option<&Word>, file: Word) -> Word {
    let Some(folder) = folder.filter(|_| !file.text.starts_with(['/', '~', '$'])) else {
        return file;
    };
    if folder.text.len() > LONGEST {
        return Word {
            globbed: true,
            ..folder.clone()
        };
    }
    Word {
        text: format!("{}/{}", folder.text, file.text),
        globbed: folder.globbed || file.globbed,
        ..file
    }
}

#[cfg(test)]
mod tests {
    use super::super::fed::plain;
    use super::*;
    use crate::core::scan::shell;

    /// The files the command `line` has `make` read, and whether each holds
    /// a pattern.
    fn files(line: &str) -> Vec<(String, bool)> {
        let parsed = shell::parse(line);
        let words: Vec<&Word> = plain(&parsed.commands[0]).collect();
        let uses = given(&words[1..]).uses.into_iter();
        let files = uses.map(|each| match each {
            Use::Runs(word, Runner::MAKE) => (word.text, word.globbed),
            other => panic!("{other:?}"),
        });
        files.collect()
    }

    #[test]
    fn a_file_is_named_from_the_folder_gone_to_unless_it_says_its_own() {
        for (line, file, globbed) in [
            ("make -f a", "a", false),
            ("make -C d -f a", "d/a", false),
            ("make -C d -C e -f a", "d/e/a", false),
            ("make -C d -C /e -f a", "/e/a", false),
            ("make -C d -f /a", "/a", false),
            ("make -C d -f ~/a", "~/a", false),
            ("make -C d -f $X/a", "$X/a", false),
            ("make -C d* -f a", "d*/a", true),
            ("make -C d -f a*", "d/a*", true),
        ] {
            assert_eq!(files(line), [(file.to_owned(), globbed)], "{line}");
        }
    }

    #[test]
    fn a_folders_name_grows_no_longer_than_a_path_may_be() {
        let line = format!("make {}-f a -f b", "-C d ".repeat(LONGEST));
        let found = files(&line);
        assert_eq!(found.len(), 2);
        for (file, globbed) in found {
            assert!(file.len() <= LONGEST + 2, "{}", file.len());
            assert!(globbed, "not known");
        }
    }
}
