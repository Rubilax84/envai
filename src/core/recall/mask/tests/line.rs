//! Once a secret's name stands on a line, the rest of the line is masked
//! (`line`), whatever stands between; code references are kept.

use crate::core::recall::mask::mask;

fn masks(cases: &[(&str, &str)]) {
    for (line, shown) in cases {
        assert_eq!(mask(line), *shown, "{line:?}");
        assert_eq!(mask(shown), *shown, "masking twice: {line:?}");
    }
}

fn keeps(lines: &[&str]) {
    for line in lines {
        assert_eq!(mask(line), *line, "{line:?}");
    }
}

#[test]
fn masks_the_rest_of_a_line_whatever_marks_stand_around_the_label() {
    masks(&[
        ("**Password:** Sommer2024haus", "**Password:** [masked]"),
        ("**Password**: Sommer2024haus", "**Password**: [masked]"),
        (
            "- **Password**: `Sommer2024haus`",
            "- **Password**: `[masked]`",
        ),
        ("_Password_: Sommer2024haus", "_Password_: [masked]"),
        ("`password`: Sommer2024haus", "`password`: [masked]"),
        ("*Password:* Sommer2024haus", "*Password:* [masked]"),
        ("**API key:** Sommer2024haus", "**API key:** [masked]"),
        ("**Пароль:** Sommer2024haus", "**Пароль:** [masked]"),
        ("[password]: Sommer2024haus", "[password]: [masked]"),
        (
            "<Password>Sommer2024haus</Password>",
            "<Password>[masked]</Password>",
        ),
        ("(password: Sommer2024haus)", "(password: [masked])"),
        (
            "Username: admin Password: Sommer2024haus",
            "Username: admin Password: [masked]",
        ),
    ]);
}

#[test]
fn masks_whatever_punctuation_or_blanks_the_value_holds() {
    masks(&[
        ("DB_PASSWORD=Winter)2024haus", "DB_PASSWORD=[masked]"),
        ("DB_PASSWORD=Winter 2024 haus", "DB_PASSWORD=[masked]"),
        ("password is Winter,2024haus.", "password is [masked]."),
        ("password: Winter 2024", "password: [masked]"),
        ("password: <Sommer2024haus>", "password: [masked]"),
        ("password: Winter [masked]", "password: [masked]"),
        ("PASSWORD: $Winter2024haus", "PASSWORD: [masked]"),
        (
            "my password: Winter2024haus is weak",
            "my password: [masked]",
        ),
        (
            "passwords: Winter2024haus, Sommer2023haus",
            "passwords: [masked]",
        ),
        ("password=Winter2024haus&user=x", "password=[masked]"),
    ]);
}

#[test]
fn masks_after_every_form_of_a_secrets_name() {
    masks(&[
        ("password1: Sommer2024haus", "password1: [masked]"),
        ("password_2 = Sommer2024haus", "password_2 = [masked]"),
        ("root password Sommer2024haus", "root password [masked]"),
        ("api key: Sommer2024haus", "api key: [masked]"),
        ("private key: Sommer2024haus", "private key: [masked]"),
        ("ssh key: Sommer2024haus", "ssh key: [masked]"),
        ("apikey abcdefghijkl", "apikey [masked]"),
        ("bearer Sommer2024haus", "bearer [masked]"),
        ("Authorization: Sommer2024haus", "Authorization: [masked]"),
        (
            "seed phrase: witch collapse practice",
            "seed phrase: [masked]",
        ),
        ("mnemonic: witch collapse practice", "mnemonic: [masked]"),
        (
            "recovery codes: abcd-efgh ijkl-mnop",
            "recovery codes: [masked]",
        ),
        ("session id: abcdefghijkl", "session id: [masked]"),
        ("Cookie: anything at all", "Cookie: [masked]"),
    ]);
}

#[test]
fn a_name_inside_a_longer_word_is_no_name() {
    keeps(&[
        "passport: X1234567",
        "tokenizer: Sommer2024haus",
        "keyboard: Sommer2024haus",
        "secretary: Sommer2024haus",
        "bypass Sommer2024haus",
        "PWD=/Users/someone/work",
        "OLDPWD=/tmp",
    ]);
}

#[test]
fn a_word_that_is_ordinary_too_names_a_secret_only_as_a_label() {
    keeps(&["pass the salt", "auth flow works", "a cookie jar"]);
    masks(&[
        ("pass: Sommer2024haus", "pass: [masked]"),
        ("auth = Sommer2024haus", "auth = [masked]"),
    ]);
}

#[test]
fn a_label_that_ends_its_line_masks_the_next_line_that_is_not_blank() {
    masks(&[
        ("password:\n\nSommer2024haus", "password:\n\n[masked]"),
        ("password:\n- Sommer2024haus", "password:\n- [masked]"),
        (
            "password:\n1. Sommer2024haus\nnext",
            "password:\n1. [masked]\nnext",
        ),
        ("### Password\nSommer2024haus", "### Password\n[masked]"),
        ("**API key**\n  Sommer2024haus x", "**API key**\n  [masked]"),
    ]);
    keeps(&[
        "input(\"Password:\")\nthe next step",
        "if password:\n    return x",
        "while token:\n    x",
        "password:\n  user: bob",
        "password:\n  process.env.X",
        "the password\nSommer2024haus",
        "password:",
    ]);
}

