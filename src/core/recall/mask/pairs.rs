//! Which two letters words often join: the pairs a word or a name is made
//! of (`th`, `in`, `er`), against those a random key holds as often as any
//! other (`qz`, `xj`, `vk`). The table is the 250 most frequent pairs of an
//! English word list together with the 250 most frequent in the words of
//! identifiers of open-source Rust code, 289 in all of the 676; a random
//! pair of letters is among them about two times in five, a word's about
//! nine in ten.

/// For each first letter `a` to `z`, the letters that follow it often.
const FOLLOWERS: [&[u8]; 26] = [
    b"abcdegiklmnprstuvxy",
    b"aeijloruy",
    b"acefhiklmorstuy",
    b"adeilorsuw",
    b"abcdefgilmnopqrstuvwxy",
    b"aefilorsu",
    b"aehilnorsuy",
    b"aeiortuy",
    b"abcdefgklmnoprstuvz",
    b"e",
    b"aei",
    b"adeilostuy",
    b"abeimopsuy",
    b"acdefgiklnopstuv",
    b"abcdefgiklmnoprstuvw",
    b"acdehikloprstuy",
    b"u",
    b"abcdefghiklmnoprstuvy",
    b"acehiklmnopstuvyz",
    b"acdehiloprstuy",
    b"abcdefgilmnprst",
    b"aeio",
    b"aeinor",
    b"it",
    b"aclmnprst",
    b"aeo",
];

/// The table as one set of bits a first letter: bit `b` of row `a`.
const COMMON: [u32; 26] = rows();

const fn rows() -> [u32; 26] {
    let mut rows = [0u32; 26];
    let mut a = 0;
    while a < 26 {
        let followers = FOLLOWERS[a];
        let mut n = 0;
        while n < followers.len() {
            rows[a] |= 1 << (followers[n] - b'a');
            n += 1;
        }
        a += 1;
    }
    rows
}

/// Whether words often join the letters `a` and `b`, in any case.
pub(super) fn is_common(a: u8, b: u8) -> bool {
    let (a, b) = (a.to_ascii_lowercase(), b.to_ascii_lowercase());
    a.is_ascii_lowercase()
        && b.is_ascii_lowercase()
        && COMMON[usize::from(a - b'a')] & (1 << (b - b'a')) != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_join_their_letters_in_common_pairs_and_keys_do_not() {
        for (a, b) in [(b't', b'h'), (b'I', b'n'), (b'e', b'R'), (b'q', b'u')] {
            assert!(is_common(a, b), "{}{}", a as char, b as char);
        }
        for (a, b) in [(b'q', b'z'), (b'X', b'j'), (b'v', b'k'), (b'u', b'q')] {
            assert!(!is_common(a, b), "{}{}", a as char, b as char);
        }
        assert!(!is_common(b'1', b'a'), "a digit is no letter");
        assert!(!is_common(b'a', b'_'), "nor a mark");
    }

    #[test]
    fn the_table_holds_289_pairs() {
        let pairs: u32 = COMMON.iter().map(|row| row.count_ones()).sum();
        assert_eq!(pairs, 289);
    }
}
