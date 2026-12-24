//! One open bracket of the code, or the code itself: what was read in it, and
//! what of that is a value that is followed.

use std::ops::Range;

use super::calls::{Gives, What};

/// How many names a value may be given, one from another.
const NAMES: u8 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Value {
    pub what: What,
    /// How many more names it may be given.
    pub names: u8,
}

impl Value {
    pub fn new(what: What) -> Self {
        let names = NAMES;
        Self { what, names }
    }
}

/// What a part of the code in brackets is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Lines of code.
    Block,
    /// A value in brackets, a list, an object, quotes with code in them.
    Group,
    /// What a value is looked up by, and that value.
    Index(Option<Value>),
    /// The same with a colon in it: a part of the text (`key[:9]`).
    Slice(Option<Value>),
    /// What a call is given, and whether it does with it what is looked for.
    Call { gives: Gives, takes: bool },
    /// What is done with a value once it is there (`.then(...)`).
    Then(Value),
}

/// A name being set in a block, and what to.
#[derive(Debug, Default)]
pub struct Setting {
    pub name: Option<Range<usize>>,
    pub value: Option<Value>,
    /// `with ... as name`, where the name comes last.
    pub with: bool,
}

/// What was read last, as far as it says how to read what is next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Last {
    /// Nothing yet, in this bracket or of what the block says now.
    Start,
    Word(Range<usize>),
    /// Something that is a value: quoted text, a closed bracket.
    Value,
    /// A closed round bracket: a value, or what a function is given.
    Round,
    Dot,
    /// A sign that a value comes after.
    Sign,
    Arrow,
    /// The `as` of a `with`.
    As,
}

/// An open bracket, or the whole code.
#[derive(Debug)]
pub struct Frame {
    pub kind: Kind,
    /// Where it starts, with the name of what is called.
    pub at: usize,
    pub last: Last,
    /// The value being read, whole so far.
    pub now: Option<Value>,
    /// Where the name being read starts, with those before its dots.
    pub path: Option<usize>,
    /// What is read is only asked about (`!key`, `x in env`).
    pub asked: bool,
    /// What is read is the first after a bracket or a comma.
    pub first: bool,
    /// What is read is the first thing the block says, but for a `const`.
    pub leads: bool,
    /// Past a `for`, whose `in` goes through a value.
    pub each: bool,
    /// The value the bracket holds.
    pub held: Option<Value>,
    pub setting: Option<Setting>,
    /// The name a type stands after (`name: type = ...`).
    pub typed: Option<Range<usize>>,
    /// The last word a closed round bracket in it held.
    pub given: Option<Range<usize>>,
}

impl Frame {
    pub fn new(kind: Kind, at: usize) -> Self {
        Self {
            kind,
            at,
            last: Last::Start,
            now: None,
            path: None,
            asked: false,
            first: true,
            leads: false,
            each: false,
            held: None,
            setting: None,
            typed: None,
            given: None,
        }
    }

    pub fn is_block(&self) -> bool {
        self.kind == Kind::Block
    }

    /// Hands the value read to what the bracket holds or the name being set.
    /// Where a call that takes what is `wanted` is given it, says where the
    /// call starts.
    pub fn settle(&mut self, wanted: What) -> Option<usize> {
        self.path = None;
        let is_read = matches!(self.last, Last::Word(_) | Last::Value | Last::Round);
        let asked = is_read && std::mem::take(&mut self.asked);
        let value = self.now.take().filter(|_| !asked)?;
        let to = match &mut self.setting {
            Some(setting) => &mut setting.value,
            None => &mut self.held,
        };
        if to.is_none_or(|held| !held.what.is(wanted)) {
            *to = Some(value);
        }
        let takes = matches!(self.kind, Kind::Call { takes: true, .. });
        (takes && value.what.is(wanted)).then_some(self.at)
    }

    /// Leaves the value read: something else is made of it.
    pub fn drop_value(&mut self) {
        self.now = None;
        self.path = None;
    }

    /// Ends what the block was saying, and gives the name it set.
    pub fn finish(&mut self) -> Option<Setting> {
        self.typed = None;
        self.each = false;
        self.last = Last::Start;
        self.setting.take()
    }

    /// The name read last, with those before its dots.
    pub fn named(&self) -> Option<Range<usize>> {
        match &self.last {
            Last::Word(at) => Some(self.path.unwrap_or(at.start)..at.end),
            _ => None,
        }
    }

    /// What the closed bracket is as a value, `held` being what it holds.
    pub fn result(&self, held: Option<Value>) -> Option<Value> {
        let is_place = held.is_some_and(|it| it.what == What::Place);
        match self.kind {
            Kind::Group | Kind::Then(_) => held,
            Kind::Call { gives, .. } => match gives {
                Gives::Same => held,
                Gives::Held if is_place => Some(Value::new(What::Secret)),
                Gives::Answer => Some(Value::new(What::Fetched)),
                Gives::Client => Some(Value::new(What::Client)),
                Gives::Held | Gives::Other => None,
            },
            // A part of the environment is a variable of it.
            Kind::Slice(value) => value.filter(|it| it.what != What::Env),
            Kind::Block | Kind::Index(_) => None,
        }
    }
}
