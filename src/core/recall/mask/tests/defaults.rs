//! Under a secret's name a value is masked by default: kept only when it
//! clearly says where the secret comes from (`source`), never because it
//! does not look like one.

use crate::core::recall::mask::mask;

#[test]
fn masks_any_value_after_a_secrets_name_written_with_blanks() {
    for (line, shown) in [
        ("password: $ecureP@ss2024", "password: [masked]"),
        ("password: !QAZ2wsx#EDC", "password: [masked]"),
        ("Password: @Dmin12345", "Password: [masked]"),
        ("DB_PASSWORD: #Winter2024", "DB_PASSWORD: [masked]"),
        ("password: Pass(word)2024", "password: [masked]"),
        ("password: Winter<2024>x", "password: [masked]"),
        ("the password is $ecureP@ss2024", "the password is [masked]"),
        (
            "admin password is *Secret99*",
            "admin password is [masked]*",
        ),
        ("DB_PASSWORD: correcthorsebattery", "DB_PASSWORD: [masked]"),
        ("POSTGRES_PASSWORD: postgres", "POSTGRES_PASSWORD: [masked]"),
        ("password = hunter", "password = [masked]"),
        ("password: hunter2", "password: [masked]"),
        ("api_key: 12345678901234567890", "api_key: [masked]"),
        (
            "pin: 4821 and secret: 48213377",
            "pin: 4821 and secret: [masked]",
        ),
        ("X-Api-Key: plainwordsix", "X-Api-Key: [masked]"),
        ("pass: Summer2024!", "pass: [masked]"),
        (
            "password = correcthorsebatterystaple",
            "password = [masked]",
        ),
        ("const token = accessToken;", "const token = [masked];"),
        ("password: &token", "password: [masked]"),
        ("password: hunter.2", "password: [masked]"),
        ("password: process.env.X:", "password: [masked]"),
        ("password: Winter<Pass>2024", "password: [masked]"),
        ("password: Winter<2024>", "password: [masked]"),
        ("password: hunter!", "password: [masked]"),
        ("password: $1x", "password: [masked]"),
        ("password: $", "password: [masked]"),
        ("password: ~/Winter2024!", "password: [masked]"),
        ("SECRET=~/a+b", "SECRET=[masked]"),
        ("tool --token: x", "tool --token: [masked]"),
        ("the password is required", "the password is [masked]"),
        ("пароль: обязателен", "пароль: [masked]"),
        ("| password | required |", "| password | [masked] |"),
    ] {
        assert_eq!(mask(line), shown, "{line}");
    }
}

#[test]
fn keeps_code_types_templates_placeholders_and_grammar_under_a_secrets_name() {
    for plain in [
        "let token = lexer.next();",
        "const apiKey = process.env.API_KEY;",
        "token = config.v2.token",
        "secret = s3cr3t.value",
        "token: req.query.token as string,",
        "api_key: settings.API_KEY.",
        "let api_key = std::env::var(\"API_KEY\")?;",
        "password = getpass(\"Password: )\")",
        "api_key = os.environ[\"API_KEY\"]",
        "access_token = resp.json()[\"access_token\"]",
        "let token = tokens[0];",
        "password: z.string().min(8),",
        "token: vec![1, 2]",
        "const token = await getToken();",
        "token = new Token(kind)",
        "password: &self.password",
        "password: string;",
        "pub token: String,",
        "fn check(token: &str)",
        "password: &'a str,",
        "password: &mut String,",
        "password: Option<String>",
        "api_key: Option<&str>,",
        "secret: HashMap<String, Vec<u8>>,",
        "password: ${{ secrets.DB_PASSWORD }}",
        "password: {{ vault_password }}",
        "password: <your-password>",
        "password: ***",
        "password: xxx",
        "api_key: YOUR_API_KEY",
        "token: your-token-here",
        "UPDATE users SET password = $1 WHERE id = $2",
        "WHERE password = ? AND token = %s",
        "self.password = None",
        "token: Token | null = null;",
    ] {
        assert_eq!(mask(plain), plain);
    }
}

