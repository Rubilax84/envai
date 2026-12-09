use crate::core::recall::mask::{MASKED, mask};

#[test]
fn masks_key_value_forms_case_insensitively() {
    assert_eq!(mask("DB_PASSWORD=hunter2"), "DB_PASSWORD=[masked]");
    assert_eq!(mask("passwd: myPass2024"), "passwd: [masked]");
    assert_eq!(
        mask(r#""api_key": "secret123""#),
        r#""api_key": "[masked]""#
    );
    assert_eq!(mask(r#""apiKey": "s""#), r#""apiKey": "[masked]""#);
    assert_eq!(mask("access_key='xyz'"), "access_key='[masked]'");
    assert_eq!(mask("CLIENT_SECRET=abc, ok"), "CLIENT_SECRET=[masked]");
    assert_eq!(mask("auth_token: tok123456"), "auth_token: [masked]");
    assert_eq!(mask("DB_PASS=hunter2"), "DB_PASS=[masked]");
    assert_eq!(mask("dbPass=hunter2"), "dbPass=[masked]");
    assert_eq!(mask("password=[masked] x"), "password=[masked]");
    assert_eq!(mask("password:\nnext"), "password:\n[masked]");
    assert_eq!(mask(r#""password": """#), r#""password": """#);
}

#[test]
fn masks_values_with_blanks_around_the_separator() {
    assert_eq!(mask(r#"password = "hunter2""#), r#"password = "[masked]""#);
    assert_eq!(
        mask(r#"password = "hunter2xyz""#),
        r#"password = "[masked]""#
    );
    assert_eq!(mask("api_key = sk9f8a7b6c5d4e3f"), "api_key = [masked]");
    assert_eq!(mask("PASSWORD: s3cr3tValue"), "PASSWORD: [masked]");
    assert_eq!(mask("password : hunter2xyz"), "password : [masked]");
    assert_eq!(mask("secret\t=\ts3cr3tValue"), "secret\t=\t[masked]");
    assert_eq!(mask(r#"token := "abc""#), r#"token := "[masked]""#);
    assert_eq!(mask("secret = abc+def/ghi="), "secret = [masked]");
    assert_eq!(
        mask("password: correct-horse-battery"),
        "password: [masked]"
    );
    assert_eq!(mask("secret = abc.123def"), "secret = [masked]");
}

#[test]
fn leaves_code_that_assigns_or_types_a_secrets_name_with_blanks() {
    for code in [
        "let token = lexer.next();",
        "const apiKey = process.env.API_KEY;",
        "self.password = None",
        r#"access_token = resp.json()["access_token"]"#,
        "token = undefined",
        "secret = null",
        "fn check(token: &str)",
        "token: string",
        "password: Option<String>",
        "let token = tokens[0];",
        "token = config.v2.token",
        "secret = s3cr3t.value",
    ] {
        assert_eq!(mask(code), code);
    }
}

#[test]
fn masks_the_names_every_key_word_ends() {
    for line in [
        "PRIVATE_KEY=abc",
        "X-Api-Key: a1b2c3d4e5",
        "x-api-key: a1b2c3d4e5",
        "db_pwd=abc",
        "basic_auth=abc",
        "GOOGLE_CREDENTIALS=abc",
        "aws_credential: a1b2c3d4e5",
        "ssh_passphrase=abc",
        "stripeKey: a1b2c3d4e5",
        "DB_PASS=abc",
        "ADMIN_PASSWD=abc",
    ] {
        let (name, _) = line.split_once(['=', ':']).unwrap();
        let shown = mask(line);
        assert!(
            shown.starts_with(name) && shown.ends_with(MASKED),
            "{line} -> {shown}"
        );
    }
}

#[test]
fn masks_escaped_quotes_inside_a_json_encoded_string() {
    assert_eq!(
        mask(r#"export DB_PASSWORD=\"hunter2 and more\""#),
        r#"export DB_PASSWORD=\"[masked]\""#
    );
    assert_eq!(
        mask(r#"{\"api_key\": \"sk_abc def\"}"#),
        r#"{\"api_key\": \"[masked]\"}"#
    );
    assert_eq!(mask(r"secret=\'two words\'"), r"secret=\'[masked]\'");
}

#[test]
fn leaves_prose_code_and_names_that_only_start_with_a_secret_word() {
    for plain in [
        "password_field: input",
        "token_count = 3",
        "key: value",
        "monkey: banana",
        "PWD=/Users/someone/work",
        "OLDPWD=/tmp",
        "let kind = token::Kind;",
        "tokenizer: fast",
        "bypass=1",
        "compass: north",
    ] {
        assert_eq!(mask(plain), plain);
    }
    let long_name = format!("{}_password=abc", "a".repeat(56));
    assert_eq!(mask(&long_name), long_name, "a name past the cap is no key");
    let at_cap = format!("{}_password=abc", "a".repeat(55));
    assert!(
        mask(&at_cap).ends_with("=[masked]"),
        "a name at the cap is one"
    );
}

#[test]
fn a_key_inside_a_quoted_prompt_has_no_value() {
    for plain in [
        r#"getpass("Passphrase: ")"#,
        r#"input('Password: ')"#,
        r#"{"command": "read -p \"Password: \" pw"}"#,
        r#"prompt("Token:"); x"#,
    ] {
        assert_eq!(mask(plain), plain);
    }
}

#[test]
fn masks_a_quoted_value_after_a_key_inside_a_string_of_another_quote() {
    for (line, shown) in [
        (r#"'password: "abc"'"#, r#"'password: "[masked]"'"#),
        (r#""DB_PASSWORD=\"abc\"""#, r#""DB_PASSWORD=\"[masked]\"""#),
    ] {
        assert_eq!(mask(line), shown, "{line}");
    }
}

#[test]
fn masks_a_secret_in_a_code_span_after_its_key() {
    for (line, shown) in [
        (
            "The admin password: `Winter2026!x`",
            "The admin password: `[masked]`",
        ),
        ("DB_PASSWORD=`Pr0dDbPass!`", "DB_PASSWORD=`[masked]`"),
        ("api_key = `q7w8e9r0t1`", "api_key = `[masked]`"),
        (
            "Set the secret: `blue-elephant-42`",
            "Set the secret: `[masked]`",
        ),
        ("password: `Kv9$mPz2!xQ7wLr4`", "password: `[masked]`"),
        ("password: `Cat food 9`", "password: `[masked]`"),
        ("password: `S3cret never closed", "password: `[masked]"),
        ("password: `9 lives left`", "password: `[masked]`"),
        ("password: ` lead blank9`", "password: `[masked]`"),
        (
            "tool --password `S3cretFlag9`",
            "tool --password `[masked]`",
        ),
    ] {
        assert_eq!(mask(line), shown, "{line}");
    }
}

#[test]
fn a_backtick_that_runs_a_command_is_kept_and_its_command_read_on() {
    for plain in [
        "TOKEN=`cat key`",
        "TOKEN=`gh auth token`",
        "PASSWORD=`./bin/get pw`",
        "token: `${TOKEN}`",
        "getpass(`Password: `)",
        "Authorization: Bearer `cat token.txt`",
        "TOKEN=$(gh auth token)",
        "Authorization: Bearer $(cat token.txt)",
    ] {
        assert_eq!(mask(plain), plain);
    }
    assert_eq!(
        mask(concat!("TOKEN=`echo sk-ant-", "0123456789abcdef`")),
        "TOKEN=`echo [masked]`"
    );
    assert_eq!(
        mask("Authorization: Bearer `0123456789abcdef`"),
        "Authorization: Bearer [masked]"
    );
}

#[test]
fn prose_joins_a_key_to_its_value_with_is_or_was() {
    for (line, shown) in [
        (
            "my password is Tr0ub4dor&3xyzQQ ok",
            "my password is [masked]",
        ),
        (
            "the secret was Kv9$mPz2!xQ7wLr4, rotate it",
            "the secret was [masked]",
        ),
        ("password is: `S3cretInTicks99`", "password is: `[masked]`"),
        ("the token IS \"abc def\"", "the token IS \"[masked]\""),
    ] {
        assert_eq!(mask(line), shown, "{line}");
    }
    for (line, shown) in [
        ("password isn't Tr0ub4dor&3xyzQQ", "password [masked]"),
        ("password is\nTr0ub4dor&3xyzQQ", "password is\n[masked]"),
        ("password island Tr0ub4dor&3xyzQQ", "password [masked]"),
        ("password was:Tr0ub4dor&3xyzQQ", "password [masked]"),
    ] {
        assert_eq!(mask(line), shown, "whatever word follows the name");
    }
    assert_eq!(mask("password is"), "password is");
}

#[test]
fn a_table_cell_after_a_secret_s_cell_is_its_value() {
    assert_eq!(
        mask("| password | S3cretTable99 |"),
        "| password | [masked] |"
    );
    assert_eq!(
        mask("| password| S3cretTable99 |"),
        "| password| [masked] |"
    );
    assert_eq!(
        mask("| bob | api_key | `q7w8e9r0t1` |"),
        "| bob | api_key | `[masked]` |"
    );
    for plain in ["| Password | Description |\n|---|---|", "| password |"] {
        assert_eq!(mask(plain), plain);
    }
}

#[test]
fn a_key_in_another_alphabet_names_a_secret_by_its_word() {
    for (line, shown) in [
        ("пароль: СуперСекрет123456", "пароль: [masked]"),
        ("Пароль: `Kv9$mPz2!xQ7wLr4`", "Пароль: `[masked]`"),
        ("ПАРОЛЬ=abc", "ПАРОЛЬ=[masked]"),
        ("db_пароль: Kv9mPz2xQ7wLr4", "db_пароль: [masked]"),
    ] {
        assert_eq!(mask(line), shown, "{line}");
    }
    for plain in ["ключ: abc12345", "паролька: abc12345"] {
        assert_eq!(mask(plain), plain);
    }
    let long_word = format!("{}пароль: abc12345", "а".repeat(30));
    assert_eq!(mask(&long_word), long_word, "a name past the cap is no key");
}

#[test]
fn a_quoted_name_s_value_in_a_block_or_past_a_line_break_is_masked() {
    let cases = [
        (
            r#"variable "db_password" { default = "hunter2" }"#,
            r#"variable "db_password" { default = "[masked]" }"#,
        ),
        (
            "variable \"db_password\" {\n  default = \"hunter2\"\n}",
            "variable \"db_password\" {\n  default = \"[masked]\"\n}",
        ),
        (
            r#"output "api_token" { value="hunter2" }"#,
            r#"output "api_token" { value="[masked]" }"#,
        ),
        (
            "{\"password\"\n: \"hunter2\"}",
            "{\"password\"\n: \"[masked]\"}",
        ),
        (
            "{\"password\"\r\n  : \"hunter2\"}",
            "{\"password\"\r\n  : \"[masked]\"}",
        ),
        (
            "variable \"db_password\" { \n  default = \"hunter2\"\n}",
            "variable \"db_password\" { \n  default = \"[masked]\"\n}",
        ),
        // Only a separator crosses the line: its value is the next line's.
        ("\"password\":\n\n- hunter2", "\"password\":\n\n- [masked]"),
        // A block after a separator, or after a bare name, is the value.
        (
            "\"password\" = { default = x }",
            "\"password\" = [masked] }",
        ),
        ("password { default = x }", "password [masked] }"),
    ];
    for (text, masked) in cases {
        assert_eq!(mask(text), masked, "{text:?}");
    }
    let kept = [
        r#"variable "db_password" { type = string }"#,
        r#"variable "db_password" { default = var.fallback }"#,
        r#"variable "db_password" { defaults = "x" }"#,
        r#"variable "db_password" { description = "x" }"#,
        r#"settings.get("password", default=fallback)"#,
        "{\"password\"\n}",
        "grep \"password\"\nnext line",
        "[\"password\",\n\"other\"]",
    ];
    for text in kept {
        assert_eq!(mask(text), text);
    }
}

#[test]
fn a_name_in_full_width_forms_or_look_alike_letters_names_a_secret() {
    for (line, shown) in [
        ("ｐａｓｓｗｏｒｄ: hunter2abc", "ｐａｓｓｗｏｒｄ: [masked]"),
        ("ｐａｓｓｗｏｒｄ：hunter2abc", "ｐａｓｓｗｏｒｄ：[masked]"),
        (
            "DB_ＰＡＳＳＷＯＲＤ=hunter2abc",
            "DB_ＰＡＳＳＷＯＲＤ=[masked]",
        ),
        (
            "ｄｂ＿ｔｏｋｅｎ = hunter2abc",
            "ｄｂ＿ｔｏｋｅｎ = [masked]",
        ),
        // Cyrillic `а`, Greek `ο` and Cyrillic `Р`.
        ("pаssword: hunter2abc", "pаssword: [masked]"),
        ("tοken = hunter2abc", "tοken = [masked]"),
        ("DB_РASSWORD=hunter2abc", "DB_РASSWORD=[masked]"),
    ] {
        assert_eq!(mask(line), shown, "{line}");
        assert_eq!(mask(shown), shown, "masking twice: {line}");
    }
    for plain in [
        "ｐａｓｓｐｏｒｔ: hunter2abc",
        "Ｈｅｌｌｏ ｗｏｒｌｄ",
        "раssport: hunter2abc",
        "сорок орехов",
        "кеу: abc12345",
    ] {
        assert_eq!(mask(plain), plain, "{plain}");
    }
    assert_eq!(
        mask("| user | ｐａｓｓｗｏｒｄ |\n|---|---|\n| bob | Plainword15 |"),
        "| user | ｐａｓｓｗｏｒｄ |\n|---|---|\n| bob | [masked] |"
    );
}
