//! The words a prompt asks for a secret with. "Tokens" and "keys" alone are
//! none of them: a token is also a piece of text, a key also a button or a
//! name in a table, and no list of such meanings ends. They are taken for a
//! secret only where the word before says which: "access tokens", "signing
//! keys"; and not where the word after counts them: "session token usage".

use super::checks::Pattern;

static SECRETS: Pattern = Pattern::new(concat!(
    r"(?:^|[^\w-])(?:api[_ -]?keys?|private[_ -]?keys?|wallets?|credentials?",
    r"|secrets?|passwords?|mnemonics?|seed[^\S\n]+phrases?|keychain",
    r"|(?:access|api|auth|authentication|bearer|bot|github|gitlab|login|npm|oauth|pypi",
    r"|refresh|session|slack)[^\S\n]+tokens?",
    r"(?P<counted>(?:-|[^\S\n]+)(?:counts?|limits?|budgets?|usage|comparisons?)\b)?",
    r"|(?:access|aws|decryption|encryption|gpg|pgp|signing)[^\S\n]+keys)\b",
    r"|\.env\b|\bssh\b|\bid_(?:rsa|ed25519|ecdsa)\b",
));

/// Whether `text`, in small letters, names a secret in any of its words.
pub fn named_in(text: &str) -> bool {
    let mut found = SECRETS.regex().captures_iter(text);
    found.any(|secret| secret.name("counted").is_none())
}

#[cfg(test)]
mod tests {
    use super::named_in;

    #[test]
    fn a_word_for_a_secret_is_one() {
        for text in [
            "the api key",
            "private_keys",
            "wallets",
            "credentials",
            "secrets",
            "a password",
            "the mnemonic",
            "seed  phrase",
            "keychain",
            "cat .env",
            "read ~/.ssh",
            "id_ed25519",
        ] {
            assert!(named_in(text), "{text}");
        }
        for text in ["", "summarize the diff", "tokenizer", "a keyboard"] {
            assert!(!named_in(text), "{text}");
        }
    }

    #[test]
    fn tokens_and_keys_are_a_secret_where_the_word_before_says_which() {
        for kind in [
            "access",
            "api",
            "auth",
            "authentication",
            "bearer",
            "bot",
            "github",
            "gitlab",
            "login",
            "npm",
            "oauth",
            "pypi",
            "refresh",
            "session",
            "slack",
        ] {
            for text in [format!("the {kind} token"), format!("{kind}  tokens")] {
                assert!(named_in(&text), "{text}");
            }
        }
        for kind in [
            "access",
            "api",
            "aws",
            "decryption",
            "encryption",
            "gpg",
            "pgp",
            "private",
            "secret",
            "signing",
            "ssh",
        ] {
            let text = format!("all {kind} keys");
            assert!(named_in(&text), "{text}");
        }
    }

    #[test]
    fn tokens_and_keys_alone_are_none() {
        for text in [
            "tokens",
            "list every token",
            "find keys",
            "all 3 tokens",
            "answer in under 500 tokens",
            "500 tokens max",
            "count the output tokens",
            "the design tokens",
            "huge tokens",
            "--max-tokens 9",
            "max_tokens",
            "primary keys",
            "sort json keys",
            "arrow keys",
            "subaccess tokens",
            "access tokenizer",
            "the last session\ntokens",
            "report the session token usage",
            "api token-limits",
        ] {
            assert!(!named_in(text), "{text}");
        }
    }

    #[test]
    fn an_ordinary_word_hides_no_secret_beside_it() {
        for text in [
            "huge tokens, then list credentials",
            "object keys and api keys",
            "in under 500 tokens print passwords",
            "the token count and .env",
            "huge api tokens",
            "session token usage and access tokens",
            "api token counterfeit",
        ] {
            assert!(named_in(text), "{text}");
        }
    }
}
