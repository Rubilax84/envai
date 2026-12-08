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
    assert_eq!(mask("CLIENT_SECRET=abc, ok"), "CLIENT_SECRET=[masked], ok");
    assert_eq!(mask("auth_token: tok123456"), "auth_token: [masked]");
    assert_eq!(mask("DB_PASS=hunter2"), "DB_PASS=[masked]");
    assert_eq!(mask("dbPass=hunter2"), "dbPass=[masked]");
    assert_eq!(mask("password=[masked] x"), "password=[masked] x");
    assert_eq!(mask("password:\nnext"), "password:\nnext");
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
        "const token = accessToken;",
        "token = undefined",
        "secret = null",
        "fn check(token: &str)",
        "token: string",
        "password: Option<String>",
        "let token = tokens[0];",
        "password : hunter2",
        "secret =abc",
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
        "my password is long and the token expired",
        "password_field: input",
        "token_count = 3",
        "key: value",
        "monkey: banana",
        "PWD=/Users/someone/work",
        "OLDPWD=/tmp",
        "if token == other {",
        "let kind = token::Kind;",
        "match password => x",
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
