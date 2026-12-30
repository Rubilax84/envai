//! Words that begin with a dash and are still words: a search quoted whole,
//! `envai recall "--show cuts the output"`, comes as one argument. No option
//! has a space in its name, so such an argument is what is searched for, and
//! clap, which reads a leading dash as an option, is given it behind a space.

use std::ffi::OsString;

/// The commands whose words are a search: a space before it changes nothing.
const SEARCHES: [&str; 2] = ["recall", "memory"];
const ONLY_WORDS_FOLLOW: &str = "--";

/// `args`, the program's name first, as clap is to read them. Another
/// command's are left alone: `envai run` hands them on as they are.
pub fn kept_as_words(mut args: Vec<OsString>) -> Vec<OsString> {
    let searches = args
        .get(1)
        .is_some_and(|verb| SEARCHES.iter().any(|search| verb == search));
    if searches {
        args.iter_mut()
            .skip(2)
            .take_while(|arg| *arg != ONLY_WORDS_FOLLOW)
            .filter(|arg| arg.to_str().is_some_and(is_quoted_words))
            .for_each(|arg| *arg = format!(" {}", arg.to_string_lossy()).into());
    }
    args
}

/// Whether `arg` begins as an option does but has a space where an option
/// has its name; one in the value (`--since=a day`) is clap's to judge.
fn is_quoted_words(arg: &str) -> bool {
    let name = arg.split('=').next().unwrap_or_default();
    arg.starts_with('-') && name.contains(char::is_whitespace)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(args: &[&str]) -> Vec<String> {
        kept_as_words(args.iter().map(OsString::from).collect())
            .into_iter()
            .map(|arg| arg.into_string().unwrap())
            .collect()
    }

    #[test]
    fn a_quoted_search_that_begins_with_a_dash_is_words() {
        for verb in SEARCHES {
            assert_eq!(
                kept(&[
                    "envai",
                    verb,
                    "--since",
                    "2d",
                    "--show cuts",
                    "-p flag",
                    "--a\nb"
                ]),
                [
                    "envai",
                    verb,
                    "--since",
                    "2d",
                    " --show cuts",
                    " -p flag",
                    " --a\nb"
                ]
            );
        }
    }

    #[test]
    fn options_and_plain_words_stay_as_they_are() {
        let args = [
            "envai",
            "recall",
            "--compact",
            "--typo",
            "-h",
            "--since=a day",
            "a -b c",
            "-",
            "",
        ];
        assert_eq!(kept(&args), args);
    }

    #[test]
    fn what_follows_two_dashes_is_words_already() {
        let args = ["envai", "recall", "--", "--show cuts"];
        assert_eq!(kept(&args), args);
    }

    #[test]
    fn another_command_gets_its_arguments_untouched() {
        for args in [
            &["envai", "run", "--", "-p", "- one\n- two"][..],
            &["envai", "run", "- one two"],
            &["envai", "room", "recall", "- one two"],
            &["envai"],
            &[],
        ] {
            assert_eq!(kept(args), args);
        }
    }
}
