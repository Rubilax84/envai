//! What each word of a simple command does, as far as the scan needs: the
//! file a shell, a language's own program or `source` runs; the program a
//! path names; a folder `cd` goes to; a command given as text (`sh -c`);
//! and every other word, which may still name a file to read. Nothing is
//! looked up on the disk here.

mod fed;
mod language;
mod letters;
mod make;
mod printed;
mod runner;
mod started;
mod wrappers;

use super::script::is_make;
use super::shell::Word;
pub use fed::{all, printed};
use language::Given;
pub use runner::Runner;
use started::{Started, started};

/// What a word of a command is to the scan.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Use {
    /// A file that this one runs, whatever it is named: it must be found and
    /// read as text.
    Runs(Word, Runner),
    /// The program itself, named by a path: found and read where it is a
    /// script, a program (Mach-O, ELF) left alone.
    Program(Word),
    /// The folder the rest of the line runs in.
    Cd(Option<Word>),
    /// A command given as text, read in its turn: to the shell named last, or
    /// to the one that reads the line.
    Inner(String, Option<String>),
    /// What this command line prints is what such a program runs.
    Printed(String, Runner),
    /// Any other word: read where it names a file that is there.
    Names(Word),
}

/// What a shell runs with a script, or a command with `-c`.
const SHELLS: [&str; 11] = [
    "sh", "bash", "zsh", "dash", "ksh", "ash", "mksh", "yash", "csh", "tcsh", "fish",
];
/// The variables that name the shell a line is read by, or the person's own.
const OWN_SHELL: [&str; 2] = ["SHELL", "BASH"];
/// What a program that is fed something may name it by, a number after the
/// last two.
const INPUT: [&str; 3] = ["/dev/stdin", "/dev/fd/", "/proc/self/fd/"];
/// What stands for a line of what it reads in the command `xargs` runs, as
/// it is mostly written.
const INSERTED: [&str; 7] = ["{}", "%", "@", "$0", "$1", "$@", "$*"];

/// What the `words` of a command without its redirections are.
fn given(words: &[&Word]) -> Given {
    let mut uses = Vec::new();
    let quiet = |uses| Given { uses, fed: None };
    let program = match started(words, &mut uses) {
        Started::Program(program) => program,
        Started::Code(code) => {
            uses.push(Use::Inner(code, None));
            return quiet(uses);
        }
        Started::Words(words) => {
            uses.extend(names(words));
            return quiet(uses);
        }
        Started::Shell => {
            uses.extend(started::read_by_line(words).map(script));
            return Given {
                uses,
                fed: Some(Runner::SHELL),
            };
        }
        Started::Nothing => return quiet(uses),
    };
    let first = program.first;
    let own = is_own_shell(&first.text);
    if is_path(first) || own {
        uses.push(Use::Program(first.clone()));
    }
    let given = match own {
        true => arguments("sh", program.after),
        false => arguments(program.name, program.after),
    };
    uses.extend(given.uses);
    if let Some(runner) = given.fed {
        uses.extend(program.input().map(|word| Use::Runs(word, runner)));
    }
    if !program.by_input {
        return Given {
            uses,
            fed: given.fed,
        };
    }
    let by_line = |used: &Use| matches!(used, Use::Inner(code, _) if runs_a_line(code));
    let fed = uses.iter().any(by_line).then_some(Runner::SHELL);
    if fed.is_some() {
        uses.extend(started::read_by_line(words).map(script));
    }
    Given { uses, fed }
}

/// Whether the command of an `xargs`, given as text, is a line it reads.
fn runs_a_line(code: &str) -> bool {
    let words = code.split_whitespace().map(|word| word.trim_matches('"'));
    let mut words = words.skip_while(|word| *word == "eval");
    words.next().is_some_and(|word| INSERTED.contains(&word))
}

/// Whether `$SHELL`, `${SHELL}` or `${SHELL:-sh}` is the first word.
fn is_own_shell(first: &str) -> bool {
    let name = first.strip_prefix('$').unwrap_or_default();
    let inner = name
        .strip_prefix('{')
        .and_then(|name| name.strip_suffix('}'));
    let name = inner.map_or(name, |name| name.split(':').next().unwrap_or(name));
    OWN_SHELL.contains(&name)
}

