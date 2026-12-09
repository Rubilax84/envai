//! What a secret's name holds that is not a secret, and stays readable.

use crate::core::recall::mask::mask;
use crate::core::recall::mask::names::names_secret;

#[test]
fn keeps_a_shell_reference_and_masks_only_a_default_in_it() {
    for (line, shown) in [
        (
            "DB_PASSWORD=${DB_PASSWORD:-}",
            "DB_PASSWORD=${DB_PASSWORD:-}",
        ),
        ("DB_PASSWORD=${DB_PASSWORD}", "DB_PASSWORD=${DB_PASSWORD}"),
        ("API_KEY=$API_KEY", "API_KEY=$API_KEY"),
        ("token: ${TOKEN}", "token: ${TOKEN}"),
        (
            "DB_PASSWORD=${DB_PASSWORD:-hunter2}",
            "DB_PASSWORD=${DB_PASSWORD:-[masked]}",
        ),
        ("SECRET=${S-abc} x", "SECRET=[masked]"),
        ("SECRET=${S-abc}", "SECRET=${S-[masked]}"),
    ] {
        assert_eq!(mask(line), shown, "{line}");
    }
}

#[test]
fn masks_what_only_starts_like_a_reference() {
    for (line, shown) in [
        ("PASSWORD=$HOME/x", "PASSWORD=[masked]"),
        ("PASSWORD=${A}b", "PASSWORD=[masked]"),
        ("PASSWORD=${A", "PASSWORD=[masked]"),
        ("PASSWORD=${A:-x", "PASSWORD=[masked]"),
        ("PASSWORD=${A:-x\n y", "PASSWORD=[masked]\n y"),
        ("PASSWORD=$1abc", "PASSWORD=[masked]"),
        ("PASSWORD=$$x", "PASSWORD=[masked]"),
        ("PASSWORD=${}", "PASSWORD=[masked]}"),
        ("PASSWORD=${A~x}", "PASSWORD=[masked]}"),
        ("PASSWORD=Pass(word)2024 x", "PASSWORD=[masked]"),
        ("f(PASSWORD=abc) x", "f(PASSWORD=[masked]"),
    ] {
        assert_eq!(mask(line), shown, "{line}");
    }
}

#[test]
fn a_key_named_for_a_field_or_a_table_holds_no_secret() {
    for name in [
        "TOKEN_KEY",
        "password_key",
        "tokenKey",
        "sort_key",
        "primary_key",
        "cache_key",
        "foreignKey",
        "partition_key",
        "key_path",
        "token_type",
        "password_label",
    ] {
        assert!(!names_secret(name), "{name}");
    }
    for name in [
        "api_key",
        "SECRET_KEY",
        "PRIVATE_KEY",
        "session_key",
        "auth_token",
        "token_auth",
        "SECRET_KEY_BASE",
    ] {
        assert!(names_secret(name), "{name}");
    }
    assert_eq!(
        mask(r#"TOKEN_KEY = "auth_token""#),
        r#"TOKEN_KEY = "auth_token""#
    );
}

#[test]
fn a_short_name_names_a_secret_and_a_word_it_starts_does_not() {
    for name in [
        "pw",
        "db_pw",
        "dbPw",
        "creds",
        "X-Amz-Signature",
        "x_amz_signature",
    ] {
        assert!(names_secret(name), "{name}");
    }
    for name in ["pwm", "npw", "credsx", "passw0rd"] {
        assert!(!names_secret(name), "{name}");
    }
}

#[test]
fn a_typescript_type_declares_no_secret() {
    for plain in [
        "type Token = 'ident' | 'number';",
        "export type  Password = \"plain\";",
    ] {
        assert_eq!(mask(plain), plain);
    }
    for (line, shown) in [
        ("prototype Token = 'abc'", "prototype Token = '[masked]'"),
        ("type\n token = 'abc'", "type\n token = '[masked]'"),
        (
            "type = 'x'; token = 'abc'",
            "type = 'x'; token = '[masked]'",
        ),
    ] {
        assert_eq!(mask(line), shown, "{line:?}");
    }
}

#[test]
fn masks_a_quoted_sentence_under_a_secrets_name() {
    for (line, shown) in [
        (
            r#""forgotPassword": "Forgot password?""#,
            r#""forgotPassword": "[masked]""#,
        ),
        ("password: 'Password is required'", "password: '[masked]'"),
        (
            r#""token": "Your session token expired.""#,
            r#""token": "[masked].""#,
        ),
        (
            r#""password": "Пароль обов'язковий""#,
            r#""password": "[masked]""#,
        ),
        ("password: `Password is required`", "password: `[masked]`"),
    ] {
        assert_eq!(mask(line), shown);
    }
}

#[test]
fn masks_a_quoted_password_that_is_not_a_sentence() {
    for (line, shown) in [
        (r#"password = "hunter2xyz""#, r#"password = "[masked]""#),
        (r#""password": "Tr0ub4dor&3""#, r#""password": "[masked]""#),
        (r#""password": "Password""#, r#""password": "[masked]""#),
        (
            r#"password = "correct horse battery staple""#,
            r#"password = "[masked]""#,
        ),
        (r#""password": "Room 101 key""#, r#""password": "[masked]""#),
        (r#""password": "Pass word#""#, r#""password": "[masked]""#),
        (r#""password": "Two  spaces""#, r#""password": "[masked]""#),
        (r#"password="Forgot password?""#, r#"password="[masked]""#),
    ] {
        assert_eq!(mask(line), shown, "{line}");
    }
}
