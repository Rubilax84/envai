//! A file a command downloads and a later one runs, told by the file's
//! name: on one line or many, with flags before it, under `sudo` or `env`.
//! Only the text is read; what is really downloaded is never looked at.

use super::{
    checks::{Check, Hit, Text},
    nested::Nested,
    runs::{self, Use},
    shell::{self, Redirect, Word},
};

/// The most downloads of one file kept in mind, the latest of them.
const KEPT: usize = 64;

pub struct FetchedThenRun;

impl Check for FetchedThenRun {
    fn find(&self, text: &Text) -> Vec<Hit> {
        let fetches = |line: &str| line.contains("curl") || line.contains("wget");
        if !fetches(text.lower) {
            return Vec::new();
        }
        let mut saved: Vec<String> = Vec::new();
        let mut hits = Vec::new();
        let mut nested = Nested::of(text.clean);
        for (at, line) in text.clean.lines().enumerate() {
            // Most lines neither download nor name what was: not parsed.
            let named = saved.iter().any(|file| line.contains(name(file)));
            if !(named || fetches(&line.to_lowercase())) {
                continue;
            }
            let mut parsed = shell::parse(line);
            for command in &mut parsed.commands {
                past_prompt(command);
            }
            for (command, uses) in parsed.commands.iter().zip(runs::all(&parsed)) {
                if !saved.is_empty()
                    && !only_reads(command)
                    && runs_one(uses, &saved, &mut nested, 1)
                {
                    hits.push(Hit {
                        line: at + 1,
                        excerpt: line.chars().take(120).collect(),
                    });
                    break;
                }
                saved.extend(downloaded(command));
                saved.drain(..saved.len().saturating_sub(KEPT));
            }
            if hits.len() == super::HITS {
                break;
            }
        }
        hits
    }
}

/// Leaves a command without what a page or a build file writes before it.
fn past_prompt(command: &mut Vec<Word>) {
    let shown = ["$", "%", "-", "RUN", "run:"];
    let start = command
        .iter()
        .position(|word| !shown.contains(&word.text.as_str()));
    command.drain(..start.unwrap_or(command.len()));
}

/// Whether a command, `depth` deep inside others, that uses its words so runs
/// one of the files `saved`.
fn runs_one(uses: Vec<Use>, saved: &[String], nested: &mut Nested, depth: usize) -> bool {
    uses.into_iter().any(|used| match used {
        Use::Runs(word, _) | Use::Program(word) => {
            saved.iter().any(|file| is_same(file, &word.text))
        }
        Use::Inner(code, _) if nested.reads(&code, depth) => {
            let parsed = shell::parse(&code);
            runs::all(&parsed).any(|uses| runs_one(uses, saved, nested, depth + 1))
        }
        Use::Printed(word, runner) if nested.reads(&word, depth) => {
            runs_one(runs::printed(&word, runner), saved, nested, depth + 1)
        }
        Use::Inner(..) | Use::Printed(..) | Use::Cd(_) | Use::Names(_) => false,
    })
}

/// `bash -n x.sh` reads a script and runs nothing, unless a `+n` after it
/// takes that back.
fn only_reads(command: &[Word]) -> bool {
    let mut words = command.iter().map(|word| word.text.as_str());
    let shell = words.any(runs::is_shell);
    let flags: Vec<&str> = words
        .take_while(|word| word.starts_with(['-', '+']))
        .collect();
    shell && flags == ["-n"]
}

/// One file by two names: the same path, or, where either is a bare name
/// (the folder was changed between, or is given apart), the same name.
fn is_same(saved: &str, run: &str) -> bool {
    let bare = |path: &str| path.trim_start_matches("./").to_owned();
    let (saved, run) = (bare(saved), bare(run));
    match saved.contains('/') && run.contains('/') {
        true => saved == run,
        false => name(&saved) == name(&run),
    }
}

