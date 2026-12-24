//! Follows a value through code by the names it is given: what a name is set
//! to, what a call is given, and what comes back of it. Only the whole of a
//! value is followed: `env.PORT`, `len(key)` or `key == other` say nothing
//! of it. Nothing is known of the parts of a program that call each other.

use std::collections::HashMap;
use std::iter::Peekable;
use std::ops::Range;
use std::vec::IntoIter;

use super::calls::{self, Gives, What};
use super::frame::{Frame, Kind, Last, Setting, Value};
use super::tokens::{Bracket, Token, Tokens};

/// How deep brackets are told apart; those further in count as one.
const DEEP: usize = 256;

struct Reader<'a> {
    text: &'a str,
    lower: &'a str,
    /// Where the text names a file that holds a secret, in order.
    places: Peekable<IntoIter<usize>>,
    /// A secret, to be sent; or what was fetched, to be run.
    wanted: What,
    python: bool,
    names: HashMap<&'a str, Value>,
    /// The code itself, and the brackets open in it.
    frames: Vec<Frame>,
    /// How many brackets are open past the deepest told apart.
    deeper: usize,
    found: Vec<usize>,
}

/// Where in `part` of `text` each call starts that sends a secret, or runs
/// what was fetched, whichever is `wanted`. `lower` is the text in small
/// letters, `places` where it names files that hold secrets.
pub fn taken(
    text: &str,
    lower: &str,
    part: Range<usize>,
    places: Vec<usize>,
    wanted: What,
) -> Vec<usize> {
    let mut tokens = Tokens::of(text, part.clone());
    let mut reader = Reader {
        text,
        lower,
        places: places.into_iter().peekable(),
        wanted,
        python: tokens.is_python(),
        names: HashMap::new(),
        frames: vec![Frame::new(Kind::Block, part.start)],
        deeper: 0,
        found: Vec::new(),
    };
    while let Some(token) = tokens.next() {
        match token {
            Token::Word(at) => reader.word(at),
            Token::Text(at) => reader.quoted(&at),
            Token::Sign(at) => reader.sign(at),
            Token::Open(bracket) => reader.open(bracket, tokens.at()),
            Token::Close(bracket) => reader.close(bracket, tokens.at()),
            Token::Line => reader.line(tokens.next_sign()),
        }
    }
    reader.found
}

impl<'a> Reader<'a> {
    fn top(&mut self) -> &mut Frame {
        self.frames.last_mut().expect("the code itself stays open")
    }

    /// Hands the value read to what it stands in.
    fn settle(&mut self) {
        let wanted = self.wanted;
        let taken = self.top().settle(wanted);
        self.found.extend(taken);
    }

    /// Ends what the block was saying: the name it set is known from here.
    fn finish(&mut self) {
        self.settle();
        let Some(setting) = self.top().finish() else {
            return;
        };
        let Some(name) = setting.name else { return };
        // A file opened by `with` is read under one more name.
        let used = u8::from(!setting.with);
        let value = setting.value.filter(|value| value.names >= used);
        self.set(name, value.map(|it| (it.what, it.names - used)));
    }

    fn set(&mut self, name: Range<usize>, value: Option<(What, u8)>) {
        let name = &self.text[name];
        match value {
            Some((what, names)) => self.names.insert(name, Value { what, names }),
            None => self.names.remove(name),
        };
    }

    fn word(&mut self, at: Range<usize>) {
        let (text, lower) = (self.text, self.lower);
        let word = &lower[at.clone()];
        let top = self.top();
        match (&top.last, word) {
            (Last::Dot, _) => return self.member(at),
            (Last::As, _) => {
                if let Some(setting) = &mut top.setting {
                    setting.name = Some(at);
                }
                top.last = Last::Value;
                return;
            }
            (_, "in") if std::mem::take(&mut top.each) => self.settle(),
            (_, "in" | "is" | "instanceof") => {
                self.top().drop_value();
                self.top().asked = true;
                self.top().last = Last::Sign;
                return;
            }
            (_, "and") => self.top().drop_value(),
            _ => self.settle(),
        }
        let known = match word {
            "environ" => Some(Value::new(What::Env)),
            _ => self.names.get(&text[at.clone()]).copied(),
        };
        let wanted = self.wanted;
        let top = self.top();
        top.leads = match &top.last {
            Last::Start => true,
            Last::Word(before) => {
                matches!(&lower[before.clone()], "const" | "let" | "var")
            }
            _ => false,
        };
        if top.is_block() && word == "with" {
            let with = true;
            top.setting = Some(Setting {
                with,
                ..Setting::default()
            });
        }
        if word == "as" && top.setting.as_ref().is_some_and(|it| it.with) {
            top.last = Last::As;
            return;
        }
        // Handed over by name: `.then(eval)`.
        let is_run = matches!(top.kind, Kind::Then(value) if value.what == wanted)
            && wanted == What::Fetched
            && calls::runs(word, &text[at.clone()]);
        top.each |= word == "for";
        top.asked |= matches!(word, "not" | "typeof");
        top.now = known;
        top.path = Some(at.start);
        top.last = match word {
            "not" | "typeof" => Last::Sign,
            _ => Last::Word(at),
        };
        if is_run {
            let at = top.at;
            self.found.push(at);
        }
    }