#[test]
fn the_value_of_a_key_that_ends_its_line_is_the_next_line_alone() {
    for (line, shown) in [
        ("Password:\nPlainword14", "Password:\n[masked]"),
        (
            "Here it is. Password:\nPlainword14",
            "Here it is. Password:\n[masked]",
        ),
        (
            "  token:\r\n   Plainword14\nnext",
            "  token:\r\n   [masked]\nnext",
        ),
        ("secret: |\n  Plainword23\n", "secret: |\n  [masked]\n"),
        ("password:\n  process.env.X", "password:\n  process.env.X"),
    ] {
        assert_eq!(mask(line), shown, "{line:?}");
    }
    for plain in ["if password:\n    return x", "password:\n  user: bob"] {
        assert_eq!(mask(plain), plain, "{plain:?}");
    }
}

#[test]
fn reads_a_full_width_colon_and_a_few_words_of_other_languages() {
    for (line, shown) in [
        ("password ：Winter2024!", "password ：[masked]"),
        ("password：Plainword24", "password：[masked]"),
        ("Passwort: Plainword26", "Passwort: [masked]"),
        ("contraseña: Plainword25", "contraseña: [masked]"),
        ("senha: Plainword27", "senha: [masked]"),
    ] {
        assert_eq!(mask(line), shown, "{line}");
    }
}

#[test]
fn a_quoted_value_is_masked_whatever_it_reads_like() {
    assert_eq!(
        mask("password: \"Correct Horse Battery Staple\""),
        "password: \"[masked]\""
    );
    assert_eq!(mask("password = 'Forgot it'"), "password = '[masked]'");
}

#[test]
fn a_quoted_value_left_open_runs_on_to_the_line_that_closes_it() {
    for (line, shown) in [
        ("PASSWORD='multi\nline secret9'", "PASSWORD='[masked]'"),
        ("password: \"a\nb\",\nnext", "password: \"[masked]\",\nnext"),
        ("token: 'abc\npassword: 'real secret'", "token: '[masked]'"),
        ("password: '<a\nsk>'", "password: '[masked]'"),
    ] {
        assert_eq!(mask(line), shown, "{line:?}");
    }
    let unclosed = "password: 'abc\nthe user's notes";
    assert_eq!(mask(unclosed), "password: '[masked]\nthe user's notes");
    let far = format!("password: 'abc\n{}x'", "y".repeat(600));
    assert!(mask(&far).starts_with("password: '[masked]\n"), "{far}");
}

#[test]
fn masks_the_column_under_a_secrets_header() {
    for (table, shown) in [
        (
            "| name | password |\n|---|---|\n| bob | Plainword15 |\n| amy | |",
            "| name | password |\n|---|---|\n| bob | [masked] |\n| amy | |",
        ),
        (
            "| password | user |\n| :-- | --- |\n| hunter | bob |\nafter | x",
            "| password | user |\n| :-- | --- |\n| [masked] | bob |\nafter | x",
        ),
        (
            "| key | token |\n|-|-|\n| a | process.env.X |",
            "| key | token |\n|-|-|\n| a | process.env.X |",
        ),
    ] {
        assert_eq!(mask(table), shown, "{table:?}");
    }
    for (table, shown) in [
        (
            "| name | password |\n| bob | Plainword15 |\n| amy | Plainword16 |",
            "| name | password |\n| bob | [masked] |\n| amy | [masked] |",
        ),
        // A secret's name and its value: `line`'s, the row below kept.
        (
            "| password | Plainword15 |\n| user | bob |",
            "| password | [masked] |\n| user | bob |",
        ),
    ] {
        assert_eq!(mask(table), shown, "{table:?}");
        assert_eq!(mask(shown), shown, "masking twice: {table:?}");
    }
    for plain in [
        "| name | password |\n| bob | Plainword15 | x |",
        "| name | password |\nbob | Plainword15 |",
        "| name | pass word |\n| bob | Plainword15 |",
        "| 2 | reset password |\n| 3 | Plainword15 |",
        "| password |\n| Plainword15 |",
    ] {
        assert_eq!(mask(plain), plain, "{plain:?}");
    }
}