/// Whether the first word of a command names its program by a path.
fn is_path(first: &Word) -> bool {
    let name = first.text.as_str();
    name.contains(['/', '$', '`']) || name.starts_with('~') || first.globbed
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

/// What the words after `program` are: the file it runs, and the rest; and
/// who runs what it is fed.
fn arguments(program: &str, after: &[&Word]) -> Given {
    let uses = match (program, language::of(program)) {
        ("cd" | "pushd", _) => {
            let dir = after.iter().find(|word| !word.text.starts_with('-'));
            vec![Use::Cd(dir.map(|word| (*word).clone()))]
        }
        ("source" | ".", _) => {
            let dashes = after.first().is_some_and(|word| word.text == "--");
            let Some((file, rest)) = after[usize::from(dashes)..].split_first() else {
                return Given::default();
            };
            let fed = is_input(&file.text).then_some(Runner::SHELL);
            let file = script((*file).clone());
            let uses = std::iter::once(file).chain(names(rest)).collect();
            return Given { uses, fed };
        }
        ("alias", _) => {
            let code = after.iter().filter_map(|word| assignment(&word.text));
            code.map(|(_, code)| Use::Inner(code.to_owned(), None))
                .collect()
        }
        ("at" | "batch", _) => return later(after),
        ("trap", _) => {
            let code = after.iter().find(|word| !word.text.starts_with('-'));
            let code = code.map(|code| code.text.clone());
            code.map(|code| Use::Inner(code, None))
                .into_iter()
                .collect()
        }
        ("export", _) => {
            let sourced = after.iter().filter_map(|word| started::sourced(word));
            sourced.chain(names(after)).collect()
        }
        (finder, _) if wrappers::is_finder(finder) => {
            let (commands, own) = wrappers::found(after);
            let run = commands.into_iter().flat_map(run_for_each);
            run.chain(names(&own)).collect()
        }
        (program, _) if is_make(program) => return make::given(after),
        (_, Some(language)) => return language.given(program, after),
        (_, None) => names(after).collect(),
    };
    Given { uses, fed: None }
}

/// What the `words` are that `find` runs for each file. A `find` among them
/// that runs others in its turn is told of, not followed.
fn run_for_each(words: &[&Word]) -> Vec<Use> {
    match started(words, &mut Vec::new()) {
        Started::Program(program)
            if wrappers::is_finder(program.name)
                && !wrappers::found(program.after).0.is_empty() =>
        {
            vec![script(program.first.clone())]
        }
        _ => given(words).uses,
    }
}

/// What `at` runs later: the file after `-f`, or what it is fed.
fn later(after: &[&Word]) -> Given {
    let flag = after.iter().position(|word| word.text == "-f");
    let file = flag.and_then(|at| after.get(at + 1));
    Given {
        uses: file
            .map(|file| script((*file).clone()))
            .into_iter()
            .collect(),
        fed: file.is_none().then_some(Runner::SHELL),
    }
}

/// Whether a file so named is what the program that is given it is fed.
pub(super) fn is_input(file: &str) -> bool {
    let [stdin, numbered @ ..] = INPUT;
    let of = |start: &str| file.strip_prefix(start);
    let is_number = |rest: &str| rest.parse::<u8>().is_ok();
    file == stdin || numbered.into_iter().filter_map(of).any(is_number)
}

/// What a shell runs line by line.
fn script(word: Word) -> Use {
    Use::Runs(word, Runner::SHELL)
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
        let first = all(&parsed).next().unwrap_or_default();
        first
            .into_iter()
            .map(|each| match each {
                Use::Runs(word, _) => format!("runs {}", word.text),
                Use::Program(word) => format!("program {}", word.text),
                Use::Cd(word) => format!("cd {}", word.map_or("?".into(), |w| w.text)),
                Use::Inner(code, _) => format!("inner {code}"),
                Use::Printed(word, _) => format!("printed {word}"),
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
            ("python3 -sS t.py", "t.py"),
            ("python3 -Xpycache_prefix=x t.py", "t.py"),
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
        for line in [
            "deno task build",
            "bun -- start",
            "bun run start",
            "bun run run s.ts",
        ] {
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
            let found = all(&parsed).next().unwrap_or_default().into_iter();
            let scripts = found.filter_map(|each| match each {
                Use::Runs(word, Runner::SHELL) => Some(word.text),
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

    #[test]
    fn what_a_shell_is_left_to_read_is_given_to_the_first_of_each_kind() {
        let parsed = shell::parse("exec < a; sh; sh; make -f -; python3; python3");
        let fed = all(&parsed).map(|uses| {
            let runs = |each: &Use| matches!(each, Use::Runs(..));
            uses.iter().filter(|each| runs(each)).count()
        });
        assert_eq!(fed.collect::<Vec<_>>(), [0, 1, 0, 1, 1, 0]);
    }
}
