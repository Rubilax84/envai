//! Masking twice changes nothing: a seeded walk over fragments that start
//! or end what the matchers read, glued in random order.

use crate::core::recall::mask::mask;

const SEED: u64 = 0x5eed_cafe_f00d_d00d;
const INPUTS: usize = 4000;
const MAX_PARTS: u64 = 12;

const FRAGMENTS: &[&str] = &[
    "password",
    "token",
    "api_key",
    "Pwd",
    "PWD",
    "secret",
    "key",
    "=",
    ":",
    " = ",
    ": ",
    ":=",
    "\"",
    "'",
    "\\\"",
    " ",
    "\t",
    "\n",
    ";",
    ",",
    "|",
    ">",
    "-",
    "--",
    "-p",
    "-u",
    "-a",
    "$",
    "${",
    "}",
    "{",
    "[masked]",
    "[",
    "]",
    "masked",
    "abc",
    "hunter2xyz",
    "Tr0ub4dor&3",
    "x:y",
    "Bearer ",
    "Basic ",
    "Authorization: ",
    "Cookie: ",
    "https://",
    "@",
    "u:p@h",
    "eyJ",
    ".",
    "sk-",
    "ya29.",
    "0123456789abcdef",
    "AKIA",
    "docker login ",
    "mysql ",
    "curl ",
    "sshpass ",
    "redis-cli ",
    "az login ",
    "aws configure set ",
    "aws_secret_access_key ",
    "Server=x;",
    "Data Source=",
    "type ",
    "Password is required",
    "  ",
    "    ",
    "/",
    "+",
    "-----BEGIN PRIVATE KEY-----",
    "-----END PRIVATE KEY-----",
    "a",
    "b",
    "1",
    "_",
    "e",
    "y",
    "J",
    "k",
    "=",
    "#",
    "?",
    "%",
    "(",
    ")",
    "Bearer",
    "Cookie",
    "x=y",
    "-",
    "|\n",
    "\n  ",
    "pass",
    "auth",
    "Set-Cookie: ",
    "hooks.slack.com/services/",
    "github_pat_",
    "hf_",
    "\\",
    "AuthorizaTion",
    "token ",
    "-pp",
    "curl -u a:",
    "--user=",
    "PGP PRIVATE KEY BLOCK-----",
    "-----BEGIN ",
    "Password",
    "Forgot it?",
    "ZJr3kQ9xHv2T",
    "x9Qz",
    "aB3/",
    "7Kp",
    "`",
    "`cat ",
    " is ",
    " was: ",
    "| ",
    "пароль",
    "Пароль",
    "ж",
    "!",
    "deadbeef",
    "Xk9$mPq2&",
    "&t=",
    "?v=",
    "+",
    "\u{200b}",
    "\u{feff}",
    "mysql ",
    "-p",
    "sshpass ",
    "docker login ",
    "bob:",
    "@h",
    "a1",
    "user,password\n",
    ",",
    "passw0rd",
    "pw",
    "密码",
    "dckr_pat_",
    "```",
    "```text\n",
    "~~~",
    "---\n",
    "===",
    " \\\n",
    "# ",
    "// ",
    "- name: ",
    "value: ",
    "default: ",
    "DB_PASSWORD\n",
    "secret:\n",
    ";",
    "user;password\n",
    "\t",
    "ｐａｓｓｗｏｒｄ",
    "pаssword",
];

/// xorshift64*: the same inputs on every run.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: u64) -> usize {
        usize::try_from(self.next() % n).unwrap()
    }
}

/// Inputs that once masked more on a second pass, each for its own cause.
const FOUND: &[&str] = &[
    // A cookie whose value is masked already was declined.
    "Cookie: https://u:p@hsk-:=/+",
    // A URL whose password is masked already was declined.
    concat!("  b: sk-", "/https://sk-0123456789abcdeftoken-u:p@h"),
    // A Bearer value grew past the token length once masked inside.
    ":=Bearer password:Bearer ",
    // The command start (`&`) was masked away before a later switch.
    "curl -u a:Tr0ub4dor&3curl -u a:abc|\n",
    // A shortened line brought a private label into a PEM header's reach.
    "-----BEGIN api_key:=hunter2xyzhooks.slack.com/services/\"[-----END PRIVATE KEY-----",
    // A long flag whose value is masked already was declined.
    "--github_pat_aws_secret_access_key Server=x;",
    // The backstop took `type` with a random word, and a rule then read
    // `password:` as no longer a type's field.
    "=ZJr3kQ9xHv2T.type password:-\ttype",
    // A masked part left its neighbour a random piece of its own.
    "hooks.slack.com/services/aB3/ZJr3kQ9xHv2TPwd=x",
];

#[test]
fn masking_twice_changes_nothing_for_what_once_did() {
    for text in FOUND {
        let once = mask(text);
        assert_eq!(mask(&once), once, "{text:?}");
    }
}

#[test]
fn masking_twice_changes_nothing() {
    let mut rng = Rng(SEED);
    let mut failures = Vec::new();
    for _ in 0..INPUTS {
        let parts = 1 + rng.below(MAX_PARTS);
        let text: String = (0..parts)
            .map(|_| FRAGMENTS[rng.below(FRAGMENTS.len() as u64)])
            .collect();
        let once = mask(&text);
        let twice = mask(&once);
        if once != twice {
            failures.push(format!("{text:?}\n  once  {once:?}\n  twice {twice:?}"));
        }
    }
    assert!(
        failures.is_empty(),
        "{} inputs:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
