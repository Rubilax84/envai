//! What the program of another language, or `make`, runs of what it is given
//! past the word that names its file.

use super::given::{in_a_project, sorted};
use super::*;

/// The files that `command` runs, by their names; those of them a shell
/// reads line by line; and what cannot be read of it.
fn run(command: &str, lines: Lines) -> (Vec<String>, Vec<String>, Vec<String>) {
    let found = in_a_project(command, lines);
    let run = found.files.iter().filter(|(_, runs)| *runs);
    let files = sorted(run.map(|(file, _)| file));
    (files, sorted(found.scripts.paths()), found.unread)
}

#[test]
fn what_is_fed_to_a_language_runs_as_its_code() {
    for command in [
        "cat a.txt | python3",
        "cat a.txt | python3 -u",
        "cat a.txt | python3 - x",
        "python3 < a.txt",
        "python3 - < a.txt",
        "< a.txt node",
        "node - x < a.txt",
        "node --input-type=module < a.txt",
        "ruby -w < a.txt",
        "perl - < a.txt",
        "perl -Ilibe -Mre -0xe < a.txt",
        "ruby -Ic -W:e < a.txt",
        "ruby -Ecp1251 < a.txt",
        "cat a.txt | python3 -Wmodule -Ximporttime",
        "deno run -A - < a.txt",
        "cat a.txt | bun run -",
        "cat a.txt | bun -",
        "cat a.txt | python3 /dev/stdin",
        "cat a.txt | node - --check",
        "cat a.txt | sed 1d | tee /tmp/x | sudo -u me python3.12",
        "(cat a.txt; echo x) | env X=1 timeout 5 python3",
        "cat a.txt | sh -c python3",
        "cat a.txt | tee >(python3)",
        "cat a.txt > >(python3)",
        "cat a.txt | echo $(python3)",
        "sh -c 'cat a.txt' | python3",
        "exec < a.txt; python3",
        "python3 <(cat a.txt)",
        "python3 < <(cat <(cat a.txt))",
        "cat <(cat a.txt) | python3",
        "echo \"$(cat a.txt)\" | python3",
        "python3 <<< \"$(cat a.txt)\"",
        "python3 <<< `cat a.txt`",
    ] {
        for lines in [Lines::Run, Lines::Script] {
            let (files, scripts, _) = run(command, lines);
            assert_eq!(files, ["a.txt"], "{command} {lines:?}");
            assert!(scripts.is_empty(), "{command}: no lines of a shell");
        }
    }
    assert_eq!(
        run("cd sub && cat c.txt | node", Lines::Script).0,
        ["c.txt"]
    );
}

#[test]
fn a_language_that_is_given_its_program_reads_what_it_is_fed_as_data() {
    for command in [
        "cat a.txt | python3 -m json.tool",
        "cat a.txt | python3 -c 'x'",
        "cat a.txt | node -e x",
        "cat a.txt | node -pe x",
        "cat a.txt | node gone.js",
        "node gone.js < a.txt",
        "cat a.txt | node --check",
        "cat a.txt | ruby -c",
        "cat a.txt | ruby -wc",
        "cat a.txt | ruby -ne'puts 1'",
        "cat a.txt | perl -pes/x/y/",
        "cat a.txt | perl -0777 -lanE'print'",
        "cat a.txt | python3 -mjson.tool",
        "cat a.txt | python3 -umjson.tool",
        "cat a.txt | jq .",
        "cat a.txt | deno fmt -",
        "cat a.txt | bun",
        "cat a.txt | bun run start",
        "cat a.txt | tee >(python3 -m json.tool)",
        "cat a.txt | grep x | python3 -m json.tool",
        "cat a.txt | xargs echo | python3",
        "cat a.txt; python3",
        "exec < a.txt; python3 -m json.tool",
        "echo 'sh a.txt' | python3",
        "python3 <<< 'sh a.txt'",
        "echo '; $(cat a.txt)' | python3",
    ] {
        let (files, _, _) = run(command, Lines::Script);
        assert!(files.is_empty(), "{command}: {files:?}");
    }
}

