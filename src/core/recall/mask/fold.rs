//! The ASCII a name shows when it is written another way: in full-width
//! forms (`ｐａｓｓｗｏｒｄ`), or with a Cyrillic or Greek letter drawn as a
//! Latin one (`pаssword`, its `а` Cyrillic). Names are matched on what
//! they show (`names`); the text printed keeps what was written.

use std::ops::RangeInclusive;

/// The full-width forms of ASCII's `!` to `~`, and how far above it they
/// stand.
const FULL_WIDTH: RangeInclusive<char> = '\u{FF01}'..='\u{FF5E}';
const FULL_WIDTH_OFFSET: u32 = 0xFEE0;

/// Letters of other alphabets drawn as a Latin one.
const LOOK_ALIKES: &[(char, char)] = &[
    // Cyrillic.
    ('а', 'a'),
    ('е', 'e'),
    ('о', 'o'),
    ('р', 'p'),
    ('с', 'c'),
    ('у', 'y'),
    ('х', 'x'),
    ('і', 'i'),
    ('ѕ', 's'),
    ('ј', 'j'),
    ('к', 'k'),
    ('А', 'A'),
    ('В', 'B'),
    ('Е', 'E'),
    ('К', 'K'),
    ('М', 'M'),
    ('Н', 'H'),
    ('О', 'O'),
    ('Р', 'P'),
    ('С', 'C'),
    ('Т', 'T'),
    ('Х', 'X'),
    ('І', 'I'),
    ('Ѕ', 'S'),
    // Greek.
    ('α', 'a'),
    ('ο', 'o'),
    ('ρ', 'p'),
    ('ι', 'i'),
    ('κ', 'k'),
    ('ν', 'v'),
    ('Α', 'A'),
    ('Β', 'B'),
    ('Ε', 'E'),
    ('Ζ', 'Z'),
    ('Η', 'H'),
    ('Ι', 'I'),
    ('Κ', 'K'),
    ('Μ', 'M'),
    ('Ν', 'N'),
    ('Ο', 'O'),
    ('Ρ', 'P'),
    ('Τ', 'T'),
    ('Χ', 'X'),
];

/// The ASCII character `c` shows, if it is written another way.
pub(super) fn ascii_of(c: char) -> Option<char> {
    if FULL_WIDTH.contains(&c) {
        return char::from_u32(c as u32 - FULL_WIDTH_OFFSET);
    }
    LOOK_ALIKES
        .iter()
        .find(|(other, _)| *other == c)
        .map(|&(_, latin)| latin)
}

/// What `word` shows in ASCII: none when it is ASCII already or holds a
/// character that shows none (`пароль` stays a word of its own alphabet).
pub(super) fn to_ascii(word: &str) -> Option<String> {
    if word.is_ascii() {
        return None;
    }
    word.chars()
        .map(|c| if c.is_ascii() { Some(c) } else { ascii_of(c) })
        .collect()
}
