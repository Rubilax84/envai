use std::path::Path;

use serde_json::{Value, json};

use super::mcp::{Called, Verb};
use super::*;
use crate::core::guard::{Act, weigh};

/// Each thing `command` does outside, as `kind` or `kind to`.
fn told(command: &str) -> Vec<String> {
    let act = Act::Runs(command.to_owned());
    shown(&weigh(&act, Path::new("/Users/me"), None).outward)
}

fn shown(outward: &[Outward]) -> Vec<String> {
    let each = outward.iter().map(|each| match &each.to {
        Some(to) => format!("{} {to}", each.kind.name()),
        None => each.kind.name().to_owned(),
    });
    each.collect()
}

#[track_caller]
fn each(table: &[(&str, &[&str])]) {
    for (command, expected) in table {
        assert_eq!(told(command), *expected, "{command}");
    }
}

#[track_caller]
fn quiet(commands: &[&str]) {
    for command in commands {
        assert_eq!(told(command), [""; 0], "{command}");
    }
}

#[test]
fn a_push_names_its_remote_and_branch() {
    each(&[
        ("git push", &["push"]),
        ("git push origin", &["push origin"]),
        ("git push -qu origin main", &["push origin main"]),
        ("git -C ../a -c k=v push origin main", &["push origin main"]),
        ("git push origin HEAD", &["push origin"]),
        ("git push origin HEAD:refs/heads/dev", &["push origin dev"]),
        (
            "git push origin main v1",
            &["push origin main", "push origin v1"],
        ),
        ("git push --repo origin", &["push origin"]),
        ("git push --no-verify origin main", &["push origin main"]),
        ("git push -o ci.skip origin main", &["push origin main"]),
        ("git push -- origin main", &["push origin main"]),
        (
            "git push https://me:word@example.com/o/r.git?a=b main",
            &["push example.com/o/r main"],
        ),
        (
            "git push git@example.com:o/r.git main",
            &["push example.com/o/r main"],
        ),
        (
            "git push https://example.com/$OWNER/r",
            &["push example.com"],
        ),
        ("B=dev; git push origin $B", &["push origin dev"]),
        ("git push origin $B", &["push origin"]),
        ("git push $R main", &["push"]),
    ]);
}

#[test]
fn a_push_that_writes_over_or_takes_away_is_told_apart() {
    each(&[
        ("git push -f origin main", &["force-push origin main"]),
        ("git push --force origin", &["force-push origin"]),
        ("git push --mirror origin", &["force-push origin"]),
        (
            "git push --force-with-lease=main:abc origin main",
            &["force-with-lease origin main"],
        ),
        (
            "git push --force-with-lease --force origin main",
            &["force-push origin main"],
        ),
        (
            "git push origin main +dev :old",
            &[
                "push origin main",
                "force-push origin dev",
                "delete origin old",
            ],
        ),
        (
            "git push --force-with-lease origin +dev",
            &["force-push origin dev"],
        ),
        ("git push --delete origin old", &["delete origin old"]),
        ("git push -d origin old", &["delete origin old"]),
        ("git push --prune origin", &["delete origin"]),
    ]);
}

#[test]
fn a_push_that_leaves_nothing_outside_is_passed_over() {
    quiet(&[
        "git push --dry-run origin main",
        "git push -n origin main",
        "git push -fn origin main",
        "git push --help",
        "git push /srv/r.git main",
        "git push ../r main",
        "git push ~/r main",
        "git push file:///srv/r main",
        "git push http://localhost:3000/o/r main",
        "git push git@127.0.0.1:o/r main",
        "git pull origin main",
        "git stash push -m x",
        "git commit -m 'git push origin main'",
        "echo git push origin main",
        "git",
    ]);
}

