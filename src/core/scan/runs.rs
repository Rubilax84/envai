//! What each word of a simple command does, as far as the scan needs: the
//! file a shell, a language's own program or `source` runs; the program a
//! path names; a folder `cd` goes to; a command given as text (`sh -c`);
//! and every other word, which may still name a file to read. Nothing is
//! looked up on the disk here.

mod language;

use super::shell::{Redirect, Word, is_reserved};
use language::Given;

/// What a word of a command is to the scan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Use {
    /// A file that runs: it must be found and read as text.
    Runs(Word),
    /// Such a file that a shell runs, whatever it is named.
    Script(Word),
    /// The program itself, named by a path: found and read where it is a
    /// script, a program (Mach-O, ELF) left alone.
    Program(Word),
    /// The folder the rest of the line runs in.
    Cd(Option<Word>),
    /// A command given as text to a shell, named last; read in its turn.
    Inner(String, String),
    /// Any other word: read where it names a file that is there.
    Names(Word),
}

/// Programs that run the rest as a command, which leave it the program as a
/// reserved word does.
const BEFORE: [&str; 4] = ["exec", "nohup", "builtin", "eval"];
/// Programs that run the rest as a command, past flags of their own.
const WRAPPERS: [&str; 5] = ["env", "sudo", "nice", "command", "timeout"];
/// What a shell runs with a script, or a command with `-c`.
const SHELLS: [&str; 5] = ["sh", "bash", "zsh", "dash", "ksh"];
/// Lines that hold no simple command to look into.
const NO_COMMAND: [&str; 4] = ["for", "case", "function", "select"];

/// What each word of `command` is.
pub fn uses(command: &[Word]) -> Vec<Use> {
    let words: Vec<&Word> = command
        .iter()
        .filter(|word| word.redirect.is_none())
        .collect();
    let Given { uses, fed } = given(&words);
    let read = command
        .iter()
        .filter(|word| word.redirect == Some(Redirect::In));
    let read = read.map(|word| match fed {
        true => Use::Script(word.clone()),
        false => Use::Names(word.clone()),
    });
    read.chain(uses).collect()
}

/// What the `words` of a command without its redirections are.
fn given(words: &[&Word]) -> Given {
    let mut uses = Vec::new();
    let mut rest = words;
    while let Some((first, after)) = rest.split_first() {
        let name = first.text.as_str();
        if let Some((_, value)) = assignment(name) {
            uses.push(Use::Names(Word {
                text: value.to_owned(),
                ..(*first).clone()
            }));
            rest = after;
            continue;
        }
        let program = name.rsplit('/').next().unwrap_or(name);
        if is_reserved(name) || BEFORE.contains(&name) {
            rest = after;
            continue;
        }
        if NO_COMMAND.contains(&name) {
            uses.extend(names(rest));
            break;
        }
        if WRAPPERS.contains(&program) {
            let Some(after) = wrapped(program, after) else {
                uses.extend(names(after));
                break;
            };
            if name.contains('/') {
                uses.push(Use::Program((*first).clone()));
            }
            rest = after;
            continue;
        }
        if name.contains('/') || name.starts_with('~') || name.contains('$') || first.globbed {
            uses.push(Use::Program((*first).clone()));
        }
        let given = arguments(program, after);
        uses.extend(given.uses);
        return Given { uses, ..given };
    }
    Given { uses, fed: false }
}

/// Whether `program` is a shell, by its name or its path.
pub(super) fn is_shell(program: &str) -> bool {
    SHELLS.contains(&program.rsplit('/').next().unwrap_or(program))
}

/// `NAME=value`, where it is one; `NAME+=value` and `NAME[at]=value` too.
pub(super) fn assignment(word: &str) -> Option<(&str, &str)> {
    let (name, value) = word.split_once('=')?;
    let name = name.strip_suffix('+').unwrap_or(name);
    let name = match name.strip_suffix(']') {
        Some(element) => element.split_once('[')?.0,
        None => name,
    };
    let good = !name.is_empty()
        && !name.starts_with(|c: char| c.is_ascii_digit())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    good.then_some((name, value))
}