#[test]
fn a_shell_after_a_language_is_still_given_all_there_is() {
    for command in [
        "cat a.txt | (python3 -V; sh)",
        "cat a.txt | (sh -V; python3)",
        "exec < a.txt; python3 -V; sh",
        "cat a.txt | tee >(python3) >(sh)",
        "cat a.txt | echo $(python3; sh)",
        "cat a.txt | echo $(python3)$(sh)",
        "cat a.txt | python3 - $(sh)",
    ] {
        let (files, scripts, _) = run(command, Lines::Script);
        assert_eq!(
            (files, scripts.len()),
            (vec!["a.txt".into()], 1),
            "{command}"
        );
    }
}

#[test]
fn make_runs_the_file_it_is_given() {
    for command in [
        "make -f a.txt",
        "gmake -f a.txt all X=1",
        "make -fa.txt",
        "make -sf a.txt",
        "make -sfa.txt",
        "make all -f a.txt",
        "make --file=a.txt",
        "make --makefile a.txt",
        "make -j 2 -I sub --file a.txt",
        "make -C sub -f ../a.txt",
        "make -f - < a.txt",
        "cat a.txt | make -f -",
        "cat a.txt | make -C sub -f /dev/stdin",
        "sudo make -f a.txt",
        "printf 'x:\\n\\tsh a.txt\\n' | make -f -",
        "printf 'x:\\n\\t@sh a.txt\\n' | make -f -",
        "make -f - <<< 'x: ; -sh a.txt'",
        "exec < a.txt; sh -V; make -f -",
        "make -f <(cat a.txt)",
        "make -f - <<E\nx:\n\t@sh a.txt\nE",
        "cat <<E | make -f -\nx:\n\t@sh a.txt\nE",
        "make -f - <<-E\nx: ; @sh a.txt\nE",
    ] {
        for lines in [Lines::Run, Lines::Script] {
            let (files, scripts, _) = run(command, lines);
            assert_eq!(files, ["a.txt"], "{command} {lines:?}");
            assert_eq!(scripts, files, "{command}: its lines are a shell's");
        }
    }
    for command in [
        "make -C sub -f c.txt",
        "make -f c.txt --directory=sub",
        "make -Csub -f c.txt",
        "make --directory sub -f c.txt",
        "make -C sub -C ../sub -f c.txt",
        "make -C sub -f $CLAUDE_PROJECT_DIR/sub/c.txt",
    ] {
        assert_eq!(run(command, Lines::Run).0, ["c.txt"], "{command}");
    }
    let both = run("make -f a.txt -f b.txt", Lines::Run).0;
    assert_eq!(both, ["a.txt", "b.txt"]);
}

#[test]
fn make_without_a_file_named_runs_none() {
    for command in [
        "make",
        "make a.txt",
        "make -f",
        "make -- -f a.txt",
        "make -I a.txt x",
        "make -ofa.txt x",
        "make -o -fa.txt x",
        "make -Ifa.txt x",
        "make -C a.txt",
        "make -Wfa.txt x",
        "make -Efa.txt x",
        "make -s a.txt",
        "make --silent a.txt",
        "make --files=a.txt",
        "cat a.txt | make",
        "make -f gone.mk < a.txt",
        "makes -f a.txt",
    ] {
        let (files, _, _) = run(command, Lines::Script);
        assert!(files.is_empty(), "{command}: {files:?}");
    }
}

#[test]
fn a_hook_tells_of_what_a_language_or_make_runs_and_cannot_be_found() {
    for (command, unread) in [
        ("cat $x | python3", vec!["$x"]),
        ("node < gone.js", vec!["gone.js"]),
        ("ls | xargs python3", vec!["python3"]),
        ("ls | xargs cat | python3", vec!["cat"]),
        ("ls | xargs -n1 node --check", vec![]),
        ("ls | xargs python3 -m json.tool", vec![]),
        ("cat $x | python3 -m json.tool", vec![]),
        ("curl x | python3", vec![]),
        ("echo $x | python3", vec![]),
        ("make -f $x", vec!["$x"]),
        ("make -C $x -f a.txt", vec!["$x/a.txt"]),
        ("make -C $x all", vec![]),
    ] {
        assert_eq!(run(command, Lines::Run).2, unread, "{command}");
    }
}