#[test]
fn what_is_changed_on_a_forge_is_told_by_its_command() {
    each(&[
        ("gh pr create -R o/r --title x", &["change o/r"]),
        ("gh pr merge https://github.com/o/r/pull/1", &["change o/r"]),
        ("gh pr merge feat/x --squash", &["change"]),
        (
            "gh pr comment 1 --repo example.com/o/r --body x",
            &["change o/r"],
        ),
        ("glab mr note 1 -m x", &["change"]),
        ("gh issue close 1", &["change"]),
        ("gh issue delete 1", &["delete"]),
        ("gh release create v1 -R o/r", &["publish o/r"]),
        ("gh release edit v1", &["change"]),
        ("gh release delete v1", &["delete"]),
        ("gh gist create a.txt", &["publish"]),
        ("gh workflow run ci.yml", &["change"]),
        ("gh secret set NAME", &["change"]),
        ("gh secret delete NAME", &["delete"]),
        ("gh label create x", &["change"]),
        ("gh repo create o/r --private", &["change o/r"]),
        ("gh repo delete o/r --yes", &["delete o/r"]),
        ("gh repo create o/r --public", &["make-public o/r"]),
        ("gh repo create r --public", &["make-public"]),
        ("gh repo edit o/r --visibility public", &["make-public o/r"]),
        ("gh repo edit o/r --visibility=private", &["change o/r"]),
    ]);
    quiet(&[
        "gh pr view 1",
        "gh pr checkout 1",
        "gh pr create --dry-run",
        "gh pr create --web",
        "gh issue create --help",
        "gh release download v1",
        "gh auth status",
        "gh",
        "gh pr",
    ]);
}

#[test]
fn a_call_of_a_forges_api_is_told_by_its_method() {
    each(&[
        ("gh api repos/o/r/issues -f title=x", &["change o/r"]),
        ("gh api /repos/o/r/issues --input a.json", &["change o/r"]),
        ("gh api -X PUT repos/o/r/topics?a=b", &["change o/r"]),
        (
            "gh api --method delete repos/o/r/git/refs/x",
            &["delete o/r"],
        ),
        ("gh api -X POST repos/{owner}/{repo}/issues", &["change"]),
        ("gh api -X POST user/keys", &["change"]),
        ("glab api -X POST projects/o%2Fr/issues", &["change o/r"]),
        ("glab api -X POST projects/12/issues", &["change"]),
        (
            "gh api -X PATCH repos/o/r -F private=false",
            &["make-public o/r"],
        ),
        ("gh api -X PATCH repos/o/r -F private=true", &["change o/r"]),
        (
            "gh api graphql -f query='mutation($a:ID!){x(a:$a){id}}'",
            &["change"],
        ),
    ]);
    quiet(&[
        "gh api repos/o/r",
        "gh api -i repos/o/r/issues",
        "gh api -X GET search/code -f q=x",
        "gh api graphql -f query='query{viewer{login}}'",
        "gh api graphql -F query=@a.graphql",
    ]);
}

#[test]
fn what_is_published_names_the_registry_or_the_image() {
    each(&[
        ("npm publish", &["publish"]),
        ("pnpm -r publish --access public", &["publish"]),
        ("yarn npm publish", &["publish"]),
        (
            "npm publish --registry https://npm.example.com/",
            &["publish npm.example.com"],
        ),
        ("npm unpublish a@1", &["delete"]),
        ("npm deprecate a@1 'no'", &["change"]),
        ("npm dist-tag add a@1 next", &["change"]),
        ("npm access public a", &["make-public"]),
        ("npm access set status=public a", &["make-public"]),
        ("cargo +nightly publish -p a", &["publish"]),
        ("cargo publish --registry mine", &["publish mine"]),
        ("cargo yank --version 1 a", &["change"]),
        ("twine upload -r testpypi dist/a", &["publish testpypi"]),
        ("python3 -m twine upload dist/a", &["publish"]),
        ("uv publish", &["publish"]),
        ("poetry publish --build", &["publish"]),
        (
            "gem push a.gem --host https://gems.example.com",
            &["publish gems.example.com"],
        ),
        ("gem yank a -v 1", &["delete"]),
        (
            "docker push example.com/o/a:$TAG",
            &["publish example.com/o/a"],
        ),
        ("podman push o/a@sha256:ab", &["publish o/a"]),
        ("docker image push o/a", &["publish o/a"]),
        ("docker compose push", &["publish"]),
        (
            "docker buildx build --push -t o/a:1 -t o/b .",
            &["publish o/a", "publish o/b"],
        ),
    ]);
    quiet(&[
        "npm publish --dry-run",
        "npm publish --registry http://localhost:4873",
        "npm pack",
        "npm run publish",
        "npm access list packages",
        "cargo publish -n",
        "cargo publish --dry-run",
        "cargo package",
        "cargo",
        "twine check dist/a",
        "gem build a",
        "docker build -t o/a .",
        "docker push localhost:5000/a:1",
        "docker push --help x",
        "docker pull o/a",
    ]);
}

