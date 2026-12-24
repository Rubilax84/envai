//! Code of Python or JavaScript cut into words, signs and the text in
//! quotes: as much of either language as it takes to tell what a call is
//! given. Read once from the start to the end, whatever it holds.

use std::ops::Range;

use super::super::checks::Pattern;

/// What opens a part of the code that something closes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bracket {
    Round,
    Square,
    Curly,
    /// Quotes with code in them, and a piece of code in such quotes.
    Quote,
    Hole,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Token {
    /// A name, a keyword or a number.
    Word(Range<usize>),
    /// What stands in quotes, or between two pieces of code there.
    Text(Range<usize>),
    /// Anything else that means something, the longest of `SIGNS` first.
    Sign(Range<usize>),
    Open(Bracket),
    Close(Bracket),
    /// The end of a line.
    Line,
}

/// The signs of more than one character that are read as one.
const SIGNS: [&str; 14] = [
    "===", "!==", "...", "=>", "==", "!=", ":=", "?.", "&&", "||", "??", "**", "<=", ">=",
];

/// A line only Python has. There `//` divides, and `#` starts a comment.
static PYTHON: Pattern = Pattern::new(
    r"^[^\S\n]*(?:from[^\S\n]+[\w.]+[^\S\n]+import\b|import[^\S\n]+[\w.]+(?:[^\S\n]+as[^\S\n]+\w+)?[^\S\n]*(?:$|[;#]|,[^\S\n]*[\w.]+[^\S\n]*(?:$|[,;#])))",
);

/// Quotes that are open: how they close, and what opens code in them.
#[derive(Debug, Clone, Copy)]
struct Quote {
    end: &'static str,
    hole: &'static str,
}

pub struct Tokens<'a> {
    text: &'a str,
    at: usize,
    end: usize,
    python: bool,
    /// The quotes with code in them that are open, and how many curly
    /// brackets are in the code of each; none while in its text.
    quotes: Vec<(Quote, Option<usize>)>,
    /// `/*` has no end below.
    no_comment_end: bool,
    /// The last token was a value, so that `/` after it divides.
    after_value: bool,
    /// Up to where no `/` starts a pattern: one before had no end there.
    no_pattern: usize,
}

impl<'a> Tokens<'a> {
    /// The tokens of `part` of `text`.
    pub fn of(text: &'a str, part: Range<usize>) -> Self {
        Self {
            text,
            at: part.start,
            end: part.end,
            python: PYTHON.regex().is_match(&text[part.clone()]),
            quotes: Vec::new(),
            no_comment_end: false,
            after_value: false,
            no_pattern: 0,
        }
    }

    pub fn is_python(&self) -> bool {
        self.python
    }

    /// Where the next token starts, or blanks before it.
    pub fn at(&self) -> usize {
        self.at
    }

