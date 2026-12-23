//! The flags of one sign, whose letters stand together (`-euo`), the last of
//! them with its value in the same word or the next (`-mjson.tool`).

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

/// What the letters of such flags mean to a program.
pub struct Letters {
    /// Its value is code (`-lc`, `-pe`).
    pub code: &'static [char],
    /// Its value is the name of a module (`-um`).
    pub module: &'static [char],
    /// It has a value of another kind, in the same word (`-i.bak`), or in
    /// the next where the program says so (`-I lib`).
    pub valued: &'static [char],
    /// So it has where a `:` stands after it, and else none (`-d:Trace`).
    pub by_colon: &'static [char],
}

/// The first of the letters of a flag that has a value.
pub enum Valued<'a> {
    /// Its value here, where it is no word of its own.
    Code(&'a str),
    Module,
    /// The letter, where nothing stands after it.
    Other(Option<char>),
}

impl Letters {
    pub const NONE: Self = Self {
        code: &[],
        module: &[],
        valued: &[],
        by_colon: &[],
    };

    pub fn valued_in<'a>(&self, flag: &'a str) -> Option<Valued<'a>> {
        let all = letters(flag)?;
        all.char_indices().find_map(|(at, letter)| {
            let value = &all[at + letter.len_utf8()..];
            let is = |known: &[char]| known.contains(&letter);
            match letter {
                _ if is(self.code) => Some(Valued::Code(value)),
                _ if is(self.module) => Some(Valued::Module),
                _ if is(self.valued) => Some(Valued::Other(value.is_empty().then_some(letter))),
                _ if is(self.by_colon) && value.contains(':') => Some(Valued::Other(None)),
                _ => None,
            }
        })
    }
}

/// The letters of a flag of one sign.
pub fn letters(flag: &str) -> Option<&str> {
    let word = flag.starts_with("--") || WORDS.contains(&flag);
    flag.get(1..).filter(|_| !word)
}