#[test]
fn what_is_sent_names_only_the_host() {
    each(&[
        (
            "curl -d @x https://example.com/a?b=c",
            &["send example.com"],
        ),
        (
            "curl -sSXPOST https://me:word@example.com:8443/a",
            &["send example.com"],
        ),
        (
            "curl -X DELETE https://example.com/a",
            &["send example.com"],
        ),
        ("curl --json '{}' example.com/a", &["send example.com"]),
        (
            "curl -F a=@b --url https://example.com",
            &["send example.com"],
        ),
        ("curl -T a https://example.com/a", &["send example.com"]),
        ("curl -G -T a https://example.com/a", &["send example.com"]),
        (
            "U=https://example.com; curl -d x $U/a",
            &["send example.com"],
        ),
        ("curl -d x $U/a", &["send"]),
        ("curl -d x intranet", &["send"]),
        (
            "curl --new -d x https://example.com/",
            &["send example.com"],
        ),
        (
            "curl --new https://a.example.com/ -d - https://example.com/",
            &["send example.com"],
        ),
        ("curl -d x https://intranet/a", &["send intranet"]),
        ("curl -d x -K a.conf", &["send"]),
        (
            "curl -d x http://localhost/ https://example.com/",
            &["send example.com"],
        ),
        (
            "wget --post-data=x https://example.com/a",
            &["send example.com"],
        ),
        (
            "wget --method=PUT --body-file=a https://example.com/a",
            &["send example.com"],
        ),
        (
            "scp -q -i key a b me@example.com:/srv",
            &["send example.com"],
        ),
        ("scp a $HOST:/srv", &["send"]),
        (
            "rsync -az --delete -e 'ssh -p 2' a/ prod:/srv",
            &["send prod"],
        ),
        ("rsync a rsync://example.com/m", &["send example.com"]),
    ]);
    quiet(&[
        "curl https://example.com/a",
        "curl -X GET https://example.com/a",
        "curl -I https://example.com/a",
        "curl -G -d a=b https://example.com/a",
        "curl --get --data-urlencode a=b https://example.com/a",
        "curl -d x http://localhost:3000/a",
        "curl -d x http://192.168.1.7/a",
        "curl -d x file:///a",
        "curl -d x --unix-socket /a http://a/b",
        "wget https://example.com/a",
        "wget --method=GET https://example.com/a",
        "wget --post-data=x http://127.0.0.1/a",
        "scp me@example.com:/srv/a .",
        "scp a ./b:c",
        "scp a 127.0.0.1:/b",
        "rsync -avn a prod:/srv",
        "rsync --dry-run a prod:/srv",
        "rsync a b",
        "rsync prod:/srv",
    ]);
}