    /// A name after a dot.
    fn member(&mut self, at: Range<usize>) {
        let (text, lower) = (self.text, self.lower);
        let path = self.top().path.unwrap_or(at.start)..at.end;
        let named = match &lower[path.clone()] {
            "os.environ" | "process.env" => Some(Value::new(What::Env)),
            _ => self.names.get(&text[path]).copied(),
        };
        let name = &lower[at.clone()];
        let top = self.top();
        top.now = named.or_else(|| {
            let value = top.now?;
            match calls::member(value.what, name)? {
                what if what == value.what => Some(value),
                what => Some(Value::new(what)),
            }
        });
        top.last = Last::Word(at);
    }

    fn quoted(&mut self, at: &Range<usize>) {
        self.settle();
        let now = self.place_in(at);
        let top = self.top();
        top.now = now;
        top.last = Last::Value;
    }

    /// The file of a secret, where one is named in the quotes at `at`.
    fn place_in(&mut self, at: &Range<usize>) -> Option<Value> {
        while self.places.next_if(|place| *place < at.start).is_some() {}
        let place = self.places.next_if(|place| *place < at.end);
        place.map(|_| Value::new(What::Place))
    }

    fn sign(&mut self, at: Range<usize>) {
        let sign = &self.text[at.clone()];
        let named = self.top().named();
        let is_block = self.top().is_block();
        match sign {
            "." | "?." => {
                let top = self.top();
                top.path.get_or_insert(at.start);
                top.last = Last::Dot;
                return;
            }
            "=" | ":=" => {
                self.top().drop_value();
                let top = self.top();
                // `a += b` sets nothing anew.
                if is_block && top.setting.is_none() {
                    let name = top.typed.take().or(named);
                    top.setting = Some(Setting {
                        name,
                        ..Setting::default()
                    });
                }
            }
            "=>" => {
                self.top().drop_value();
                let name = named.or_else(|| self.top().given.take());
                self.declare(name);
                self.top().last = Last::Arrow;
                return;
            }
            ":" => return self.colon(named),
            "?" | "&&" => self.top().drop_value(),
            "==" | "===" | "!=" | "!==" | "<" | ">" | "<=" | ">=" => {
                self.top().drop_value();
                self.top().asked = true;
            }
            // After a value it only tells TypeScript that there is one.
            "!" if matches!(self.top().last, Last::Word(_) | Last::Value | Last::Round) => return,
            "!" => self.top().asked = true,
            "," => {
                let with = self.top().setting.as_ref().is_some_and(|it| it.with);
                match is_block && self.top().setting.is_some() {
                    true => self.finish(),
                    false => self.settle(),
                }
                // Python's `a, b = value` gives each name a piece of it: what
                // follows is set under no name.
                let is_python = self.python;
                let top = self.top();
                let shares = is_python && is_block && !top.each;
                top.first = true;
                top.setting = (with || shares).then(|| Setting {
                    with,
                    ..Setting::default()
                });
                top.last = Last::Sign;
                return;
            }
            ";" if is_block => return self.finish(),
            _ => self.settle(),
        }
        self.top().first = false;
        self.top().last = Last::Sign;
    }

    /// After the name of a type or of a part of an object, before what a
    /// `with` or an `if` does, or between two values to choose from.
    fn colon(&mut self, named: Option<Range<usize>>) {
        let top = self.top();
        let is_name = top.first && named.is_some();
        if !top.is_block() {
            if let Kind::Index(value) = top.kind {
                top.kind = Kind::Slice(value);
            }
            match is_name {
                true => self.top().drop_value(),
                false => self.settle(),
            }
            self.top().first = false;
            self.top().last = Last::Sign;
            return;
        }
        match &top.setting {
            Some(setting) if setting.with => self.finish(),
            Some(_) => {
                self.settle();
                self.top().last = Last::Sign;
            }
            None => {
                self.top().drop_value();
                let lower = self.lower;
                let is_name = |it: &Range<usize>| !calls::is_keyword(&lower[it.clone()]);
                let top = self.top();
                top.typed = named.filter(is_name).filter(|_| top.leads);
                top.last = Last::Start;
            }
        }
    }