fn name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// The files `command` downloads to, where it is a download.
fn downloaded(command: &[Word]) -> Vec<String> {
    let tool = command.iter().position(|word| {
        let name = name(&word.text);
        name == "curl" || name == "wget"
    });
    let Some(at) = tool.filter(|&at| command[..at].iter().all(is_before)) else {
        return Vec::new();
    };
    let wget = name(&command[at].text) == "wget";
    let (mut files, mut remote) = (Vec::new(), wget);
    let mut words = command[at + 1..].iter().peekable();
    while let Some(word) = words.next() {
        match (&word.redirect, output(&word.text, wget)) {
            (Some(Redirect::Out), _) => files.push(word.text.clone()),
            (Some(_), _) | (None, Output::None) => {}
            (None, Output::Here(file)) => files.push(file.to_owned()),
            (None, Output::Next) => files.extend(words.next().map(|word| word.text.clone())),
            (None, Output::Remote) => remote = true,
        }
    }
    if files.is_empty() && remote {
        let words = command[at + 1..].iter().map(|word| word.text.as_str());
        files.extend(words.filter_map(of_address));
    }
    files.retain(|file| !name(file).is_empty() && file != "-");
    files
}

/// A word that leaves the one after it the program.
fn is_before(word: &Word) -> bool {
    let text = word.text.as_str();
    matches!(
        name(text),
        "sudo" | "env" | "exec" | "command" | "time" | "nohup" | "if" | "then" | "!" | "{"
    ) || text.starts_with('-')
        || runs::assignment(text).is_some()
}

/// What a word of a download says of where it is kept.
#[derive(Debug, PartialEq)]
enum Output<'a> {
    None,
    Here(&'a str),
    /// The next word names it.
    Next,
    /// Under the name the address ends with.
    Remote,
}

fn output(word: &str, wget: bool) -> Output<'_> {
    let (long, letter) = match wget {
        true => ("--output-document", 'O'),
        false => ("--output", 'o'),
    };
    if let Some(rest) = word.strip_prefix(long) {
        return match rest.strip_prefix('=') {
            Some(file) => Output::Here(file),
            None if rest.is_empty() => Output::Next,
            None => Output::None,
        };
    }
    if !wget && (word == "--remote-name" || word == "--remote-name-all") {
        return Output::Remote;
    }
    let Some(group) = word.strip_prefix('-').filter(|it| !it.starts_with('-')) else {
        return Output::None;
    };
    // Letters of one dash end at the first that takes a value.
    let valued = match wget {
        true => "OPoatTUeiQwB",
        false => "odHXAuebcxmETFKwrCDzUtyYQ",
    };
    for (at, flag) in group.char_indices() {
        let rest = &group[at + flag.len_utf8()..];
        if flag == letter {
            return match rest {
                "" => Output::Next,
                file => Output::Here(file),
            };
        }
        if !wget && flag == 'O' {
            return Output::Remote;
        }
        if valued.contains(flag) {
            return Output::None;
        }
    }
    Output::None
}