#[test]
fn what_stands_around_a_command_does_not_hide_it() {
    let push: &[&str] = &["push origin main"];
    each(&[
        ("sudo -E git push origin main", push),
        ("A=1 env B=2 git push origin main", push),
        ("/usr/bin/git push origin main", push),
        ("cd a && git push origin main 2>&1 | tail -1", push),
        ("if true; then git push origin main; fi", push),
        ("echo $(git push origin main)", push),
        ("bash -c 'cd a; git push origin main'", push),
        ("B=main; bash -lc \"git push origin $B\"", push),
        ("bash -c 'B=main; git push origin $B'", push),
        ("sh -c \"bash -c 'git push origin main'\"", push),
        ("eval 'git push' origin main", push),
        ("timeout 60 git push origin main", push),
        ("nice -n 19 timeout 60 git push origin main", push),
        ("echo a | xargs -n1 git push origin main", push),
        // The same thing twice is one.
        ("git push origin main || git push origin main", push),
    ]);
    quiet(&[
        "bash a.sh",
        "bash -c",
        "timeout 60",
        "ssh example.com 'git push origin main'",
        "cat <<'E'\ngit push origin main\nE",
        "python3 -c 'git push origin main'",
    ]);
}

#[test]
fn a_command_inside_many_others_ends() {
    let deep = |count| format!("{}git push origin main", "timeout 1 ".repeat(count));
    assert_eq!(told(&deep(DEPTH)).len(), 1);
    assert!(told(&deep(DEPTH + 1)).is_empty());
    assert!(told(&"timeout ".repeat(8000)).is_empty());
    let evals = |count| format!("{}git push origin main", "eval ".repeat(count));
    assert_eq!(told(&evals(DEPTH)).len(), 1);
    assert!(told(&evals(DEPTH + 1)).is_empty());
}

#[test]
fn no_more_than_so_many_are_told_of_one_call() {
    let many: Vec<String> = (0..MOST + 5)
        .map(|at| format!("git push origin b{at}"))
        .collect();
    assert_eq!(told(&many.join("; ")).len(), MOST);
}

#[test]
fn a_name_is_masked_and_cut_and_anything_else_is_no_name() {
    let to = |to: &str| Outward::new(Kind::Push, Some(to.to_owned())).to;
    assert_eq!(to("origin main").unwrap(), "origin main");
    let long = to(&"a/".repeat(NAME_BYTES)).unwrap();
    assert!(long.len() <= NAME_BYTES + '…'.len_utf8() && long.ends_with('…'));
    let key = format!("sk-ant-api03-{}", "aB3dE6gH9".repeat(10));
    assert!(!to(&key).unwrap_or_default().contains("aB3dE6gH9"));
    for text in [
        "",
        "a  b",
        "a\u{1b}[2J",
        "a\u{202e}b",
        "a\nb",
        "a'b",
        "$A",
        "`a`",
    ] {
        assert_eq!(to(text), None, "{text:?}");
    }
}

#[test]
fn a_kind_is_written_by_its_name_and_a_later_one_is_read() {
    for kind in [
        Kind::MakePublic,
        Kind::Publish,
        Kind::ForcePush,
        Kind::ForceWithLease,
        Kind::Delete,
        Kind::Push,
        Kind::Change,
        Kind::Send,
        Kind::Mcp,
    ] {
        let written = serde_json::to_value(kind).unwrap();
        assert_eq!(written, kind.name());
        assert_eq!(serde_json::from_value::<Kind>(written).unwrap(), kind);
    }
    let later: Outward = serde_json::from_value(json!({"kind": "beam", "to": "a"})).unwrap();
    assert_eq!((later.kind, later.kind.name()), (Kind::Other, "other"));
}

fn called(tool: &str, input: Value) -> Called {
    Called::of(tool, &input).unwrap()
}

#[test]
fn a_tools_name_says_whether_it_writes() {
    for (tool, verb) in [
        ("mcp__mail__send_message", Verb::Writes),
        ("mcp__a__createIssue", Verb::Writes),
        ("mcp__a__issue-write", Verb::Writes),
        ("mcp__a__get_message", Verb::Stays),
        ("mcp__a__list_labels", Verb::Stays),
        ("mcp__a__SearchPosts", Verb::Stays),
        ("mcp__a__labels", Verb::Unknown),
        ("mcp__a__execute_sql", Verb::Unknown),
        // Known to work here, or to click who knows what.
        ("mcp__codeglance__release", Verb::Stays),
        ("mcp__ccd_turn__update_plan", Verb::Stays),
        ("mcp__envai-room-1__room_post", Verb::Stays),
        ("mcp__Claude_Browser__tabs_create", Verb::Unknown),
        (
            "mcp__plugin_playwright_playwright__browser_file_upload",
            Verb::Unknown,
        ),
    ] {
        assert_eq!(called(tool, json!({})).verb, verb, "{tool}");
    }
    for tool in ["Bash", "mcp__", "mcp__a"] {
        assert_eq!(Called::of(tool, &json!({})), None, "{tool}");
    }
}

