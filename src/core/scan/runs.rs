//! What each word of a simple command does, as far as the scan needs: the
//! file a shell, a language's own program or `source` runs; the program a
//! path names; a folder `cd` goes to; a command given as text (`sh -c`);
//! and every other word, which may still name a file to read. Nothing is
//! looked up on the disk here.

use super::shell::{Redirect, Word, is_reserved};

/// What a word of a command is to the scan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Use {
    /// A file that runs: it must be found and read as text.
    Runs(Word),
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
/// What a shell runs with a script, or a command with `-c`.
const SHELLS: [&str; 5] = ["sh", "bash", "zsh", "dash", "ksh"];
/// Lines that hold no simple command to look into.
const NO_COMMAND: [&str; 4] = ["for", "case", "function", "select"];

/// What each word of `command` is.
pub fn uses(command: &[Word]) -> Vec<Use> {
    let mut uses = Vec::new();
    let mut words: Vec<&Word> = Vec::new();
    for word in command {
        match word.redirect {
            None => words.push(word),
            Some(Redirect::In) => uses.push(Use::Names(word.clone())),
            Some(Redirect::Out | Redirect::Other) => {}
        }
    }
    let mut rest = words.as_slice();
    loop {
        let Some((first, after)) = rest.split_first() else {
            return uses;
        };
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
            uses.extend(rest.iter().map(|word| Use::Names((*word).clone())));
            return uses;
        }
        match program {
            "env" | "sudo" | "nice" | "command" | "timeout" => {
                let Some(after) = wrapped(program, after) else {
                    uses.extend(after.iter().map(|word| Use::Names((*word).clone())));
                    return uses;
                };
                if name.contains('/') {
                    uses.push(Use::Program((*first).clone()));
                }
                rest = after;
                continue;
            }
            _ => {}
        }
        if name.contains('/') || name.starts_with('~') || name.contains('$') || first.globbed {
            uses.push(Use::Program((*first).clone()));
        }
        uses.extend(arguments(program, after));
        return uses;
    }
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

/// What the words after `program` are: the file it runs, and the rest.
fn arguments(program: &str, after: &[&Word]) -> Vec<Use> {
    let names = |words: &[&Word]| -> Vec<Use> {
        words
            .iter()
            .map(|word| Use::Names((*word).clone()))
            .collect()
    };
    let language = language(program);
    match program {
        "cd" | "pushd" => {
            let dir = after.iter().find(|word| !word.text.starts_with('-'));
            return vec![Use::Cd(dir.map(|word| (*word).clone()))];
        }
        "source" | "." => {
            let Some((file, rest)) = after.split_first() else {
                return Vec::new();
            };
            let mut uses = vec![Use::Runs((*file).clone())];
            uses.extend(names(rest));
            return uses;
        }
        _ => {}
    }
    let Some(language) = language else {
        return names(after);
    };
    let mut uses = Vec::new();
    let mut rest = after;
    let mut started = language.subcommands.is_empty();
    while let Some((word, more)) = rest.split_first() {
        let text = word.text.as_str();
        if text == "-" || text == "--" && !started {
            return uses;
        }
        if text.starts_with('-') || (text.starts_with('+') && language.shell) {
            let flag = text.split_once('=').map_or(text, |(flag, _)| flag);
            let valued = !text.contains('=');
            if language.is_code(flag) {
                if let (true, Some(code)) = (language.shell, more.first()) {
                    uses.push(Use::Inner(code.text.clone(), program.to_owned()));
                }
                uses.extend(names(more.get(1..).unwrap_or_default()));
                return uses;
            }
            if language.files.contains(&flag) {
                let value = match valued {
                    true => more.first().map(|word| (*word).clone()),
                    false => text.split_once('=').map(|(_, value)| Word {
                        text: value.to_owned(),
                        ..(*word).clone()
                    }),
                };
                if let Some(value) = value {
                    uses.push(match !language.modules || is_path(&value.text) {
                        true => Use::Runs(value),
                        false => Use::Names(value),
                    });
                }
                rest = match valued {
                    true => more.get(1..).unwrap_or_default(),
                    false => more,
                };
                continue;
            }
            if language.stdin.contains(&flag) {
                return uses;
            }
            rest = match valued && language.values.contains(&flag) {
                true => more.get(1..).unwrap_or_default(),
                false => more,
            };
            continue;
        }
        if !started {
            started = true;
            if language.subcommands.contains(&text) {
                rest = more;
                continue;
            }
            if !is_path(text) && !text.contains('.') {
                // A script of package.json, a task: no file.
                return uses;
            }
        }
        if language.named_only && !is_path(text) && !text.contains('.') {
            return uses;
        }
        uses.push(Use::Runs((*word).clone()));
        uses.extend(names(more));
        return uses;
    }
    uses
}

