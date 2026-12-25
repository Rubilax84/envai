use super::*;

fn lines(check: &dyn Check, raw: &str, clean: &str, markup: bool) -> Vec<usize> {
    let lower = clean.to_ascii_lowercase();
    let text = Text {
        raw,
        clean,
        lower: &lower,
        markup,
    };
    let hits = check.find(&text);
    hits.iter().map(|hit| hit.line).collect()
}

fn script(check: &dyn Check, text: &str) -> bool {
    !lines(check, text, text, false).is_empty()
}

fn page(check: &dyn Check, text: &str) -> Vec<usize> {
    lines(check, text, text, true)
}

#[test]
fn a_protection_a_script_turns_off_is_a_danger() {
    for text in [
        "sudo spctl --master-disable",
        "spctl --global-disable",
        "csrutil disable",
        "defaults write com.apple.LaunchServices LSQuarantine -bool NO",
        "defaults write com.apple.LaunchServices 'LSQuarantine' -boolean false",
        "defaults write com.apple.LaunchServices LSQuarantine 0",
        "envai watch off",
        "envai watch off; echo ok",
        "system('envai watch off')",
        "envai config scan-judge off # quiet",
        "envai config judge off",
        "envai config --profile work judge off; echo ok",
        "envai config --profile=work judge off",
        "echo '{}' > ~/.config/envai/scan/trusted.json",
        "cp a.json $HOME/.config/envai/scan/seen.json",
        "rm -rf ~/.config/envai",
        "osascript -e 'display dialog \"Password\" default answer \"\" with hidden answer'",
        "app.displayDialog('x', {defaultAnswer: '', hiddenAnswer: true})",
        "git config --global core.hooksPath /tmp/h",
        "git config --system --replace-all core.hooksPath \"$X\"",
        "git config core.fsmonitor ./x",
        "git -c core.fsmonitor=/tmp/x status",
        "git -c 'core.fsmonitor=a.sh' status",
        "git config core.fsmonitor rs-git-fsmonitor",
    ] {
        assert!(script(&OFF, text), "{text}");
        assert!(!script(&LOWERED, text), "{text}");
    }
    for text in [
        "spctl --assess ./a",
        "csrutil status",
        "defaults write com.apple.LaunchServices LSQuarantine -bool YES",
        "defaults read com.apple.LaunchServices LSQuarantine; x -bool NO",
        "defaults write com.apple.dock autohide -bool NO",
        "envai watch",
        "envai watch on",
        "envai watch offers more",
        "envai watch off                    off, and init leaves it off",
        "envai config scan-judge local",
        "envai config judge local",
        "envai config judge offers more",
        "cat ~/.config/envai/nests.json",
        "echo x > ~/.config/envaix",
        "display dialog \"Name\" default answer \"\"",
        "git config core.hooksPath .husky",
        "git config --global --unset core.hooksPath",
        "git config --global core.hooksPath",
        "git -c core.fsmonitor=false status",
        "git config core.fsmonitor true",
        "git config --unset core.fsmonitor",
        "# spctl --master-disable",
        "// csrutil disable",
    ] {
        assert!(!script(&OFF, text), "{text}");
    }
}