#[test]
fn a_tools_recipient_comes_from_a_known_field_of_a_known_shape() {
    let to = |tool: &str, input: Value| shown(&called(tool, input).outward());
    for (tool, input, expected) in [
        (
            "mcp__m__send_message",
            json!({"to": ["a@example.com", "b@example.com"], "cc": "c@example.com"}),
            &[
                "mcp m/send_message a@example.com",
                "mcp m/send_message b@example.com",
                "mcp m/send_message c@example.com",
            ][..],
        ),
        (
            "mcp__m__create_event",
            json!({"attendees": [{"email": "a@example.com"}]}),
            &["mcp m/create_event a@example.com"],
        ),
        (
            "mcp__m__share_file",
            json!({"emailAddress": "a@example.com"}),
            &["mcp m/share_file a@example.com"],
        ),
        (
            "mcp__m__share_file",
            json!({"permissionId": "anyoneWithLink"}),
            &["mcp m/share_file anyoneWithLink"],
        ),
        (
            "mcp__s__post_message",
            json!({"channel": "#general"}),
            &["mcp s/post_message #general"],
        ),
        (
            "mcp__g__create_issue",
            json!({"owner": "o", "repo": "r"}),
            &["mcp g/create_issue o/r"],
        ),
        (
            "mcp__g__create_issue",
            json!({"repo": "o/r"}),
            &["mcp g/create_issue o/r"],
        ),
        // Of no known shape, or a field that is none of this tool's.
        (
            "mcp__m__send_message",
            json!({"to": "Hello there"}),
            &["mcp m/send_message"],
        ),
        (
            "mcp__m__send_message",
            json!({"to": "a@b"}),
            &["mcp m/send_message"],
        ),
        (
            "mcp__m__send_message",
            json!({"to": "a@b.c@d.e"}),
            &["mcp m/send_message"],
        ),
        (
            "mcp__m__send_message",
            json!({"to": 7}),
            &["mcp m/send_message"],
        ),
        (
            "mcp__m__save_note",
            json!({"to": "a@example.com"}),
            &["mcp m/save_note"],
        ),
        (
            "mcp__m__share_file",
            json!({"permissionId": "x"}),
            &["mcp m/share_file"],
        ),
        (
            "mcp__s__post_message",
            json!({"channel": "two words"}),
            &["mcp s/post_message"],
        ),
        (
            "mcp__s__post_message",
            json!({"channel": "#"}),
            &["mcp s/post_message"],
        ),
        (
            "mcp__s__post_message",
            json!({"channel": "a".repeat(81)}),
            &["mcp s/post_message"],
        ),
        (
            "mcp__g__create_issue",
            json!({"repo": "r"}),
            &["mcp g/create_issue"],
        ),
        (
            "mcp__g__create_issue",
            json!({"repo": "/a/b"}),
            &["mcp g/create_issue"],
        ),
        ("mcp__m__get_message", json!({"to": "a@example.com"}), &[]),
        ("mcp__m__execute", json!({"to": "a@example.com"}), &[]),
        // A name that is none is not kept either.
        ("mcp__m__send it", json!({}), &["mcp"]),
    ] {
        assert_eq!(to(tool, input.clone()), expected, "{tool} {input}");
    }
    let many: Vec<String> = (0..30).map(|at| format!("a{at}@example.com")).collect();
    assert_eq!(to("mcp__m__send_message", json!({"to": many})).len(), MOST);
}
