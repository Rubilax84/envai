use crate::core::recall::mask::mask;

#[test]
fn masks_the_value_of_a_long_flag_that_names_a_secret() {
    for (line, shown) in [
        ("gh api --token 0123456789abcdef", "gh api --token [masked]"),
        ("gh api --token=0123456789abcdef", "gh api --token=[masked]"),
        (
            "tool --password hunter2xyz -v",
            "tool --password [masked] -v",
        ),
        (r#"tool --api-key "a b""#, r#"tool --api-key "[masked]""#),
        (
            "[\"--token\", \"x\"] --token\tabc",
            "[\"--token\", \"x\"] --token\t[masked]",
        ),
        ("--secret=abc", "--secret=[masked]"),
    ] {
        assert_eq!(mask(line), shown, "{line}");
    }
}

#[test]
fn leaves_long_flags_that_only_start_with_a_secret_word_or_lack_a_value() {
    for plain in [
        "tool --token-count 5",
        "docker login --password-stdin",
        "tool --token --verbose",
        "tool --token",
        "tool --token=",
        "tool --password [masked] -v",
        "tool --key abc",
    ] {
        assert_eq!(mask(plain), plain);
    }
}

/// A switch that says secret only to one program has no rule of its own:
/// a random password after it is masked by the backstop, a word is not.
#[test]
fn a_random_password_after_any_switch_is_masked_by_the_backstop() {
    for (line, shown) in [
        (
            "docker login -u x -p S3cr3t!Pa55w0rd registry.example.com",
            "docker login -u x -p [masked] registry.example.com",
        ),
        (
            "mysql -uroot -pS3cr3t!Pa55w0rd app",
            "mysql -uroot [masked] app",
        ),
        (
            "curl -u alice:S3cr3t!Pa55w0rd https://x",
            "curl -u alice:[masked] https://x",
        ),
        ("docker login -p hunter2xyz", "docker login -p hunter2xyz"),
    ] {
        assert_eq!(mask(line), shown, "{line}");
    }
}

#[test]
fn leaves_a_p_that_is_a_port_a_folder_or_a_prompt() {
    let far = format!("docker login {} -p pw", "-u x ".repeat(60));
    for plain in [
        "docker run -p 8080:80 nginx",
        "mkdir -p dir",
        "ssh -p2222 host",
        "mysql -p app",
        "docker login -phunter2",
        "docker login -p -u x",
        "docker -p x",
        "echo x; -p y",
        "-p 8080",
        "x-p y",
        far.as_str(),
    ] {
        assert_eq!(mask(plain), plain);
    }
}

#[test]
fn masks_the_password_a_user_flag_gives() {
    for (line, shown) in [
        (
            "curl -u admin:Sommer2024haus https://x",
            "curl -u admin:[masked] https://x",
        ),
        ("curl --user admin:pw -v", "curl --user admin:[masked] -v"),
        ("curl --user=admin:pw", "curl --user=admin:[masked]"),
        (
            "curl -u \"admin:pw x\" https://x",
            "curl -u \"admin:[masked]\" https://x",
        ),
        ("curl -u admin:a:b", "curl -u admin:[masked]"),
        ("curl -u admin:pw\"", "curl -u admin:[masked]\""),
    ] {
        assert_eq!(mask(line), shown, "{line}");
        assert_eq!(mask(shown), shown, "masking twice: {line}");
    }
    for plain in [
        "docker run -u 1000:1000 img",
        "curl -u admin: https://x",
        "curl -u admin https://x",
        "curl -u $USER:$PASS https://x",
        "curl -u \"admin:pw",
        "a-u admin:pw",
        "ps -u",
    ] {
        assert_eq!(mask(plain), plain, "{plain}");
    }
}

#[test]
fn a_flag_s_argument_ends_at_a_blank_whatever_it_holds() {
    for (line, shown) in [
        (
            "mysql --password=Winter)2024 x",
            "mysql --password=[masked] x",
        ),
        (
            "mysql --password Winter,2024; ls",
            "mysql --password [masked]; ls",
        ),
        ("\"--password x\"", "\"--password [masked]\""),
    ] {
        assert_eq!(mask(line), shown, "{line}");
        assert_eq!(mask(shown), shown, "masking twice: {line}");
    }
}
