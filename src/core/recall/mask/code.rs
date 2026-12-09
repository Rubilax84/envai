//! Code as `source` reads it: a path of names joined by `.`, `?.` or `::`
//! (`process.env.API_KEY`, `std::env::var`), with calls, indexes and a
//! type's parameters after any name (`getpass("Password: ")`,
//! `os.environ["API_KEY"]`, `Option<&'a str>`), and a borrow before it
//! (`&`, `&'a `, `&mut `). Every read stops at a bound the caller gives, so
//! each attempt costs a constant.

/// Brackets code may hold: a call, an index, a type's parameters.
const BRACKETS: &[(u8, u8)] = &[(b'(', b')'), (b'[', b']'), (b'<', b'>')];

/// Past a borrow at `pos`: `&`, a lifetime and a blank (`&'a `), `mut `.
pub(super) fn borrow_end(bytes: &[u8], pos: usize, limit: usize) -> Option<usize> {
    if bytes.get(pos) != Some(&b'&') {
        return None;
    }
    let mut at = pos + 1;
    if bytes.get(at) == Some(&b'\'') {
        at = name_end(bytes, at + 1, limit)?;
        if bytes.get(at) != Some(&b' ') {
            return None;
        }
        at += 1;
    }
    if bytes[at..].starts_with(b"mut ") {
        at += 4;
    }
    Some(at)
}

/// What `read_code` read: where it ended, how many names and brackets.
pub(super) struct Read {
    pub(super) end: usize,
    pub(super) names: usize,
    pub(super) brackets: usize,
}

/// A path of names joined by `.`, `?.` or `::`, with brackets, `?` and `!`
/// after any name, from `pos`; none past `limit` or for no name at all.
pub(super) fn read_code(bytes: &[u8], pos: usize, limit: usize) -> Option<Read> {
    let mut read = Read {
        end: name_end(bytes, pos, limit)?,
        names: 1,
        brackets: 0,
    };
    loop {
        let at = read.end;
        let joint = [&b"?."[..], b"::", b"."]
            .into_iter()
            .find(|joint| bytes[at..].starts_with(joint));
        if let Some(joint) = joint
            && let Some(end) = name_end(bytes, at + joint.len(), limit)
        {
            read.end = end;
            read.names += 1;
        } else if let Some(&(open, close)) = BRACKETS.iter().find(|(o, _)| bytes.get(at) == Some(o))
        {
            read.end = bracket_end(bytes, at, limit, open, close)?;
            read.brackets += 1;
        } else if matches!(bytes.get(at), Some(b'?' | b'!')) && at < limit {
            read.end += 1;
        } else {
            return Some(read);
        }
    }
}

/// The end of a name (letters, digits, `_`, not a digit first) at `pos`.
pub(super) fn name_end(bytes: &[u8], pos: usize, limit: usize) -> Option<usize> {
    let first = *bytes.get(pos).filter(|_| pos < limit)?;
    if !(first.is_ascii_alphabetic() || first == b'_') {
        return None;
    }
    let len = bytes[pos..limit]
        .iter()
        .take_while(|&&b| b.is_ascii_alphanumeric() || b == b'_')
        .count();
    Some(pos + len)
}

/// Past the bracket `close` that matches the `open` at `pos`, on the same
/// line and before `limit`. Quoted text inside a call or an index is
/// passed over; a type's parameters hold names, `&`, `'`, `,`, `:` and
/// blanks only, a name first (`Option<&'a str>`, never `<2024>`).
fn bracket_end(bytes: &[u8], pos: usize, limit: usize, open: u8, close: u8) -> Option<usize> {
    let generic = open == b'<';
    if generic
        && !bytes
            .get(pos + 1)
            .is_some_and(|&b| b.is_ascii_alphabetic() || b == b'&')
    {
        return None;
    }
    let mut depth = 0usize;
    let mut at = pos;
    while at < limit {
        let b = bytes[at];
        match b {
            b'\n' | b'\r' => return None,
            b'"' | b'\'' if !generic => at = quoted_end(bytes, at, limit)?,
            _ if b == open => depth += 1,
            _ if b == close => {
                depth -= 1;
                if depth == 0 {
                    return Some(at + 1);
                }
            }
            _ if generic && !(b.is_ascii_alphanumeric() || b"_&', :".contains(&b)) => return None,
            _ => {}
        }
        at += 1;
    }
    None
}

/// The closing quote of the string the quote at `pos` opens, on its line.
fn quoted_end(bytes: &[u8], pos: usize, limit: usize) -> Option<usize> {
    let mark = bytes[pos];
    let mut at = pos + 1;
    while at < limit {
        match bytes[at] {
            b'\\' => at += 1,
            b'\n' | b'\r' => return None,
            b if b == mark => return Some(at),
            _ => {}
        }
        at += 1;
    }
    None
}
