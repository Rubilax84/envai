use super::*;

const TAIL: &str = "0123456789abcdef";

fn masked_alone(token: &str) {
    assert_eq!(
        mask(&format!("key {token} end")),
        "key [masked] end",
        "{token}"
    );
}

#[test]
fn masks_every_known_prefix_and_leaves_short_tokens() {
    for prefix in [
        "sk-ant-",
        "sk-",
        "ghp_",
        "gho_",
        "ghu_",
        "ghs_",
        "ghr_",
        "github_pat_",
        "glpat-",
        "xoxb-",
        "xoxp-",
        "AIza",
    ] {
        masked_alone(&format!("{prefix}{TAIL}"));
    }
    assert_eq!(mask("AKIAIOSFODNN7EXAMPLE"), "[masked]");
    assert_eq!(mask("AKIAlowercase12345678"), "AKIAlowercase12345678");
    assert_eq!(mask("sk-x"), "sk-x");
    assert_eq!(mask("sk-123456789012345"), "sk-123456789012345");
    assert_eq!(mask("task-0123456789abcdef"), "task-0123456789abcdef");
}

#[test]
fn masks_stripe_slack_and_temporary_aws_keys() {
    for prefix in ["sk_live_", "sk_test_", "rk_live_", "rk_test_", "xoxa-"] {
        masked_alone(&format!("{prefix}{TAIL}"));
    }
    assert_eq!(mask("id ASIAIOSFODNN7EXAMPLE."), "id [masked].");
}

#[test]
fn masks_hugging_face_and_npm_tokens_but_not_identifiers_they_start() {
    masked_alone("hf_AbCdEfGh0123456789IjKlMnOpQr");
    masked_alone("npm_AbCdEfGh0123456789IjKlMnOpQrSt");
    for plain in [
        "hf_hub_download_function_name",
        "npm_config_cache_directory",
        "hf_AbCdEfGhIjKlMnOpQrStUv",
        "npm_AbCdEf0123456789Gh_suffix",
    ] {
        assert_eq!(mask(plain), plain);
    }
}

#[test]
fn masks_jwts_whole_and_leaves_text_that_only_starts_like_one() {
    let jwt = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U";
    assert_eq!(mask(&format!("token {jwt} sent")), "token [masked] sent");
    for plain in [
        "eyJhbGciOiJIUzI1NiJ9.",
        "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIx.",
        "eyJ.eyJ.x",
    ] {
        assert_eq!(mask(plain), plain);
    }
}

#[test]
fn masks_bearer_tokens_in_any_case_only_when_long_enough() {
    assert_eq!(
        mask("Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.abc"),
        "Authorization: Bearer [masked]"
    );
    assert_eq!(
        mask("authorization: bearer 0123456789abcdef"),
        "authorization: bearer [masked]"
    );
    assert_eq!(
        mask("AUTHORIZATION: BEARER 0123456789abcdef"),
        "AUTHORIZATION: BEARER [masked]"
    );
    assert_eq!(
        mask(r#"{"auth": "Bearer 0123456789abcdef"}"#),
        r#"{"auth": "Bearer [masked]"}"#
    );
    assert_eq!(mask("Bearer short"), "Bearer short");
}

#[test]
fn masks_pem_private_key_blocks_and_leaves_public_certs() {
    let pem = "before\n-----BEGIN RSA PRIVATE KEY-----\nMIIEowIBAAK\n-----END RSA PRIVATE KEY-----\nafter";
    assert_eq!(mask(pem), "before\n[masked]\nafter");
    let truncated = "-----BEGIN PRIVATE KEY-----\nMIIEowIBAAK";
    assert_eq!(mask(truncated), "[masked]");
    let cert = "-----BEGIN CERTIFICATE-----\nABC\n-----END CERTIFICATE-----";
    assert_eq!(mask(cert), cert);
}

#[test]
fn masks_key_value_forms_case_insensitively() {
    assert_eq!(mask("DB_PASSWORD=hunter2"), "DB_PASSWORD=[masked]");
    assert_eq!(mask("passwd: mypass"), "passwd: [masked]");
    assert_eq!(
        mask(r#""api_key": "secret123""#),
        r#""api_key": "[masked]""#
    );
    assert_eq!(mask(r#""apiKey": "s""#), r#""apiKey": "[masked]""#);
    assert_eq!(mask("access_key='xyz'"), "access_key='[masked]'");
    assert_eq!(mask("CLIENT_SECRET=abc, ok"), "CLIENT_SECRET=[masked], ok");
    assert_eq!(mask("auth_token: tok123"), "auth_token: [masked]");
    assert_eq!(mask("password:\nnext"), "password:\nnext");
    assert_eq!(mask(r#""password": """#), r#""password": """#);
}

#[test]
fn masks_values_with_blanks_around_the_separator() {
    assert_eq!(mask(r#"password = "hunter2""#), r#"password = "[masked]""#);
    assert_eq!(mask("password : hunter2"), "password : [masked]");
    assert_eq!(mask("secret\t=\tabc"), "secret\t=\t[masked]");
    assert_eq!(mask(r#"token := "abc""#), r#"token := "[masked]""#);
}

#[test]
fn masks_the_names_every_key_word_ends() {
    for line in [
        "PRIVATE_KEY=abc",
        "X-Api-Key: abc",
        "x-api-key: abc",
        "db_pwd=abc",
        "basic_auth=abc",
        "GOOGLE_CREDENTIALS=abc",
        "aws_credential: abc",
        "ssh_passphrase=abc",
        "stripeKey: abc",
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
fn masks_the_password_of_a_url_and_keeps_the_rest() {
    assert_eq!(
        mask("postgres://app:hunter2@db.local:5432/app"),
        "postgres://app:[masked]@db.local:5432/app"
    );
    assert_eq!(mask("redis://:pw@cache"), "redis://:[masked]@cache");
    assert_eq!(mask("https://u:p@ss@host/x"), "https://u:[masked]@host/x");
    for plain in [
        "https://example.com:8080/path?a=b@c",
        "ssh://git@example.com/repo",
        "mailto:me@example.com",
    ] {
        assert_eq!(mask(plain), plain);
    }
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
    ] {
        assert_eq!(mask(plain), plain);
    }
}