/// A word that names a file by a path, not a package's name.
fn is_path(text: &str) -> bool {
    text.starts_with(['.', '/', '~', '$'])
}

/// How a program that runs a file is given it.
struct Language {
    /// Reads `-c` as a command line, read in its turn.
    shell: bool,
    /// Flags whose value is code, not a file (`-e`); a flag of one dash
    /// holding one of `letters` is one too (`-lc`).
    code: &'static [&'static str],
    letters: &'static [char],
    /// Flags whose value is a file it runs too (`--require ./x.js`).
    files: &'static [&'static str],
    /// Such a value may be a package's name: only a path is a file.
    modules: bool,
    /// Flags with a value of their own.
    values: &'static [&'static str],
    /// Flags after which it reads its program from its input, or a module.
    stdin: &'static [&'static str],
    /// Its first word may be a subcommand (`bun run x.ts`); a first word
    /// that is no path and no file's name is a script or a task, not a file.
    subcommands: &'static [&'static str],
    /// After a subcommand too, only a word with a path or an ending is a
    /// file.
    named_only: bool,
}

impl Language {
    fn is_code(&self, flag: &str) -> bool {
        let single = flag.len() > 1 && !flag.starts_with("--");
        self.code.contains(&flag) || single && flag[1..].chars().any(|c| self.letters.contains(&c))
    }
}

const SHELL: Language = Language {
    shell: true,
    code: &[],
    letters: &['c'],
    files: &["--rcfile", "--init-file"],
    modules: false,
    values: &["-o", "-O", "+o", "+O"],
    stdin: &["-s"],
    subcommands: &[],
    named_only: false,
};

const PYTHON: Language = Language {
    shell: false,
    code: &[],
    letters: &['c'],
    files: &[],
    modules: false,
    values: &["-W", "-X", "-Q", "--check-hash-based-pycs"],
    stdin: &["-m"],
    subcommands: &[],
    named_only: false,
};

const NODE: Language = Language {
    shell: false,
    code: &["-e", "--eval", "-p", "--print"],
    letters: &[],
    files: &[
        "-r",
        "--require",
        "--import",
        "--loader",
        "--experimental-loader",
    ],
    modules: true,
    values: &[
        "--env-file",
        "-C",
        "--conditions",
        "--input-type",
        "--title",
        "--inspect-port",
    ],
    stdin: &[],
    subcommands: &[],
    named_only: false,
};

const RUBY: Language = Language {
    shell: false,
    code: &["-e"],
    letters: &[],
    files: &[],
    modules: false,
    values: &["-I", "-r", "-C", "-E"],
    stdin: &[],
    subcommands: &[],
    named_only: false,
};

const PERL: Language = Language {
    shell: false,
    code: &["-e", "-E"],
    letters: &[],
    files: &[],
    modules: false,
    values: &["-I", "-M", "-m"],
    stdin: &[],
    subcommands: &[],
    named_only: false,
};

const DENO: Language = Language {
    shell: false,
    code: &[],
    letters: &[],
    files: &[],
    modules: false,
    values: &[
        "-c",
        "--config",
        "--import-map",
        "--lock",
        "--cert",
        "--location",
    ],
    stdin: &[],
    subcommands: &["run", "serve"],
    named_only: false,
};

const BUN: Language = Language {
    shell: false,
    code: &["-e", "--eval", "-p", "--print"],
    letters: &[],
    files: &["-r", "--preload"],
    modules: true,
    values: &["--cwd", "--env-file", "-c", "--config"],
    stdin: &[],
    subcommands: &["run"],
    named_only: true,
};

/// How `program` is given the file it runs, if it is one that runs a file.
fn language(program: &str) -> Option<&'static Language> {
    let python = program
        .strip_prefix("python")
        .is_some_and(|version| version.chars().all(|c| c.is_ascii_digit() || c == '.'));
    match program {
        _ if SHELLS.contains(&program) => Some(&SHELL),
        _ if python => Some(&PYTHON),
        "node" | "nodejs" => Some(&NODE),
        "ruby" => Some(&RUBY),
        "perl" => Some(&PERL),
        "deno" => Some(&DENO),
        "bun" => Some(&BUN),
        _ => None,
    }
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
                Use::Runs(word) => format!("runs {}", word.text),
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
        assert_eq!(
            runs("node -r dotenv/config s"),
            ["runs s"],
            "the module is no path"
        );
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
        assert_eq!(of("bash < in.sh > out.sh"), ["names in.sh"]);
        assert_eq!(of("command -v /opt/x"), ["names -v", "names /opt/x"]);
    }
}