#[test]
fn a_folder_make_goes_to_by_more_steps_than_a_path_holds_is_not_known() {
    let steps = |count: usize| format!("make {}-C sub -f c.txt", "-C . ".repeat(count));
    let (files, _, unread) = run(&steps(100), Lines::Run);
    assert_eq!((files, unread), (vec!["c.txt".to_owned()], vec![]));
    let (files, _, unread) = run(&steps(5000), Lines::Run);
    assert_eq!((files.len(), unread.len()), (0, 1), "told of");
}

#[test]
fn code_given_by_a_letter_of_a_flag_is_no_file_and_a_file_after_it_is_named() {
    for flags in [
        "perl -pe 's/x.y/z/'",
        "perl -ne 'print'",
        "perl -lane 'print'",
        "perl -i.bak -pe 's/x/y/'",
        "perl -pi -e 's/x/y/'",
        "perl -pes/x/y/",
        "perl -nE'$x=1'",
        "perl -Ilib -MList::Util=sum -we 'x'",
        "perl -wI lib -e 'x'",
        "perl -0777pe 'x'",
        "perl -de 1",
        "ruby -W0e 1",
        "ruby -ne 'puts 1'",
        "ruby -rjson -e 'x.y'",
        "ruby -neputs",
        "node -pe 'x.y'",
        "node --eval=x.y",
        "python3 -c 'x.y'",
        "python3 -cx.y",
    ] {
        let found = in_a_project(&format!("{flags} ./a.txt"), Lines::Run);
        let files = found
            .files
            .iter()
            .map(|(file, runs)| (sorted([file]), *runs));
        let files: Vec<_> = files.collect();
        assert_eq!(files, [(vec!["a.txt".to_owned()], false)], "{flags}");
        assert_eq!(found.unread, <[&str; 0]>::default(), "{flags}");
        let (files, _, _) = run(&format!("{flags} ./a.txt"), Lines::Script);
        assert!(files.is_empty(), "{flags}: {files:?}");
    }
    for flags in ["perl -e", "perl -pe", "node -e", "node -pe", "ruby -e"] {
        let found = in_a_project(&format!("{flags} ./a.txt"), Lines::Run);
        assert_eq!(found.files, [], "{flags}: that is the code");
    }
    for module in ["-m x.y", "-um x.y", "-mx.y", "-umx.y"] {
        let found = in_a_project(&format!("python3 {module} ./a.txt"), Lines::Run);
        assert_eq!((found.files, found.unread), (vec![], vec![]), "{module}");
    }
}

#[test]
fn a_file_after_a_flag_that_gives_no_code_is_run() {
    for command in [
        "perl -w a.txt",
        "perl -n a.txt",
        "perl -Ide a.txt",
        "perl -I lib a.txt",
        "perl -wI lib a.txt",
        "perl -i.bake a.txt",
        "perl -i a.txt",
        "perl -x a.txt",
        "perl -xde a.txt",
        "perl -0xe a.txt",
        "perl -d:e a.txt",
        "perl -dt:e a.txt",
        "perl -d a.txt",
        "perl -CSE a.txt",
        "perl -F: a.txt",
        "ruby -w a.txt",
        "ruby -c a.txt",
        "ruby -wc a.txt",
        "ruby -n a.txt",
        "ruby -Ide a.txt",
        "ruby -rset a.txt",
        "ruby -W:no-deprecated a.txt",
        "ruby -W0 a.txt",
        "python3 -u a.txt",
        "python3 -uW ignore a.txt",
        "python3 -Wmodule a.txt",
        "python3 -Xc a.txt",
    ] {
        for lines in [Lines::Run, Lines::Script] {
            let (files, _, unread) = run(command, lines);
            assert_eq!((files, unread), (vec!["a.txt".into()], vec![]), "{command}");
        }
    }
}