#[test]
fn a_code_reference_after_the_name_is_kept() {
    keeps(&[
        "api_key = process.env.API_KEY",
        "password: string",
        "token: ${{ secrets.TOKEN }}",
        "let token = env::var(\"TOKEN\")?;",
        "password.length",
        "getToken()",
        "token[0]",
        "auth::Token",
        "self->token",
        "Token<T>",
        "Iterator<Item = Token<'a>>",
        "password/reset",
        "$TOKEN",
        "a.token b",
        "grep -rn \"password\" src/",
        "rg 'api_key' --type rust",
        "getpass(\"Password: \")",
        "tool --token --verbose",
    ]);
    masks(&[
        ("self.password = Sommer2024haus", "self.password = [masked]"),
        (
            "DB_PASSWORD=${DB_PASSWORD:-hunter2}",
            "DB_PASSWORD=${DB_PASSWORD:-[masked]}",
        ),
    ]);
}

#[test]
fn a_declaration_of_a_type_or_function_named_so_is_kept() {
    keeps(&[
        "type Token = 'ident' | 'number';",
        "struct Password {",
        "impl Token for X",
        "class Secret extends Base",
        "fn token(x: u8)",
        "interface Token",
    ]);
    assert_eq!(mask("type\n token = 'abc'"), "type\n token = '[masked]'");
    assert_eq!(mask("type token Sommer2024haus"), "type token [masked]");
    let cut = format!("subtype{}token = x", " ".repeat(20));
    assert_eq!(
        mask(&cut),
        format!("subtype{}token = [masked]", " ".repeat(20))
    );
}

#[test]
fn a_name_inside_a_string_masks_to_the_string_s_end() {
    masks(&[
        (
            "curl -H \"X-Api-Key: abcdefghijkl\" https://x",
            "curl -H \"X-Api-Key: [masked]\" https://x",
        ),
        (
            "curl -H 'Authorization: Bearer abcdefghijkl' https://x",
            "curl -H 'Authorization: Bearer [masked]' https://x",
        ),
    ]);
}

#[test]
fn a_quoted_value_left_open_runs_on_to_the_line_that_closes_it() {
    masks(&[(
        "password = \"Sommer\n2024haus\",\nnext",
        "password = \"[masked]\",\nnext",
    )]);
}

#[test]
fn a_line_longer_than_is_read_is_masked_to_its_end() {
    let long = format!("password: {}\nnext", "a".repeat(300));
    assert_eq!(mask(&long), "password: [masked]\nnext");
    let code = format!("password: process.env.X{}\nnext", " ".repeat(300));
    let shown = format!("password: [masked]{}\nnext", " ".repeat(300));
    assert_eq!(mask(&code), shown, "kept were it shorter");
    assert_eq!(
        mask("password: process.env.X   \nnext"),
        "password: process.env.X   \nnext"
    );
}

#[test]
fn more_names_say_secret_in_other_words_and_alphabets() {
    let hex40 = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b";
    let hex64 = format!("{hex40}2b0b822cd15d6c15b0f00a08");
    let signing = format!("signing key (hex): {hex40}");
    let amz = format!("X-Amz-Signature={hex64}");
    let amz_url = format!("https://b.s3.amazonaws.com/k?X-Amz-Expires=60&X-Amz-Signature={hex64}");
    masks(&[
        ("passw0rd: hunter2pony", "passw0rd: [masked]"),
        ("PASSW0RD = hunter2pony", "PASSW0RD = [masked]"),
        ("t0k3n=hunter2pony", "t0k3n=[masked]"),
        ("p4ssword: hunter2pony", "p4ssword: [masked]"),
        ("pa55word: hunter2pony", "pa55word: [masked]"),
        ("cr3d3nt1als: hunter2pony", "cr3d3nt1als: [masked]"),
        ("api_7oken: hunter2pony", "api_7oken: [masked]"),
        ("creds: bob / hunter2pony", "creds: [masked]"),
        ("db_pw=hunter2pony", "db_pw=[masked]"),
        ("pw: hunter2pony", "pw: [masked]"),
        ("密码：hunter2pony", "密码：[masked]"),
        ("请输入密码：hunter2pony", "请输入密码：[masked]"),
        ("口令: Plainword28", "口令: [masked]"),
        ("パスワード: Plainword29", "パスワード: [masked]"),
        ("비밀번호: Plainword30", "비밀번호: [masked]"),
        (&signing, "signing key [masked]"),
        ("encryption key: Sommer2024haus", "encryption key: [masked]"),
        ("master key: Sommer2024haus", "master key: [masked]"),
        (&amz, "X-Amz-Signature=[masked]"),
        (
            &amz_url,
            "https://b.s3.amazonaws.com/k?X-Amz-Expires=60&X-Amz-Signature=[masked]",
        ),
        (
            "recovery words are witch collapse practice",
            "recovery words are [masked]",
        ),
        (
            "recovery phrase: witch collapse",
            "recovery phrase: [masked]",
        ),
        ("seed words: witch collapse", "seed words: [masked]"),
        ("backup codes: 1234-5678 8765", "backup codes: [masked]"),
        ("backup code: 12345678", "backup code: [masked]"),
    ]);
    // Digits read as letters only in a key's name: the same spelling in a
    // password is no name, and the backstop masks it whole.
    masks(&[("use S3cr3t!Pa55w0rd now", "use [masked] now")]);
    keeps(&["t0k3n counts", "the master branch", "a seed of words"]);
}

#[test]
fn a_random_value_after_a_name_that_does_not_say_secret_is_still_masked() {
    let twilio = format!("twilio auth {}", "c3b1f9a07e5d42a8b6f0d19e7a3c5b28");
    masks(&[
        (&twilio, "twilio auth [masked]"),
        ("pw is Tr0ub4dor&3xyz", "pw is [masked]"),
    ]);
}
