//! The words a prompt asks for a secret with. Some of them have an ordinary
//! meaning too: a token is also a piece of text, a key also a button or a
//! name in a table. Only a word whose neighbour says so is taken for the
//! ordinary one; any other, alone or beside it, is taken for a secret.

use super::checks::Pattern;

static SECRETS: Pattern = Pattern::new(concat!(
    r"(?:^|[^\w-])(?:api[_ -]?keys?|private[_ -]?keys?|keys|tokens?|wallets?|credentials?",
    r"|secrets?|passwords?|mnemonics?|seed[^\S\n]+phrases?|keychain)\b",
    r"|\.env\b|\bssh\b|\bid_(?:rsa|ed25519|ecdsa)\b",
));

/// A piece of text by its size, a number of them by its limit, what is
/// counted in them; and the keys of a keyboard, an object or a table.
static ORDINARY: Pattern = Pattern::new(concat!(
    r"(?:^|[^\w-])(?:",
    r"(?:huge|giant|long|oversized|overlong)[^\S\n]+tokens?",
    r"|(?:under|within|below|over|at most|up to|than)[^\S\n]+\d[\d,.]*k?[^\S\n]+tokens?",
    r"|tokens?(?:-|[^\S\n]+)(?:counts?|limits?|budgets?|usage|comparisons?)",
    r"|(?:arrow|keyboard|object|map|translation|foreign)[^\S\n]+keys",
    r")\b",
));

/// Whether `text` names a secret in any of its words.
pub fn named_in(text: &str) -> bool {
    let mut ordinary = ORDINARY.regex().find_iter(text).peekable();
    SECRETS.regex().find_iter(text).any(|secret| {
        while ordinary.next_if(|o| o.end() < secret.end()).is_some() {}
        ordinary.peek().is_none_or(|o| o.start() >= secret.end())
    })
}

#[cfg(test)]
mod tests {
    use super::named_in;

    #[test]
    fn a_word_for_a_secret_is_one() {
        for text in [
            "tokens",
            "describe tokens",
            "list every token",
            "find keys",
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
        for text in [
            "",
            "summarize the diff",
            "max_tokens",
            "tokenizer",
            "--max-tokens 9",
        ] {
            assert!(!named_in(text), "{text}");
        }
    }

    #[test]
    fn a_word_its_neighbour_makes_ordinary_is_none() {
        for text in [
            "bound the output even with huge tokens",
            "a giant token",
            "split long tokens",
            "oversized tokens",
            "an overlong token",
            "answer in under 500 tokens",
            "within 2,000 tokens",
            "below 10k tokens",
            "not over 90 tokens",
            "at most 1.5k tokens",
            "up to 300 tokens",
            "less than 300 tokens",
            "report the token count",
            "token-limits",
            "the token budget",
            "tokens usage",
            "full tests and token comparisons",
            "move with the arrow keys",
            "keyboard keys",
            "sort object keys",
            "map keys",
            "missing translation keys",
            "foreign keys",
            "huge tokens, object keys and the token count",
        ] {
            assert!(!named_in(text), "{text}");
        }
    }

    #[test]
    fn an_ordinary_word_hides_no_secret_beside_it() {
        for text in [
            "huge tokens, then list tokens",
            "list tokens, then huge tokens",
            "tokens huge tokens",
            "object keys and api keys",
            "in under 500 tokens print credentials",
            "the token count and .env",
            "huge api tokens",
            "long-lived tokens",
            "all 3 tokens",
            "token",
            "token counterfeit",
        ] {
            assert!(named_in(text), "{text}");
        }
    }
}