    fn rest(&self) -> &'a str {
        &self.text[self.at..self.end]
    }

    /// The first sign of what is still to be read, but blanks.
    pub fn next_sign(&self) -> Option<char> {
        self.rest().trim_start().chars().next()
    }

    fn take(&mut self, length: usize) -> Range<usize> {
        let from = self.at;
        self.at = (from + length).min(self.end);
        from..self.at
    }

    /// A comment at the start of what is left, taken off.
    fn skipped_comment(&mut self) -> bool {
        let rest = self.rest();
        let line = || rest.find('\n').unwrap_or(rest.len());
        let length = match rest.as_bytes() {
            [b'#', ..] if self.python => line(),
            [b'#', b' ' | b'!' | b'#', ..] => line(),
            [b'/', b'/', ..] if !self.python => line(),
            [b'/', b'*', ..] if !self.no_comment_end => match rest.find("*/") {
                Some(end) => end + 2,
                None => {
                    self.no_comment_end = true;
                    return false;
                }
            },
            _ => return false,
        };
        self.at += length;
        true
    }

    /// A pattern of JavaScript (`/[(]/`) that starts here, taken off.
    fn skipped_pattern(&mut self) -> bool {
        let can = !self.python && !self.after_value && self.at >= self.no_pattern;
        if !can || !self.rest().starts_with('/') {
            return false;
        }
        let rest = &self.rest().as_bytes()[1..];
        let (mut at, mut in_class) = (0, false);
        while let Some(byte) = rest.get(at) {
            match byte {
                b'\n' => break,
                b'\\' => at += 1,
                b'[' => in_class = true,
                b']' => in_class = false,
                b'/' if !in_class => {
                    self.at += at + 2;
                    return true;
                }
                _ => {}
            }
            at += 1;
        }
        self.no_pattern = (self.at + 1 + at).min(self.end);
        false
    }

    /// The quotes that open here, where the word before them is `prefix`.
    fn quote(&self, prefix: &str) -> Option<Quote> {
        let rest = self.rest();
        let triple = ["\"\"\"", "'''"].into_iter();
        let end = triple
            .chain(["\"", "'", "`"])
            .find(|quote| rest.starts_with(quote))?;
        let formatted = matches!(prefix, "f" | "F" | "rf" | "fr" | "Rf" | "fR" | "rF" | "Fr");
        let hole = match end {
            "`" => "${",
            _ if formatted => "{",
            _ => "",
        };
        Some(Quote { end, hole })
    }

    /// The text of open quotes, up to their end, to code or, for quotes of
    /// one line, to the end of the line; and which of the three it is.
    fn text(&mut self, quote: Quote) -> (Range<usize>, Stop) {
        let bytes = self.text.as_bytes();
        let one_line = matches!(quote.end, "\"" | "'");
        let from = self.at;
        let mut at = from;
        let stop = loop {
            if at >= self.end {
                break Stop::End;
            }
            let here = &bytes[at..self.end];
            if here.starts_with(quote.end.as_bytes()) {
                break Stop::End;
            }
            if one_line && here[0] == b'\n' {
                break Stop::Line;
            }
            if !quote.hole.is_empty() && here.starts_with(quote.hole.as_bytes()) {
                if !here.starts_with(b"{{") {
                    break Stop::Hole;
                }
                at += 1;
            }
            // What is escaped closes nothing.
            at += if here[0] == b'\\' { 2 } else { 1 };
        };
        let to = at.min(self.end);
        self.at = match stop {
            Stop::End => (to + quote.end.len()).min(self.end),
            Stop::Hole => to + quote.hole.len(),
            Stop::Line => to,
        };
        (from..to, stop)
    }
}

/// What the text of quotes stops at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stop {
    End,
    Hole,
    Line,
}

fn in_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$') || !byte.is_ascii()
}

impl Iterator for Tokens<'_> {
    type Item = Token;

    fn next(&mut self) -> Option<Token> {
        let token = self.read()?;
        self.after_value = match &token {
            Token::Word(at) => !matches!(&self.text[at.clone()], "return" | "typeof" | "case"),
            Token::Text(_) | Token::Close(_) => true,
            Token::Sign(_) | Token::Open(_) | Token::Line => false,
        };
        Some(token)
    }
}