/// The words after a program that runs the rest as a command, from that
/// command on; none where it runs none (`command -v`).
fn wrapped<'a>(program: &str, after: &'a [&'a Word]) -> Option<&'a [&'a Word]> {
    let valued: &[&str] = match program {
        "env" => &["-u", "-C", "-S"],
        "sudo" => &["-u", "-g", "-h", "-p", "-C", "-r", "-t", "-U", "-D"],
        "nice" => &["-n"],
        "timeout" => &["-s", "-k"],
        _ => &[],
    };
    let mut rest = after;
    while let Some((word, more)) = rest.split_first() {
        let text = word.text.as_str();
        if program == "command" && (text == "-v" || text == "-V") {
            return None;
        }
        if text == "--" {
            return Some(more);
        }
        if program == "env" && assignment(text).is_some() {
            rest = more;
            continue;
        }
        if !text.starts_with('-') || text == "-" {
            break;
        }
        rest = match valued.contains(&text) {
            true => more.get(1..).unwrap_or_default(),
            false => more,
        };
    }
    if program == "timeout" {
        // Its first word is how long.
        rest = rest.get(1..).unwrap_or_default();
    }
    Some(rest)
}

/// What the words after `program` are: the file it runs, and the rest; and
/// whether it is a shell that runs what it is fed.
fn arguments(program: &str, after: &[&Word]) -> Given {
    let uses = match (program, language::of(program)) {
        ("cd" | "pushd", _) => {
            let dir = after.iter().find(|word| !word.text.starts_with('-'));
            vec![Use::Cd(dir.map(|word| (*word).clone()))]
        }
        ("source" | ".", _) => match after.split_first() {
            Some((file, rest)) => {
                let file = Use::Script((*file).clone());
                std::iter::once(file).chain(names(rest)).collect()
            }
            None => Vec::new(),
        },
        (_, Some(language)) => return language.given(program, after),
        (_, None) => names(after).collect(),
    };
    Given { uses, fed: false }
}

fn names<'a>(words: &'a [&'a Word]) -> impl Iterator<Item = Use> + 'a {
    words.iter().map(|word| Use::Names((*word).clone()))
}

#[cfg(test)]
mod tests {
    use super::super::shell;
    use super::*;

    /// Each use of the first command of `line`, as text.
    fn of(line: &str) -> Vec<String> {
        let parsed = shell::parse(line);
        let first = parsed.commands.first().cloned().unwrap_or_default();
        uses(&first)
            .into_iter()
            .map(|each| match each {
                Use::Runs(word) | Use::Script(word) => format!("runs {}", word.text),
                Use::Program(word) => format!("program {}", word.text),
                Use::Cd(word) => format!("cd {}", word.map_or("?".into(), |w| w.text)),
                Use::Inner(code, _) => format!("inner {code}"),
                Use::Names(word) => format!("names {}", word.text),
            })
            .collect()
    }

    fn runs(line: &str) -> Vec<String> {
        let found = of(line).into_iter();
        found.filter(|each| each.starts_with("runs ")).collect()
    }

    #[test]
    fn the_file_each_language_runs_is_found_past_its_flags() {
        for (line, file) in [
            ("bash guard.sh a", "guard.sh"),
            ("/bin/bash -x -o pipefail g.sh", "g.sh"),
            ("sh +o nounset g.sh", "g.sh"),
            ("zsh --rcfile r.sh", "r.sh"),
            ("python3 -u -W ignore t.py", "t.py"),
            ("python3.11 t.py", "t.py"),
            ("node --max-old-space-size=4 s.js", "s.js"),
            ("node --input-type module s.mjs", "s.mjs"),
            ("ruby -I lib r.rb", "r.rb"),
            ("perl -Ilib p.pl", "p.pl"),
            ("deno run --allow-all -c deno.json m.ts", "m.ts"),
            ("deno https://x/m.ts", "https://x/m.ts"),
            ("bun run --cwd x s.ts", "s.ts"),
            ("bun ./s", "./s"),
            ("source lib.sh x", "lib.sh"),
            (". ./lib.sh", "./lib.sh"),
            ("env A=1 -u B python3 t.py", "t.py"),
            ("/usr/bin/env node s.js", "s.js"),
            ("sudo -u me bash g.sh", "g.sh"),
            ("exec nohup time bash g.sh", "g.sh"),
            ("timeout -s KILL 10 bash g.sh", "g.sh"),
            ("if bash g.sh", "g.sh"),
            ("X=1 Y=2 bash g.sh", "g.sh"),
            ("node -r ./pre.js s.js", "./pre.js"),
            ("node --import=./pre.mjs s.js", "./pre.mjs"),
            ("bun --preload ./p.ts ./s.ts", "./p.ts"),
            ("bun -- ./s.ts", "./s.ts"),
        ] {
            let found = runs(line);
            assert_eq!(
                found.first(),
                Some(&format!("runs {file}")),
                "{line}: {found:?}"
            );
        }
    }

    #[test]
    fn a_value_after_a_flags_own_sign_is_all_it_takes() {
        assert_eq!(
            runs("node --import=./pre.mjs s.js"),
            ["runs ./pre.mjs", "runs s.js"]
        );
        assert_eq!(
            runs("node --import ./pre.mjs s.js"),
            ["runs ./pre.mjs", "runs s.js"]
        );
    }

    #[test]
    fn code_a_module_input_or_a_script_name_runs_no_file() {
        for line in [
            "python3 -c 'print(1)' x.py",
            "python3 -m tools.mcp",
            "python3 - x.py",
            "node -e 'x' y.js",
            "node --eval=x y.js",
            "ruby -e x y.rb",
            "perl -E x y.pl",
            "bash -s x.sh",
            "bash",
            "deno task build",
            "deno eval x",
            "bun run start",
            "bun x pkg",
            "bun install",
            "bun run --cwd ${CLAUDE_PLUGIN_ROOT} --shell=bun --silent start",
            "node -r dotenv/config s",
            "command -v bash x.sh",
            "npx -y @scope/pkg",
            "echo bash x.sh",
            "for f in a.sh; do",
        ] {
            assert!(
                runs(line).iter().all(|found| !found.ends_with(".sh")
                    && !found.ends_with(".py")
                    && !found.ends_with(".js")
                    && !found.ends_with(".rb")
                    && !found.ends_with(".pl")
                    && !found.ends_with(" x")
                    && !found.ends_with(" start")
                    && !found.ends_with(" pkg")),
                "{line}: {:?}",
                runs(line)
            );
        }
        for line in ["deno task build", "bun -- start", "bun run start"] {
            assert!(runs(line).is_empty(), "{line}: {:?}", runs(line));
        }
        assert_eq!(
            runs("node -r dotenv/config s"),
            ["runs s"],
            "the module is no path"
        );
    }

    #[test]
    fn what_a_shell_is_given_in_any_way_is_its_script() {
        let scripts = |line: &str| -> Vec<String> {
            let parsed = shell::parse(line);
            let found = uses(&parsed.commands[0]).into_iter();
            let scripts = found.filter_map(|each| match each {
                Use::Script(word) => Some(word.text),
                _ => None,
            });
            scripts.collect()
        };
        for line in [
            "sh a",
            "/bin/bash -x a b",
            "env X=1 zsh a",
            "source a b",
            ". a",
            "bash --rcfile a",
            "bash --init-file=a",
            "bash - a",
            "bash -- a",
            "bash < a",
            "bash -s b < a",
            "bash - < a",
        ] {
            assert_eq!(scripts(line), ["a"], "{line}");
        }
        assert_eq!(scripts("bash --rcfile a < b"), ["b", "a"]);
        for line in [
            "python3 a",
            "node -r ./a ./b",
            "./a",
            "cat < a",
            "python3 < a",
            "bash b.sh < a",
            "bash -c b < a",
            "for a in b < a",
            "command -v bash < a",
            ". < a",
            "X=1 < a",
        ] {
            assert!(!scripts(line).contains(&"a".to_owned()), "{line}");
            assert!(!scripts(line).contains(&"./a".to_owned()), "{line}");
        }
        assert_eq!(of("source"), Vec::<String>::new());
    }

    #[test]
    fn a_shell_given_a_command_reads_it_in_its_turn() {
        assert_eq!(of("bash -lc 'bash x.sh' a"), ["inner bash x.sh", "names a"]);
        assert_eq!(of("sh -c"), Vec::<String>::new());
        assert_eq!(
            of("python3 -c 'import os'"),
            Vec::<String>::new(),
            "no shell"
        );
    }

    #[test]
    fn a_program_named_by_a_path_is_a_program_and_a_bare_one_is_not() {
        assert_eq!(of("./x a"), ["program ./x", "names a"]);
        assert_eq!(of("$X/y"), ["program $X/y"]);
        assert_eq!(of("~/bin/t"), ["program ~/bin/t"]);
        assert_eq!(of("x.s[h]"), ["program x.s[h]"]);
        assert_eq!(of("jq ./f"), ["names ./f"]);
        assert_eq!(
            of("/usr/bin/env bash g.sh"),
            ["program /usr/bin/env", "runs g.sh"]
        );
    }

    #[test]
    fn cd_assignments_and_redirections_are_told_apart() {
        assert_eq!(of("cd ~/.cache"), ["cd ~/.cache"]);
        assert_eq!(of("cd"), ["cd ?"]);
        assert_eq!(of("A=./a.sh"), ["names ./a.sh"]);
        assert_eq!(of("A+=./a.sh"), ["names ./a.sh"]);
        assert_eq!(of("A[1]=./a.sh ./b"), ["names ./a.sh", "program ./b"]);
        assert_eq!(of("[1]=./a.sh"), ["program [1]=./a.sh"]);
        assert_eq!(of("jq < in.json > out.json"), ["names in.json"]);
        assert_eq!(of("command -v /opt/x"), ["names -v", "names /opt/x"]);
    }
}
