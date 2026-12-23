//! The grammar of a command line above its words: which of what stands
//! between two separators is a command, and which a part of a condition
//! (`[[ a && $B == 1 ]]`), a sum (`(( $A > 1 ))`), a list (`x=(a b)`) or a
//! pattern of a `case`.
//! Told of the words and the separators in order, it reads no characters
//! itself. Where a block never ends as it must, what was in it is commands
//! after all: no shell would have read it as a block.

use super::pipes::{Pipe, Pipes};

/// What a simple command of a line is to the shell that runs the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// Runs.
    Command,
    /// A part of a condition or a sum: its first word is a value. A shell
    /// without them runs it as a command.
    Condition,
    /// A part of `[[ a && b ]]` that such a shell does not come to either:
    /// it finds no `[[`, and what follows an `&&` waits for that.
    Guarded,
    /// A pattern, a word of a list, or the text of a here document: never
    /// runs.
    Text,
}

/// Words that leave the next one the first of a command.
const RESERVED: [&str; 10] = [
    "!", "{", "if", "then", "do", "else", "elif", "while", "until", "time",
];

/// Whether a command starts after `word` as it does at a line's start.
pub fn is_reserved(word: &str) -> bool {
    RESERVED.contains(&word)
}

/// How a word stands in a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Written {
    /// With no quote or escape: it may be a keyword.
    Plain,
    Quoted,
    /// As what a redirection names.
    Target,
}

/// A separator of commands, and the characters around it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Mark {
    pub c: char,
    /// The separator right before it, with nothing between.
    pub before: Option<char>,
    /// It is written right after a name and a `=`.
    pub list: bool,
    /// The character after it.
    pub next: Option<char>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Within {
    Commands,
    /// `[[ ... ]]`, with this many `(` open; `joined` where the last thing
    /// was an operator, after which a line may end; `reached` where a shell
    /// without `[[` may come to what follows.
    Test {
        open: usize,
        joined: bool,
        reached: bool,
    },
    /// `(( ... ))`, with this many `(` open, its own two among them.
    Sum {
        open: usize,
    },
    /// `x=( ... )`, whose lines hold nothing but words.
    List,
    /// The patterns of a `case`; `first` where the next word may be `esac`.
    Pattern {
        first: bool,
    },
}

/// Where in a command the next word stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Start,
    AfterFor,
    /// What a `case` tells apart.
    CaseWord,
    CaseIn,
    Inside,
}

#[derive(Debug)]
pub(super) struct Blocks {
    within: Within,
    place: Place,
    /// A `!` stands before the command, and turns its failure.
    negated: bool,
    /// How many `case` are open.
    cases: usize,
    /// How many `(` of commands are open.
    open: usize,
    /// What each command ended so far is.
    parts: Vec<Part>,
    /// The first of them in the block open now.
    since: usize,
    /// What the command read now is.
    current: Part,
    /// How the commands are joined.
    pipes: Pipes,
}

impl Blocks {
    pub fn new() -> Self {
        Self {
            within: Within::Commands,
            place: Place::Start,
            negated: false,
            cases: 0,
            open: 0,
            parts: Vec::new(),
            since: 0,
            current: Part::Command,
            pipes: Pipes::default(),
        }
    }

    /// Whether `<`, `>` and `#` are signs of a sum here.
    pub fn in_sum(&self) -> bool {
        matches!(self.within, Within::Sum { .. })
    }

    /// Whether every `(` of commands is closed.
    pub fn is_closed(&self) -> bool {
        self.open == 0 && self.within == Within::Commands
    }

    /// A word ended: the `first` of its command or not.
    pub fn word(&mut self, text: &str, first: bool, written: Written) {
        self.pipes.word(text, written);
        let plain = written == Written::Plain;
        if first {
            self.current = match self.within {
                Within::Commands => Part::Command,
                Within::Test { reached: false, .. } => Part::Guarded,
                Within::Test { .. } | Within::Sum { .. } => Part::Condition,
                Within::List | Within::Pattern { .. } => Part::Text,
            };
        }
        match &mut self.within {
            Within::Commands => self.command_word(text, plain),
            Within::Test { joined, .. } => match plain && text == "]]" {
                true => self.leave(),
                false => *joined = false,
            },
            Within::Sum { .. } | Within::List => {}
            Within::Pattern { first } => match plain && *first && text == "esac" {
                true => {
                    self.cases -= 1;
                    self.leave();
                    self.pipes.word(text, written);
                }
                false => *first = false,
            },
        }
    }

