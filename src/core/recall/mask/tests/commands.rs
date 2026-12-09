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

#[test]
fn masks_the_password_switch_of_the_program_the_command_runs() {
    for (line, shown) in [
        (
            "docker login -u x -p S3cr3t!Pa55w0rd registry.example.com",
            "docker login -u x -p [masked] registry.example.com",
        ),
        ("docker login -p hunter2xyz", "docker login -p [masked]"),
        ("docker login -phunter2", "docker login -p[masked]"),
        (
            "mysql -uroot -pS3cr3t!Pa55w0rd app",
            "mysql -uroot -p[masked] app",
        ),
        (
            "run mysql -uroot -phunter2pony in a shell",
            "run mysql -uroot -p[masked] in a shell",
        ),
        ("/usr/bin/mariadb -phunter2", "/usr/bin/mariadb -p[masked]"),
        ("mysqldump -phunter2 db", "mysqldump -p[masked] db"),
        (
            "redis-cli -a hunter2pony ping",
            "redis-cli -a [masked] ping",
        ),
        (
            "sshpass -p 'hunter two' ssh host",
            "sshpass -p '[masked]' ssh host",
        ),
        ("sshpass -phunter2 ssh host", "sshpass -p[masked] ssh host"),
        (
            "openssl enc -aes-256-cbc -k hunter2pony -in f",
            "openssl enc -aes-256-cbc -k [masked] -in f",
        ),
        ("az login -u bob -p hunter2", "az login -u bob -p [masked]"),
        ("cd x && mysql -phunter2", "cd x && mysql -p[masked]"),
        (
            "curl -u alice:S3cr3t!Pa55w0rd https://x",
            "curl -u alice:[masked] https://x",
        ),
    ] {
        assert_eq!(mask(line), shown, "{line}");
        assert_eq!(mask(shown), shown, "masking twice: {line}");
    }
}

#[test]
fn the_program_is_looked_for_within_a_few_words_and_bytes() {
    let near = format!("mysql {}-phunter2", "-v ".repeat(11));
    let words = format!("mysql {}-phunter2", "-v ".repeat(12));
    let long = format!("mysql -u{} -phunter2", "x".repeat(110));
    let longer = format!("mysql -u{} -phunter2", "x".repeat(130));
    assert!(mask(&near).ends_with("-p[masked]"), "{near}");
    assert!(mask(&long).ends_with("-p[masked]"), "{long}");
    for plain in [words, longer] {
        assert_eq!(mask(&plain), plain);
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
        "mysql -p\napp",
        "mysql -u x; ls -phunter2",
        "mysql -u x | grep -phunter2",
        "mysqladmin -phunter2",
        "mysql-p hunter2",
        "mysql x-phunter2",
        "mysql x\nls -phunter2",
        "mysql x\r ls -phunter2",
        "mysql x & ls -phunter2",
        "mysql $(ls -phunter2)",
        "mysql `ls -phunter2`",
        "docker logout -p hunter2",
        "login -p hunter2",
        "redis-cli -a",
        "openssl enc -k -n",
        "docker login -p -u x",
        "docker login -p \"\"",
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