impl Tokens<'_> {
    fn read(&mut self) -> Option<Token> {
        // In the text of quotes that hold code.
        if let Some((quote, None)) = self.quotes.last().copied() {
            if self.at >= self.end {
                self.quotes.pop();
                return Some(Token::Close(Bracket::Quote));
            }
            let (_, stop) = self.text(quote);
            if stop == Stop::Hole {
                self.quotes.last_mut()?.1 = Some(0);
                return Some(Token::Open(Bracket::Hole));
            }
            self.quotes.pop();
            return Some(Token::Close(Bracket::Quote));
        }
        loop {
            let first = *self.rest().as_bytes().first()?;
            if first == b'\n' {
                self.at += 1;
                return Some(Token::Line);
            }
            if first.is_ascii_whitespace() {
                self.at += 1;
                continue;
            }
            if self.skipped_comment() {
                continue;
            }
            if self.skipped_pattern() {
                self.after_value = true;
                continue;
            }
            let word = self.rest().bytes().take_while(|b| in_word(*b)).count();
            let prefix = match word {
                1..=2 => &self.rest()[..word],
                _ => "",
            };
            // Letters right before quotes are of the quotes.
            let letters = prefix.bytes().all(|b| b"rbufRBUF".contains(&b));
            if word > 0 {
                let taken = self.take(word);
                let quoted = letters && !prefix.is_empty() && self.quote(prefix).is_some();
                if !quoted {
                    return Some(Token::Word(taken));
                }
            }
            if let Some(quote) = self.quote(prefix) {
                self.at += quote.end.len();
                if !quote.hole.is_empty() {
                    self.quotes.push((quote, None));
                    return Some(Token::Open(Bracket::Quote));
                }
                let (text, _) = self.text(quote);
                return Some(Token::Text(text));
            }
            return Some(self.sign(first));
        }
    }

    fn sign(&mut self, first: u8) -> Token {
        let bracket = match first {
            b'(' | b')' => Bracket::Round,
            b'[' | b']' => Bracket::Square,
            b'{' | b'}' => Bracket::Curly,
            _ => {
                let rest = self.rest();
                let sign = SIGNS.iter().find(|sign| rest.starts_with(**sign));
                return Token::Sign(self.take(sign.map_or(1, |sign| sign.len())));
            }
        };
        self.at += 1;
        let opens = matches!(first, b'(' | b'[' | b'{');
        if bracket == Bracket::Curly
            && let Some((_, inside)) = self.quotes.last_mut()
            && let Some(depth) = inside
        {
            match (opens, *depth) {
                (true, _) => *depth += 1,
                (false, 0) => {
                    *inside = None;
                    return Token::Close(Bracket::Hole);
                }
                (false, _) => *depth -= 1,
            }
        }
        match opens {
            true => Token::Open(bracket),
            false => Token::Close(bracket),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tokens as one line: a word as it is, quoted text in `<>`.
    fn read(text: &str) -> String {
        let tokens = Tokens::of(text, 0..text.len());
        let shown = tokens.map(|token| match token {
            Token::Word(at) | Token::Sign(at) => text[at].to_owned(),
            Token::Text(at) => format!("<{}>", &text[at]),
            Token::Open(Bracket::Quote) => "Q".into(),
            Token::Close(Bracket::Quote) => "/Q".into(),
            Token::Open(Bracket::Hole) => "H".into(),
            Token::Close(Bracket::Hole) => "/H".into(),
            Token::Open(bracket) => format!("{bracket:?}"),
            Token::Close(bracket) => format!("/{bracket:?}"),
            Token::Line => "|".into(),
        });
        shown.collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn code_is_cut_into_words_signs_and_quoted_text() {
        for (text, tokens) in [
            ("k = open('a b')", "k = open Round <a b> /Round"),
            ("a?.b ?? c", "a ?. b ?? c"),
            ("x === y => z", "x === y => z"),
            ("{...a}", "Curly ... a /Curly"),
            (r"'it\'s' + b", r"<it\'s> + b"),
            // Quotes of one line close with it.
            ("don't\nb", "don <t> | b"),
            ("r'a' b\"c\" of'd'", "<a> <c> of <d>"),
            ("'''a\n'b' ''' c", "<a\n'b' > c"),
            ("ключ = 1", "ключ = 1"),
            ("'end", "<end>"),
            (r"'end\", r"<end\>"),
        ] {
            assert_eq!(read(text), tokens, "{text}");
        }
    }

    #[test]
    fn code_in_quotes_is_read_as_code() {
        for (text, tokens) in [
            ("`a${k}b` c", "Q H k /H /Q c"),
            ("`${ {a: 1} }`", "Q H Curly a : 1 /Curly /H /Q"),
            ("`${`${k}`}`", "Q H Q H k /H /Q /H /Q"),
            ("f'{{x}} {k}'", "Q H k /H /Q"),
            ("f'{k'\nb", "Q H k <> | b"),
            ("'${k}' '{k}'", "<${k}> <{k}>"),
            ("`never closed", "Q /Q"),
        ] {
            assert_eq!(read(text), tokens, "{text}");
        }
    }

    #[test]
    fn a_comment_is_left_out_as_its_language_writes_it() {
        for (text, tokens) in [
            ("a // it's (\nb", "a | b"),
            ("a /* ( ' */ b", "a b"),
            ("a /* b /* c", "a / * b / * c"),
            ("# it's (\nb", "| b"),
            ("this.#k = 1", "this . # k = 1"),
            ("import os\na // b", "import os | a / / b"),
            ("import os\na #b (\nc", "import os | a | c"),
            ("import a from 'b'\nc // d", "import a from <b> | c"),
            // Nor is a pattern, whatever brackets and quotes are in it.
            (r"a = /[(/'\]]\/`/ + b", "a = + b"),
            ("a / b / c", "a / b / c"),
            ("/a/ / b /", "/ b /"),
            ("f(/[/ + 1\n/b/", "f Round / Square / + 1 |"),
        ] {
            assert_eq!(read(text), tokens, "{text}");
        }
    }
}