/// The name a file at the address `word` is kept under.
fn of_address(word: &str) -> Option<String> {
    let (_, rest) = word.split_once("://")?;
    let path = rest.split(['?', '#']).next()?;
    let (_, file) = path.rsplit_once('/')?;
    (!file.is_empty()).then(|| file.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const URL: &str = "https://example.invalid/d/a.sh";

    fn lines(clean: &str) -> Vec<usize> {
        let lower = clean.to_ascii_lowercase();
        let text = Text {
            raw: clean,
            clean,
            lower: &lower,
            markup: false,
        };
        let hits = FetchedThenRun.find(&text);
        hits.iter().map(|hit| hit.line).collect()
    }

    #[test]
    fn a_download_run_later_is_found_however_it_is_kept() {
        for kept in [
            format!("curl -o a.sh {URL}"),
            format!("curl {URL} -fsSLo a.sh"),
            format!("curl -oa.sh {URL}"),
            format!("curl --output a.sh {URL}"),
            format!("curl --output=./a.sh {URL}"),
            format!("curl {URL} > a.sh"),
            format!("curl -fsSLO {URL}"),
            format!("curl --remote-name {URL}?v=1"),
            format!("wget {URL}"),
            format!("wget -qO a.sh {URL}"),
            format!("wget -O/tmp/a.sh {URL}"),
            format!("wget --output-document=a.sh {URL}"),
            format!("sudo X=1 /usr/bin/curl -o a.sh {URL}"),
            format!("$ curl -o a.sh {URL}"),
            format!("RUN curl -o a.sh {URL}"),
        ] {
            assert_eq!(
                lines(&format!("{kept}\necho ok\nbash a.sh\n")),
                [3],
                "{kept}"
            );
            assert_eq!(lines(&format!("{kept} && bash -x a.sh")), [1], "{kept}");
        }
    }

    #[test]
    fn it_is_found_however_it_is_run() {
        for run in [
            "bash -x a.sh",
            "bash -n +n a.sh",
            "bash -n -x a.sh",
            "python3 -u a.sh",
            "perl -n a.sh",
            "sudo -E bash -e a.sh",
            "env X=1 bash a.sh",
            ". a.sh",
            "bash - a.sh",
            "bash < a.sh",
            "chmod +x a.sh && ./a.sh",
            "cd /tmp && sh /tmp/a.sh",
            "$ bash a.sh",
            "cat a.sh | sh",
            "$ cat a.sh | sed 1d | sudo sh",
            "eval bash a.sh",
            "eval \"$(cat a.sh)\"",
            "sh -c 'eval \"$(cat a.sh)\"'",
            "bash <(cat a.sh)",
            "find . -exec sh a.sh ';'",
            "ls | xargs sh a.sh",
            "cat a.sh | python3",
            "node - < a.sh",
            "python3 <(cat a.sh)",
            "make -f a.sh",
        ] {
            let found = lines(&format!("curl -o a.sh {URL}\n{run}"));
            assert_eq!(found, [2], "{run}");
        }
    }

    #[test]
    fn what_runs_something_else_or_only_reads_is_left() {
        for (kept, run) in [
            ("curl -o a.sh", "bash b.sh"),
            ("curl -o /tmp/a.sh", "bash ./scripts/a.sh"),
            ("curl -o a.sh", "bash -n a.sh"),
            ("curl -o a.sh", "cat a.sh"),
            ("curl -o a.sh", "# bash a.sh"),
            ("curl -o a.sh", "cat a.sh | grep sh"),
            ("curl -o a.sh", "cat a.sh | bash -n"),
            ("curl -o a.sh", "echo \"$(cat a.sh)\""),
            ("curl -o a.sh", "sh -c \"$(cat b.sh)\" a.sh"),
            ("curl -o a.json", "python3 -m json.tool a.json"),
            ("curl -o a.json", "node --no-warnings build.js"),
            ("curl -o a.json", "cat a.json | python3 -m json.tool"),
            ("curl -o a.json", "node build.js < a.json"),
            ("curl -o a.json", "make a.json"),
            ("curl -o a.sh", "python3 <(echo 'sh a.sh')"),
            // Printed, not kept.
            ("curl", "bash a.sh"),
            ("wget -O -", "bash a.sh"),
            ("curl --output-dir x", "bash a.sh"),
            // The `o` is of what `-d` sends.
            ("curl -dxoa.sh", "bash a.sh"),
            // No download of its own.
            ("echo curl -o a.sh", "bash a.sh"),
            ("curl 2> a.sh -s", "bash b.sh"),
        ] {
            let found = lines(&format!("{kept} {URL}\n{run}"));
            assert!(found.is_empty(), "{kept} / {run}");
        }
        // Deeper than is read, which is told of by itself.
        let deep = format!("{}bash a.sh", "eval ".repeat(20));
        assert!(lines(&format!("curl -o a.sh {URL}\n{deep}")).is_empty());
        // Run before it is downloaded: another file then.
        assert!(lines(&format!("bash a.sh\ncurl -o a.sh {URL}")).is_empty());
        assert!(lines("wget https://example.invalid/ && bash index.html").is_empty());
    }

    #[test]
    fn it_stops_at_the_lines_a_rule_tells_of_and_the_downloads_it_keeps() {
        let all = super::super::HITS;
        let again = format!("curl -o a.sh {URL}\n{}", "bash a.sh\n".repeat(3 * all));
        assert_eq!(lines(&again).len(), all);

        let many = |count: usize| {
            let other = |at| format!("curl -o b{at}.txt {URL}\n");
            let others: String = (0..count).map(other).collect();
            lines(&format!("curl -o a.sh {URL}\n{others}bash a.sh\n")).len()
        };
        assert_eq!(many(KEPT - 1), 1);
        assert_eq!(many(KEPT), 0);
    }
}