    /// Gives a value the name it is known by in what is done with it.
    fn declare(&mut self, name: Option<Range<usize>>) {
        if let (Kind::Then(value), Some(name)) = (self.top().kind, name) {
            self.set(name, Some((value.what, value.names)));
        }
    }

    fn open(&mut self, bracket: Bracket, at: usize) {
        if self.frames.len() == DEEP {
            self.settle();
            self.deeper += 1;
            return;
        }
        let lower = self.lower;
        let named = self.top().named();
        let is_keyword = named
            .as_ref()
            .is_some_and(|it| calls::is_keyword(&lower[it.clone()]));
        let top = self.top();
        let is_after_value = match top.last {
            Last::Word(_) => !is_keyword,
            Last::Value | Last::Round => true,
            _ => false,
        };
        let (kind, at) = match bracket {
            Bracket::Round if is_after_value => self.call(named),
            Bracket::Square if is_after_value => {
                let value = self.top().now;
                self.top().drop_value();
                (Kind::Index(value), at)
            }
            Bracket::Curly if self.starts_block(is_after_value) => {
                if self.top().last == Last::Round {
                    let name = self.top().given.take();
                    self.declare(name);
                }
                self.settle();
                (Kind::Block, at)
            }
            _ => {
                self.settle();
                (Kind::Group, at)
            }
        };
        self.frames.push(Frame::new(kind, at));
    }

    /// Whether a curly bracket here holds lines of code, not a value.
    fn starts_block(&mut self, is_after_value: bool) -> bool {
        let lower = self.lower;
        let top = self.top();
        match &top.last {
            Last::Arrow => true,
            Last::Start => top.is_block(),
            Last::Word(at) => {
                is_after_value || matches!(&lower[at.clone()], "else" | "try" | "finally")
            }
            _ => is_after_value,
        }
    }

    /// The bracket of a call of what is `named`, or of a value.
    fn call(&mut self, named: Option<Range<usize>>) -> (Kind, usize) {
        let (text, lower, wanted) = (self.text, self.lower, self.wanted);
        let top = self.top();
        let gives = Gives::Other;
        let takes = false;
        let other = Kind::Call { gives, takes };
        let Some(path) = named else {
            top.now = None;
            return (other, top.at);
        };
        let called = &lower[path.clone()];
        // Python has no `fetch`: one there is a function of the script.
        let is_own = self.python && called == "fetch";
        let top = self.top();
        let is_member = called.contains('.');
        if is_member
            && calls::is_then(called)
            && let Some(value) = top.now.take()
        {
            return (Kind::Then(value), path.start);
        }
        let client = top.now.filter(|it| it.what == What::Client);
        if let Some(gives) = client.and_then(|_| calls::of_client(called)) {
            top.now = None;
            let takes = wanted == What::Secret;
            return (Kind::Call { gives, takes }, path.start);
        }
        if is_member && top.now.is_some() {
            // `key.strip()`: the value stays what it was.
            return (other, path.start);
        }
        top.now = None;
        let takes = match wanted {
            What::Secret => calls::sends(called),
            What::Fetched => calls::runs(called, &text[path.clone()]),
            _ => false,
        };
        let gives = calls::gives(called);
        match is_own {
            true => (other, path.start),
            false => (Kind::Call { gives, takes }, path.start),
        }
    }

    fn close(&mut self, bracket: Bracket, end: usize) {
        if self.deeper > 0 {
            self.settle();
            self.deeper -= 1;
            return;
        }
        match self.top().is_block() {
            true => self.finish(),
            false => self.settle(),
        }
        if self.frames.len() == 1 {
            return;
        }
        let Some(closed) = self.frames.pop() else {
            return;
        };
        let mut held = closed.held;
        if bracket == Bracket::Quote && held.is_none() {
            held = self.place_in(&(closed.at..end));
        }
        let result = closed.result(held);
        let is_call = matches!(closed.kind, Kind::Call { .. });
        let top = self.top();
        top.now = match is_call {
            true => result.or(top.now),
            false => result,
        };
        top.path = None;
        top.last = match bracket {
            Bracket::Round => Last::Round,
            _ => Last::Value,
        };
        top.given = match closed.last {
            Last::Word(at) if closed.first => Some(at),
            _ => None,
        };
    }

    /// The end of a line, which ends what a block says, unless it goes on
    /// after it with `next`.
    fn line(&mut self, next: Option<char>) {
        let goes_on = next.is_some_and(|next| matches!(next, '.' | '?' | ':' | '&' | '|' | '+'));
        let top = self.top();
        let is_open = matches!(top.last, Last::Sign | Last::Dot | Last::Arrow);
        if top.is_block() && !goes_on && !is_open {
            self.finish();
        }
    }
}