#[test]
fn an_empty_cell_between_tabs_stays_in_its_column() {
    // Only the row under the header is compared: a header whose secret's
    // name is followed by another name is masked by a rule of its own.
    for (tsv, row) in [
        (
            "name\tpassword\ttoken\na\t\tPlainword15\n",
            "a\t\t[masked]\n",
        ),
        (
            "name\tpassword\ttoken\na\t  \tPlainword15\n",
            "a\t  \t[masked]\n",
        ),
        (
            "name\tnote\tpassword\na\t\thunter2pony\n",
            "a\t\t[masked]\n",
        ),
        (
            "name\tnote\tpassword\na\t  \thunter2pony\n",
            "a\t  \t[masked]\n",
        ),
        ("name\tpassword\ttoken\na\t\t  b\n", "a\t\t  [masked]\n"),
        // Commas and table bars keep their output from before the fix.
        ("user,password,token\nbob,,Plainword15\n", "bob,,[masked]\n"),
        (
            "| name | password | token |\n|---|---|---|\n| a | | Plainword15 |",
            "| a | | [masked] |",
        ),
    ] {
        let shown = mask(tsv);
        assert_eq!(
            shown.split_inclusive('\n').next_back(),
            Some(row),
            "{tsv:?}"
        );
        assert_eq!(mask(&shown), shown, "masking twice: {tsv:?}");
    }
}

#[test]
fn masks_the_column_under_a_secrets_header_in_a_csv() {
    for (csv, shown) in [
        (
            "user,password\nbob,hunter2pony\namy,Plainword15\n",
            "user,password\nbob,[masked]\namy,[masked]\n",
        ),
        (
            "\"id\", \"api_key\" ,note\r\n1,abcdef,ok\r\n2,,empty\r\n",
            "\"id\", \"api_key\" ,note\r\n1,[masked],ok\r\n2,,empty\r\n",
        ),
        (
            "name,token\na,process.env.X\nb,Plainword16\nthe end\nc,Plainword17",
            "name,token\na,process.env.X\nb,[masked]\nthe end\nc,Plainword17",
        ),
        (
            "user,password\nbob,x,y\namy,Plainword15",
            "user,password\nbob,x,y\namy,Plainword15",
        ),
        (
            "user;password\nbob;hunter2pony\n",
            "user;password\nbob;[masked]\n",
        ),
        (
            "id\tuser\tpassword\n1\tbob\thunter2pony\n2\tamy\t\n",
            "id\tuser\tpassword\n1\tbob\t[masked]\n2\tamy\t\n",
        ),
        // The header's separator splits the rows: a comma in a cell stays.
        (
            "user;password\nbob,x;hunter2pony\n",
            "user;password\nbob,x;[masked]\n",
        ),
    ] {
        assert_eq!(mask(csv), shown, "{csv:?}");
        assert_eq!(mask(shown), shown, "masking twice: {csv:?}");
    }
    for plain in [
        "user,name\nbob,Plainword15",
        "'password'\nPlainword15\na,b",
        "f(user, password)\nbob, Plainword15",
        "user,,password\nbob,,Plainword15",
        "user,pass word\nbob,Plainword15",
        "user,x.password\nbob,Plainword15",
        "user;pass word\nbob;Plainword15",
        "user\tname\nbob\tPlainword15",
        "plain words, no header\nbob,Plainword15",
    ] {
        assert_eq!(mask(plain), plain, "{plain:?}");
    }
}