    fn command_word(&mut self, text: &str, plain: bool) {
        self.place = match (self.place, text) {
            (Place::Start, text) if plain && is_reserved(text) => {
                self.negated |= text == "!";
                Place::Start
            }
            (Place::Start, "[[") if plain => {
                self.enter(Within::Test {
                    open: 0,
                    joined: false,
                    reached: self.negated,
                });
                Place::Inside
            }
            (Place::Start, "for") if plain => Place::AfterFor,
            (Place::Start, "case") if plain => Place::CaseWord,
            (Place::Start, "esac") if plain => {
                self.cases = self.cases.saturating_sub(1);
                Place::Inside
            }
            (Place::CaseWord, _) => Place::CaseIn,
            (Place::CaseIn, "in") if plain => {
                self.cases += 1;
                self.enter(Within::Pattern { first: true });
                Place::Inside
            }
            _ => Place::Inside,
        };
    }

    /// The command read now ended, and is kept.
    pub fn ended(&mut self) {
        self.parts.push(self.current);
        self.pipes.ended();
    }

    /// A separator, after the command before it ended.
    pub fn mark(&mut self, mark: Mark) {
        let same = [mark.before, mark.next].contains(&Some(mark.c));
        self.pipes.mark(mark.c, !same);
        match (&mut self.within, mark.c) {
            (Within::Commands, _) => self.command_mark(mark),
            (
                Within::Test {
                    open,
                    joined,
                    reached,
                },
                '(',
            ) => (*open, *joined, *reached) = (*open + 1, true, true),
            (Within::Test { open, joined, .. }, ')') if *open > 0 => {
                (*open, *joined) = (*open - 1, false);
            }
            (
                Within::Test {
                    joined, reached, ..
                },
                '|',
            ) => (*joined, *reached) = (true, true),
            (Within::Test { joined, .. }, '&')
                if mark.next == Some('&') || mark.before == Some('&') =>
            {
                *joined = true;
            }
            (Within::Test { joined: true, .. }, '\n') => {}
            (Within::Sum { open }, '(') => *open += 1,
            (Within::Sum { open }, ')') if *open > 2 => *open -= 1,
            (Within::Sum { open: 2 }, ')') if mark.next == Some(')') => {
                self.leave();
                // The second `)` is the next mark.
                self.open += 1;
            }
            (Within::Sum { .. }, c) if c != ')' => {}
            (Within::Pattern { first }, '(') => *first = false,
            (Within::Pattern { .. }, '|' | '\n') => {}
            (Within::Pattern { .. }, ';' | '&') if mark.before == Some(';') => {}
            (Within::List, '\n') => {}
            (Within::List | Within::Pattern { .. }, ')') => {
                self.leave();
                self.place = Place::Start;
            }
            _ => {
                self.undo();
                self.command_mark(mark);
            }
        }
    }

    fn command_mark(&mut self, mark: Mark) {
        let place = std::mem::replace(&mut self.place, Place::Start);
        self.negated = false;
        match mark.c {
            '(' if mark.next == Some('(') && matches!(place, Place::Start | Place::AfterFor) => {
                self.enter(Within::Sum { open: 1 });
            }
            '(' if mark.list => self.enter(Within::List),
            '(' => self.open += 1,
            ')' => self.open = self.open.saturating_sub(1),
            ';' | '&' if mark.before == Some(';') && self.cases > 0 => {
                self.enter(Within::Pattern { first: true });
            }
            // `case x` may have its `in` on the next line.
            '\n' if place == Place::CaseIn => self.place = place,
            _ => {}
        }
    }

    fn enter(&mut self, within: Within) {
        self.since = self.parts.len();
        self.within = within;
        self.pipes.block();
    }

