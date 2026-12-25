//! What a program is given, its flags told from the rest. A flag not known
//! to stand alone is taken to have a value: a letter's text may be mistaken
//! for nothing at all, never for a name.

use crate::core::scan::Word;

/// Which flags of a program stand alone.
pub struct Alone {
    /// Of one letter each, which may be joined (`-fu`).
    pub letters: &'static str,
    pub words: &'static [&'static str],
}

pub struct Given<'a> {
    /// Without their dashes, each with its value.
    flags: Vec<(&'a str, Option<&'a str>)>,
    /// Everything that is no flag and no flag's value.
    pub rest: Vec<&'a str>,
}

impl<'a> Given<'a> {
    pub fn of(words: &'a [Word], alone: &Alone) -> Self {
        let words = words.iter().filter(|word| word.redirect.is_none());
        let mut words = words.map(|word| word.text.as_str()).peekable();
        let (mut flags, mut rest) = (Vec::new(), Vec::new());
        while let Some(word) = words.next() {
            if word == "--" {
                rest.extend(words);
                break;
            }
            let (flag, value) = match word.strip_prefix("--") {
                Some(long) => match long.split_once('=') {
                    Some((flag, value)) => (flag, Some(value)),
                    None if long.starts_with("no-") || alone.words.contains(&long) => {
                        flags.push((long, None));
                        continue;
                    }
                    None => (long, None),
                },
                None => match word.strip_prefix('-').filter(|short| !short.is_empty()) {
                    Some(short) => match joined(short, alone.letters, &mut flags) {
                        Some(last) => last,
                        None => continue,
                    },
                    None => {
                        rest.push(word);
                        continue;
                    }
                },
            };
            // What looks like a flag is one: the value was left out.
            let next = || words.next_if(|next| *next == "-" || !next.starts_with('-'));
            flags.push((flag, value.or_else(next)));
        }
        Self { flags, rest }
    }

    pub fn has(&self, names: &[&str]) -> bool {
        self.flags.iter().any(|(flag, _)| names.contains(flag))
    }

    pub fn values(&self, names: &'a [&'a str]) -> impl Iterator<Item = &'a str> {
        let named = self.flags.iter().filter(|(flag, _)| names.contains(flag));
        named.filter_map(|(_, value)| *value)
    }

    /// What is given of the flag the last time, as it is what counts.
    pub fn value(&self, names: &'a [&'a str]) -> Option<&'a str> {
        self.values(names).last()
    }
}

/// Puts the letters of `short` that stand alone into `flags`: the first that
/// does not, with what is joined to it as its value.
fn joined<'a>(
    short: &'a str,
    alone: &str,
    flags: &mut Vec<(&'a str, Option<&'a str>)>,
) -> Option<(&'a str, Option<&'a str>)> {
    for (at, letter) in short.char_indices() {
        let end = at + letter.len_utf8();
        if !alone.contains(letter) {
            let value = Some(&short[end..]).filter(|value| !value.is_empty());
            return Some((&short[at..end], value));
        }
        flags.push((&short[at..end], None));
    }
    None
}
