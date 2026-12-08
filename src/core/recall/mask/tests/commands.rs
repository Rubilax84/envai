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
        "tool --token: x",
        "tool --password [masked] -v",
        "a--token x",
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
