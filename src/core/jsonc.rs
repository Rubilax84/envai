//! A settings file people edit by hand: JSON with comments. One value is put
//! in or taken out, and everything else stays as it was written.

use std::ops::Range;

use anyhow::{Result, bail};

const UNREAD: &str = "it is not one JSON object";
const INDENT: &str = "\n    ";

struct Member {
    /// From the key to the end of the value.
    whole: Range<usize>,
    value: Range<usize>,
    /// Where the comma after it ends, if there is one.
    comma: Option<usize>,
    key: String,
}

struct Object {
    /// What is behind the opening brace.
    inside: usize,
    members: Vec<Member>,
}

/// The text under a key, None where there is none.
pub fn text_of(source: &str, key: &str) -> Result<Option<String>> {
    if source.trim().is_empty() {
        return Ok(None);
    }
    let object = Object::read(source)?;
    let Some(member) = object.only(key)? else {
        return Ok(None);
    };
    let value = &source[member.value.clone()];
    Ok(Some(
        serde_json::from_str(value).unwrap_or_else(|_| value.into()),
    ))
}

pub fn with_text(source: &str, key: &str, text: &str) -> Result<String> {
    let [quoted, name] = [text, key].map(|raw| serde_json::Value::from(raw).to_string());
    if source.trim().is_empty() {
        return Ok(format!("{{{INDENT}{name}: {quoted}\n}}\n"));
    }
    let object = Object::read(source)?;
    let mut changed = source.to_owned();
    if let Some(member) = object.only(key)? {
        changed.replace_range(member.value.clone(), &quoted);
        return Ok(changed);
    }
    let line = match object.members.first() {
        Some(first) => {
            let before = &source[object.inside..first.whole.start];
            let alone = before.trim().is_empty() && before.starts_with('\n');
            let indent = if alone { before } else { INDENT };
            format!("{indent}{name}: {quoted},")
        }
        None => format!("{INDENT}{name}: {quoted}\n"),
    };
    changed.insert_str(object.inside, &line);
    Ok(changed)
}

pub fn without(source: &str, key: &str) -> Result<String> {
    if source.trim().is_empty() {
        return Ok(source.into());
    }
    let object = Object::read(source)?;
    let Some(member) = object.only(key)? else {
        return Ok(source.into());
    };
    let end = member.comma.unwrap_or(member.whole.end);
    let cut_from = |start: usize| format!("{}{}", &source[..start], &source[end..]);
    let tidy = cut_from(source[..member.whole.start].trim_end().len());
    // A comment before it would swallow what follows on its own line.
    Ok(match Object::read(&tidy) {
        Ok(_) => tidy,
        Err(_) => cut_from(member.whole.start),
    })
}

impl Object {
    fn only(&self, key: &str) -> Result<Option<&Member>> {
        let mut found = self.members.iter().filter(|member| member.key == key);
        let first = found.next();
        if found.next().is_some() {
            bail!("it has {key} twice")
        }
        Ok(first)
    }

    fn read(source: &str) -> Result<Self> {
        let mut at = Cursor { source, at: 0 };
        at.skip_blank()?;
        at.take(b'{')?;
        let mut object = Self {
            inside: at.at,
            members: Vec::new(),
        };
        loop {
            at.skip_blank()?;
            if at.peek() == Some(b'}') {
                break;
            }
            let start = at.at;
            let key = at.string()?;
            at.skip_blank()?;
            at.take(b':')?;
            at.skip_blank()?;
            let value = at.value()?;
            object.members.push(Member {
                whole: start..value.end,
                value,
                comma: None,
                key: serde_json::from_str(key)?,
            });
            at.skip_blank()?;
            if at.peek() != Some(b',') {
                break;
            }
            at.at += 1;
            if let Some(member) = object.members.last_mut() {
                member.comma = Some(at.at);
            }
        }
        at.take(b'}')?;
        at.skip_blank()?;
        if at.peek().is_some() {
            bail!(UNREAD)
        }
        Ok(object)
    }
}

struct Cursor<'a> {
    source: &'a str,
    at: usize,
}

impl<'a> Cursor<'a> {
    fn rest(&self) -> &'a str {
        &self.source[self.at..]
    }

    fn peek(&self) -> Option<u8> {
        self.source.as_bytes().get(self.at).copied()
    }

    fn take(&mut self, expected: u8) -> Result<()> {
        if self.peek() != Some(expected) {
            bail!(UNREAD)
        }
        self.at += 1;
        Ok(())
    }

    fn skip_blank(&mut self) -> Result<()> {
        loop {
            let rest = self.rest();
            let blank = rest.len()
                - rest
                    .trim_start_matches(['\u{feff}', ' ', '\t', '\r', '\n'])
                    .len();
            self.at += blank;
            let rest = self.rest();
            if rest.starts_with("//") {
                self.at += rest.find('\n').unwrap_or(rest.len());
            } else if let Some(comment) = rest.strip_prefix("/*") {
                match comment.find("*/") {
                    Some(end) => self.at += end + 4,
                    None => bail!(UNREAD),
                }
            } else {
                return Ok(());
            }
        }
    }

    /// With its quotes.
    fn string(&mut self) -> Result<&'a str> {
        let start = self.at;
        self.take(b'"')?;
        loop {
            match self.peek() {
                None => bail!(UNREAD),
                Some(b'"') => break,
                Some(b'\\') => self.at += 2,
                Some(_) => self.at += 1,
            }
        }
        self.at += 1;
        match self.source.get(start..self.at) {
            Some(string) => Ok(string),
            None => bail!(UNREAD),
        }
    }

    fn value(&mut self) -> Result<Range<usize>> {
        let start = self.at;
        let mut depth = 0;
        loop {
            let Some(next) = self.peek() else {
                bail!(UNREAD)
            };
            match next {
                b'"' => drop(self.string()?),
                b'{' | b'[' => {
                    depth += 1;
                    self.at += 1;
                }
                b'}' | b']' if depth > 0 => {
                    depth -= 1;
                    self.at += 1;
                }
                b'/' if self.rest().starts_with("//") || self.rest().starts_with("/*") => {
                    if depth == 0 {
                        break;
                    }
                    self.skip_blank()?;
                    continue;
                }
                b',' | b'}' | b']' | b' ' | b'\t' | b'\r' | b'\n' if depth == 0 => break,
                _ => self.at += 1,
            }
            let whole = matches!(next, b'"' | b'}' | b']');
            if depth == 0 && whole {
                break;
            }
        }
        match self.at > start && self.source.is_char_boundary(self.at) {
            true => Ok(start..self.at),
            false => bail!(UNREAD),
        }
    }
}