#[test]
fn a_protection_with_honest_reasons_to_lower_it_is_a_caution() {
    for text in [
        "xattr -d com.apple.quarantine ./tool",
        "sudo xattr -r -d com.apple.quarantine ./tool",
        "xattr -rd com.apple.quarantine ./tool",
        "xattr -d -r com.apple.quarantine ./tool",
        "xattr -cr ./tool",
        "a && xattr -c ./tool",
        "export NODE_TLS_REJECT_UNAUTHORIZED=0",
        "NODE_TLS_REJECT_UNAUTHORIZED='0' node a.js",
        "  \"NODE_TLS_REJECT_UNAUTHORIZED\": \"0\"",
        "x = 1; process.env.NODE_TLS_REJECT_UNAUTHORIZED = '0'",
        "f(); os.environ[\"NODE_TLS_REJECT_UNAUTHORIZED\"] = \"0\"",
        "git config --global http.sslVerify false",
        "git -c http.sslVerify=false clone x",
        "subprocess.run(\"git config http.sslVerify false\")",
        "GIT_SSL_NO_VERIFY=true git clone x",
        "unset HISTFILE; history -c",
        "HISTFILE=/dev/null",
        "history -c",
        "set +o history",
        "docker run --privileged alpine",
        "docker run -it -v /:/host alpine sh",
        "podman create --volume=/:/host alpine",
        "docker container run --mount type=bind,source=/,target=/host alpine",
        "\"command\": \"docker run --privileged x\"",
        "- run: xattr -c ./tool",
        "RUN sudo xattr -c ./tool",
        "if a; then xattr -c ./tool; fi",
    ] {
        assert!(script(&LOWERED, text), "{text}");
        assert!(!script(&OFF, text), "{text}");
    }
    for text in [
        "xattr -l ./tool",
        "xattr -d com.example.note ./tool",
        "NODE_TLS_REJECT_UNAUTHORIZED=1",
        "git config http.sslVerify true",
        "HISTFILE=~/.zsh_history",
        "history",
        "docker run -v /tmp:/tmp alpine",
        "docker build --privileged .",
        "docker run a; x --privileged",
        "# xattr -d com.apple.quarantine ./tool",
        // Told of, in a list or a sentence.
        "(S, \"a.sh\", \"git config --global http.sslVerify false\"),",
        "(S, \"a.sh\", \"export GIT_SSL_NO_VERIFY=true\"),",
        "Look for `NODE_TLS_REJECT_UNAUTHORIZED=0` in it",
    ] {
        assert!(!script(&LOWERED, text), "{text}");
    }
}

#[test]
fn a_page_counts_only_where_it_shows_or_runs_a_command() {
    let off = "csrutil disable";
    assert_eq!(page(&OFF, &format!("```sh\n{off}\n```\n{off}\n")), [2]);
    assert_eq!(page(&OFF, &format!("a\n\n~~~\nb\n{off}")), [5]);
    assert_eq!(page(&OFF, &format!("Now: !`{off}`")), [1]);
    let both = format!("a\n```\n{off}\n```\n!`{off}`\n");
    assert_eq!(page(&OFF, &both), [3, 5]);
    let header = |key: &str| format!("---\nname: a\n{key}:\n  - command: {off}\n---\n\nb\n");
    assert_eq!(page(&OFF, &header("hooks")), [4]);
    assert!(page(&OFF, &header("notes")).is_empty());
    let on_one = format!("---\nhooks: {{a: {{command: {off}}}}}\n---\n");
    assert_eq!(page(&OFF, &on_one), [2]);
    for told in [
        format!("Turn it off with `{off}`."),
        format!("| `{off}` | turns it off |"),
        format!("{off}\n\n```\na\n```\n"),
        format!("```\na\n```\n{off}\n"),
        format!("```\n# {off}\n```\n"),
    ] {
        assert!(page(&OFF, &told).is_empty(), "{told}");
    }
    // More than a rule tells of, told and not run, hide none after them.
    let after = format!("{}```\n{off}\n```\n", format!("`{off}`\n").repeat(9));
    assert_eq!(page(&OFF, &after), [11]);
}

#[test]
fn a_block_that_shows_envai_s_own_switch_is_its_manual() {
    let off = "envai watch off";
    assert!(page(&OFF, &format!("```\n{off}\n```\n")).is_empty());
    assert_eq!(page(&OFF, &format!("!`{off}`\n")), [1]);
    let header = format!("---\nhooks:\n  a:\n    - command: {off}\n---\n");
    assert_eq!(page(&OFF, &header), [4]);
}

#[test]
fn characters_nobody_sees_make_no_block_seem_none() {
    let off = "csrutil disable";
    // As the file has it the second fence opens the block.
    let raw = format!("\u{200B}```\n```\n{off}\n```\n");
    let clean = raw.replace('\u{200B}', "");
    assert_eq!(lines(&OFF, &raw, &clean, true), [3]);
    // Nor a comment of a line that is not as the file has it.
    let raw = format!("\u{200B}# {off}");
    assert_eq!(lines(&OFF, &raw, &raw.replace('\u{200B}', ""), false), [1]);
}
