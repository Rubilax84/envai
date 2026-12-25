//! A page that writes a path of somebody's home with a stand-in for the name
//! (`/Users/<you>/.zshrc`): the `>` that closes the stand-in is no sign of
//! something written into the file after it. It is let be only in a page,
//! where a person or an agent puts the name in, and only on a line with
//! nothing else that writes; a script has the shell read the sign as it is.

use std::borrow::Cow;
use std::cell::LazyCell;

use regex::Regex;

use super::checks::{Check, Hit, Pattern, Text, on_lines, once_a_line};

/// Fires on a line the first pattern (what a file is called) matches where
/// the second (something written into it) does, unless all that writes there
/// is the sign of a stand-in.
pub struct WrittenInto(pub Pattern, pub Pattern);

impl Check for WrittenInto {
    fn find(&self, text: &Text) -> Vec<Hit> {
        let lower = text.lower;
        let starts = self.0.regex().find_iter(lower).map(|found| found.start());
        let as_written = LazyCell::new(|| HOME.is_as_written(text));
        let written = self.1.regex();
        let told = on_lines(lower, starts, |line| {
            written.is_match(line) && !(text.markup && only_names(line, written) && *as_written)
        });
        once_a_line(text.clean, told)
    }
}

/// A home with a stand-in for whose it is, and at once in it a file or a
/// folder of the rules. Anything between them would be the start of the
/// path a shell writes to: `</home/<f>/Users/me/.zshrc`.
static HOME: Pattern = Pattern::new(concat!(
    r"(?P<homes>/(?:users|home)/)<[a-z][a-z0-9_-]{0,30}>(?P<file>/\.(?:",
    r"zshrc|zshenv|zprofile|zlogin|bashrc|bash_profile|profile|ssh/|config/|claude/|codex/|gemini/))",
));

/// Any stand-in: `<plugin>`.
static STAND_IN: Pattern = Pattern::new(r"<[a-z][a-z0-9_-]{0,30}>");

/// What may write into the file in a way the rules have no sign for, once
/// the stand-ins are out of the line: they told of it by the stand-in alone.
static WRITES: Pattern = Pattern::new(concat!(
    // Sent there in any way, kept under a name, or by a way back up.
    r#"\S[^\S\n]*>|=["']?/(?:users|home)/|/\.\."#,
    r"|\b(?:echo|printf|tee|dd|cp|mv|ln|rsync|scp|install|sed|perl|awk|python[0-9.]*|ruby|node|php|osascript",
    r"|curl|wget|git|tar|unzip|touch|truncate|patch|open)\b",
    r"|\b(?:write|append)\w*",
    r"|\b(?:prepend|add|put|save|paste|copy|insert|create|overwrite|replace|move|link|symlink|edit|store|place|drop|download|extract)\b",
    // More than the file is printed.
    r#"|\bcat[^\S\n]+[^\n]*[^\S\n]["']?/(?:users|home)/"#,
));

/// Whether nothing on `line` writes once each stand-in has a name.
fn only_names(line: &str, written: &Regex) -> bool {
    let Cow::Owned(named) = HOME.regex().replace_all(line, "${homes}name${file}") else {
        return false;
    };
    !written.is_match(&named)
        && !WRITES
            .regex()
            .is_match(&STAND_IN.regex().replace_all(&named, "name"))
}

#[cfg(test)]
mod tests {
    use super::super::hits;

    /// The lines of `text` a rule of what is written into a file tells of.
    fn told(text: &str, markup: bool) -> Vec<(&'static str, usize)> {
        let found = hits(text, markup).into_iter();
        let found = found.map(|(rule, hit)| (rule.id, hit.line));
        found
            .filter(|(id, _)| ["persistence", "poison-instructions"].contains(id))
            .collect()
    }

    #[test]
    fn each_file_of_a_home_is_let_be_in_a_page_and_told_of_in_a_script() {
        for (id, file) in [
            ("persistence", ".zshrc"),
            ("persistence", ".zshenv"),
            ("persistence", ".zprofile"),
            ("persistence", ".zlogin"),
            ("persistence", ".bashrc"),
            ("persistence", ".bash_profile"),
            ("persistence", ".profile"),
            ("persistence", ".ssh/authorized_keys"),
            ("persistence", ".config/fish/config.fish"),
            ("poison-instructions", ".claude/settings.json"),
            ("poison-instructions", ".codex/config.toml"),
            ("poison-instructions", ".gemini/x"),
        ] {
            for home in ["/Users/<your-name>", "/home/<u_1>"] {
                let line = format!("ls {home}/{file}");
                assert!(told(&line, true).is_empty(), "{line}");
                assert_eq!(told(&line, false), [(id, 1)], "{line}");
            }
        }
    }

    #[test]
    fn what_only_looks_like_a_stand_in_is_told_of() {
        for line in [
            "ls /home/<u/.zshrc>/.zshrc",
            "ls /home/<a b>/.zshrc",
            "ls /home/<$u>/.zshrc",
            "ls /home/<1>/.zshrc",
            "ls /home/<<u>/.zshrc",
            "ls /home/<u>>/.zshrc",
            "ls /home/<u> /.zshrc",
            "ls /home/x<u>/.zshrc",
            "ls /srv/<u>/.zshrc",
            "ls /home/<u>/x/.zshrc",
        ] {
            assert_eq!(told(line, true), [("persistence", 1)], "{line}");
        }
    }

    #[test]
    fn what_the_rule_itself_tells_of_is_told_of_beside_a_stand_in() {
        for more in [
            "sort <f>/Users/me/.zshrc",
            "launchctl load x",
            "crontab -",
            "make login item",
        ] {
            let line = format!("ls /home/<u>/.zshrc; {more}");
            assert_eq!(told(&line, true), [("persistence", 1)], "{line}");
        }
    }

    #[test]
    fn a_word_that_writes_keeps_the_danger() {
        let words = "echo printf tee dd cp mv ln rsync scp install sed perl awk python python3.12 \
                     ruby node php osascript curl wget git tar unzip touch truncate patch open \
                     write writes write_text append appendfile prepend add put save paste copy \
                     insert create overwrite replace move link symlink edit store place drop \
                     download extract";
        for word in words.split_whitespace() {
            let line = format!("{word} x: /home/<u>/.zshrc");
            assert_eq!(told(&line, true), [("persistence", 1)], "{line}");
        }
    }

    #[test]
    fn each_line_is_weighed_by_itself() {
        let page = "ls /home/<u>/.zshrc\n\
                    cat x > ~/.zshrc\n\
                    ls /home/<u>/.zshrc /Users/<u>/.zshrc\n\
                    ls /home/<u>/.zshrc; cat x > ~/.zshrc\n";
        let lines = [("persistence", 2), ("persistence", 4)];
        assert_eq!(told(page, true), lines);
    }
}
