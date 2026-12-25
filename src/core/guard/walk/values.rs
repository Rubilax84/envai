//! What the names of a call hold, as far as its words tell: what they were
//! set to, and what a `for` gives them in turn.

use std::collections::HashMap;
use std::path::Path;

use crate::core::scan::Word;
use crate::core::scan::piped::is_put_in;

pub(super) const VALUES: usize = 128;
pub(super) const VALUE_BYTES: usize = 512;
/// How much longer than it was a text may grow by the values put in it.
pub(super) const TOLD_BYTES: usize = 16 * 1024;

pub struct Values {
    known: HashMap<String, String>,
    /// What a `for` gives a name in turn, all of it, where it is written out;
    /// none for a name that was given something not known.
    turns: HashMap<String, Option<String>>,
}

impl Values {
    pub fn new(home: &Path) -> Self {
        let home = home.to_string_lossy().into_owned();
        Self {
            known: HashMap::from([("HOME".to_owned(), home)]),
            turns: HashMap::new(),
        }
    }

    pub fn known(&self, name: &str) -> Option<&str> {
        self.known.get(name).map(String::as_str)
    }

    /// `name` is given `value`; where that does not `last`, as in a subshell,
    /// what it holds is not known any more.
    pub fn set(&mut self, name: &str, value: &str, lasts: bool) {
        let value = self.told(value);
        let room = self.known.len() < VALUES || self.known.contains_key(name);
        match lasts && room && value.len() <= VALUE_BYTES {
            true => _ = self.known.insert(name.to_owned(), value),
            false => self.forget(name),
        }
    }

    /// A name a `for` gives `values` to. After a subshell it is again what
    /// it was, so one that was given something before is not known then.
    pub fn turn(&mut self, name: &str, values: &[Word], lasts: bool) {
        let is_first = !self.known.contains_key(name) && !self.turns.contains_key(name);
        let values: Vec<&str> = values.iter().map(|word| word.text.as_str()).collect();
        let values = values.join(" ");
        let is_plain = !values.contains(['$', '`', '\'', '"', '\\', '\n', '*', '?', '[']);
        self.forget(name);
        if is_plain && values.len() <= VALUE_BYTES && (lasts || is_first) {
            self.keep_turn(name, Some(values));
        }
    }

    /// `name` holds something that is not known.
    pub fn forget(&mut self, name: &str) {
        self.known.remove(name);
        self.keep_turn(name, None);
    }

    fn keep_turn(&mut self, name: &str, values: Option<String>) {
        if self.turns.len() < VALUES || self.turns.contains_key(name) {
            self.turns.insert(name.to_owned(), values);
        }
    }

    /// `text` with everything the shell puts in it put in, a name a `for`
    /// goes over with all it is given; none where some of it is not known.
    pub fn whole(&self, text: &str) -> Option<String> {
        let mut told = self.told(text);
        let mut from = 0;
        while let Some(at) = told[from..].find('$').map(|at| from + at) {
            let next = told[at + 1..].chars().next();
            if !next.is_some_and(is_put_in) {
                from = at + 1;
                continue;
            }
            let (name, after) = named(&told[at..]);
            let values = self.turns.get(name)?.as_ref()?;
            let end = told.len() - after.len();
            told.replace_range(at..end, values);
            from = at + values.len();
        }
        (!told.contains('`') && told.len() <= text.len() + TOLD_BYTES).then_some(told)
    }

    /// `text` with each name it holds put in its value, once; a name nobody
    /// gave a value here stays.
    pub fn told(&self, text: &str) -> String {
        let mut told = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(at) = rest.find('$') {
            told.push_str(&rest[..at]);
            rest = &rest[at..];
            let (name, after) = named(rest);
            let room = told.len() < text.len() + TOLD_BYTES;
            match self.known.get(name).filter(|_| room) {
                Some(value) => told.push_str(value),
                None => told.push_str(&rest[..rest.len() - after.len()]),
            }
            rest = after;
        }
        told.push_str(rest);
        told
    }
}

/// The name `text`, which starts at a `$`, puts in, and what comes after it.
fn named(text: &str) -> (&str, &str) {
    let rest = &text[1..];
    let end = |text: &str| {
        text.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(text.len())
    };
    if let Some(inside) = rest.strip_prefix('{') {
        let (name, after) = inside.split_at(end(inside));
        if let Some(after) = after.strip_prefix('}') {
            return (name, after);
        }
        return ("", rest);
    }
    rest.split_at(end(rest))
}
