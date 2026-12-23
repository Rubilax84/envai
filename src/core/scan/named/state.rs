//! What the commands of a line leave those after them: the folder, and what
//! was set.
use super::assigned::Assigned;
use super::stands::{Cwd, expanded, is_relative, usual};
use super::{At, Lines};
use crate::core::scan::disk::Is;
use crate::core::scan::shell::Word;
use std::path::PathBuf;

/// How many other folders a line may still be in are looked in: of a hook,
/// which is told of past them, more than of a script, which may be long.
const BEFORE: [usize; 2] = [8, 4];

/// What the commands of a line before one leave it.
#[derive(Clone, Default)]
pub struct State {
    pub cwd: Cwd,
    /// The other folders it may be in: a `cd` in brackets, to the background
    /// or never come to leaves what follows where it was.
    before: Vec<Cwd>,
    /// The folder was gone to by a variable the line sets itself, or is one
    /// of too many.
    moved: bool,
    pub assigned: Assigned,
}

impl State {
    /// After a `cd` to `dir`.
    pub fn goes(&mut self, dir: Option<&Word>, at: &At) {
        let further = dir.is_some_and(|dir| is_relative(&dir.text));
        let set = match dir {
            Some(dir) => self.assigned.names(&dir.text),
            None => self.assigned.home(),
        };
        self.moved = set || self.moved && further;
        let to = gone_to(dir, &self.cwd, at);
        let from = std::mem::replace(&mut self.cwd, to);
        let each = self.before.iter().map(|cwd| gone_to(dir, cwd, at));
        let gone: Vec<Cwd> = each.collect();
        for cwd in std::iter::once(from).chain(gone) {
            self.may_be_in(cwd, at);
        }
    }

    fn may_be_in(&mut self, cwd: Cwd, at: &At) {
        if cwd == Cwd::Unknown || cwd == self.cwd || self.before.contains(&cwd) {
            return;
        }
        let [hook, script] = BEFORE;
        let most = match at.lines {
            Lines::Run => hook,
            Lines::Script | Lines::Shown => script,
        };
        match self.before.len() < most {
            true => self.before.push(cwd),
            false => self.moved = true,
        }
    }

    /// The other folders `word` may be in.
    pub fn before(&self, word: &Word) -> &[Cwd] {
        match is_relative(&word.text) {
            true => &self.before,
            false => &[],
        }
    }

    /// Whether `word` may name another file than it seems to: by what the
    /// line set.
    pub fn doubts(&self, word: &Word) -> bool {
        self.assigned.names(&word.text) || self.moved && is_relative(&word.text)
    }

    /// For the commands within the words of the line, any of which may run
    /// before the first `cd` or after the last.
    pub fn inside(self, at: &At) -> Self {
        let mut inside = Self {
            assigned: self.assigned,
            ..Self::default()
        };
        for cwd in std::iter::once(self.cwd).chain(self.before) {
            inside.may_be_in(cwd, at);
        }
        inside
    }
}

/// The folder `cd` goes to: home without a word.
fn gone_to(dir: Option<&Word>, cwd: &Cwd, at: &At) -> Cwd {
    let Some(dir) = dir else {
        return Cwd::At(at.bases.home.clone());
    };
    let Ok(text) = expanded(&dir.text, at) else {
        return Cwd::Unknown;
    };
    if dir.globbed {
        return Cwd::Unknown;
    }
    let path = PathBuf::from(&text);
    let candidates = match (path.is_absolute(), cwd) {
        (true, _) => vec![path],
        (false, Cwd::At(here)) => vec![here.join(&path)],
        (false, Cwd::Unknown) => return Cwd::Unknown,
        (false, Cwd::Usual) => usual(at).map(|base| base.join(&path)).collect(),
    };
    let there = candidates.iter().find_map(|path| at.disk.at(path));
    match there.filter(|there| there.is == Is::Folder) {
        Some(folder) => Cwd::At(folder.real.clone()),
        None => Cwd::Unknown,
    }
}
