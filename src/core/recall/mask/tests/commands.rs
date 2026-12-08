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

#[test]
fn masks_the_password_switch_of_a_login_and_of_mysql() {
    for (line, shown) in [
        (
            "docker login -p hunter2xyz registry.example.com",
            "docker login -p [masked] registry.example.com",
        ),
        (
            "docker login -u x -p hunter2xyz",
            "docker login -u x -p [masked]",
        ),
        (
            "sudo podman login -p 'a b'",
            "sudo podman login -p '[masked]'",
        ),
        (
            "cd x && docker login -p pw",
            "cd x && docker login -p [masked]",
        ),
        (
            "mysql -uroot -phunter2xyz app",
            "mysql -uroot -p[masked] app",
        ),
        (
            "/usr/bin/mysqldump -pS3cr3t db",
            "/usr/bin/mysqldump -p[masked] db",
        ),
        (
            r#"{"command": "mysql -ppw"}"#,
            r#"{"command": "mysql -p[masked]"}"#,
        ),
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