    /// The block ended as it must.
    fn leave(&mut self) {
        self.pipes.held();
        self.within = Within::Commands;
        self.place = Place::Inside;
    }

    /// The block was none: what it held is commands.
    fn undo(&mut self) {
        self.open += match self.within {
            Within::Test { open, .. } | Within::Sum { open } => open,
            // A bracket that stands in no list opened commands.
            Within::List => 1,
            Within::Commands | Within::Pattern { .. } => 0,
        };
        self.parts[self.since..].fill(Part::Command);
        self.pipes.undone();
        self.leave();
    }

    /// What each command is, and how it is joined to others, the line having
    /// ended.
    pub fn finish(mut self) -> (Vec<Part>, Vec<Pipe>) {
        if self.within != Within::Commands {
            self.undo();
        }
        (self.parts, self.pipes.finish())
    }
}

#[cfg(test)]
mod tests {
    use super::super::parse;
    use super::Part::{self, Command, Condition, Guarded, Text};

    #[test]
    fn a_keyword_is_one_only_unquoted_and_where_a_command_starts() {
        let cases: [(&str, &[Part]); 8] = [
            (r#"[[ a && "]]" && b ]]"#, &[Command, Guarded, Guarded]),
            (r#""!" [[ a && b ]]"#, &[Command; 2]),
            ("echo [[ a && b ]]", &[Command; 2]),
            ("echo case x in a | b) c", &[Command; 3]),
            (r#""case" x in a | b) c"#, &[Command; 3]),
            (r#"case x "in" a | b) c"#, &[Command; 3]),
            (r#"case x in "esac") a;; esac"#, &[Command, Command, Text]),
            ("echo (( a ))", &[Command; 2]),
        ];
        for (line, parts) in cases {
            assert_eq!(parse(line).parts, parts, "{line}");
        }
    }

    #[test]
    fn a_case_goes_on_to_its_esac_and_no_further() {
        let cases: [(&str, &[Part]); 5] = [
            (
                "case x in (esac) a;; b) c;; esac",
                &[Command, Text, Command, Text, Command, Text],
            ),
            ("case x in a) b; esac; c;; d) e", &[Command; 6]),
            ("case x in a) b; c; d) e", &[Command; 5]),
            ("case x in a; b) c", &[Command; 3]),
            ("a;; b) c", &[Command; 3]),
        ];
        for (line, parts) in cases {
            assert_eq!(parse(line).parts, parts, "{line}");
        }
    }

    #[test]
    fn a_block_that_does_not_close_holds_commands() {
        for (line, commands) in [("[[ a || b", 2), ("(( a ); b )", 2), ("(( a | b", 2)] {
            assert_eq!(parse(line).parts, vec![Command; commands], "{line}");
        }
    }

    #[test]
    fn a_list_holds_words_up_to_its_bracket() {
        let cases: [(&str, &[Part]); 9] = [
            ("x=(a b)", &[Command, Text]),
            ("x+=(\na\nb\n) c", &[Command, Text, Text, Command]),
            ("local x=(a); b", &[Command, Text, Command]),
            ("x=(a; b)", &[Command; 3]),
            ("x=(a (b)) c", &[Command; 4]),
            ("x=(a", &[Command; 2]),
            ("x= (a)", &[Command; 2]),
            ("'x'=(a)", &[Command; 2]),
            ("1x=(a); -=(a); =(a)", &[Command; 6]),
        ];
        for (line, parts) in cases {
            assert_eq!(parse(line).parts, parts, "{line}");
        }
        assert_eq!(parse("x-y=(a)").parts, [Command; 2]);
        assert_eq!(parse("$(x=(a; b); c) d").inner, ["x=(a; b); c"]);
    }

    #[test]
    fn the_signs_of_a_sum_start_no_comment_and_no_document() {
        assert_eq!(parse("(( a # b | c ))").parts, [Condition; 2]);
        assert_eq!(
            parse("(( 1 << 2 ))\nb\n2").parts,
            [Condition, Command, Command]
        );
    }
}
