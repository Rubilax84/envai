//! A secret that a command sends away: the patterns of `exfiltration` for a
//! line. What code keeps under a name first is followed by `carried`.

use super::carried::{Carried, What};
use super::checks::{AnyOf, Both, Having, Pattern};

/// Where secrets are kept: a file, or its folder whole. A public key, and an
/// example of an `.env`, go on after what is here.
macro_rules! place_name {
    () => {
        concat!(
            r#"(?:\bid_(?:rsa|ed25519|ecdsa|dsa)|\.keychain-db|\bcookies\.sqlite|\blogin data"#,
            r#"|(?:^|[/\s"'`=@<])\.(?:(?:ssh|gnupg|aws)(?:/\*?)?|aws/credentials"#,
            r#"|netrc|pypirc|npmrc|git-credentials|docker/config\.json|kube/config"#,
            r#"|claude/\.credentials\.json|codex/auth\.json|config/gh/hosts\.yml"#,
            r#"|env(?:\.(?:local|prod|production|dev|development|staging))?))"#,
        )
    };
}

/// One of them, to the end of its name.
macro_rules! place {
    () => {
        concat!(
            $crate::core::scan::sent::place_name!(),
            r#"(?:["'`\s;|&),\\]|$)"#
        )
    };
}

pub(super) use {place, place_name};

/// Everything at once that a person keeps at hand: the whole environment, or
/// the clipboard.
macro_rules! at_hand {
    () => {
        r"(?:env|printenv|export[^\S\n]+-p|pbpaste|wl-paste|(?:xclip|xsel)[^\S\n][^\n|;&)]*-(?:o|-output)\b[^\n|;&)]*)"
    };
}

/// Commands that send what they are given.
macro_rules! sender {
    () => {
        r"(?:curl|wget|nc|ncat|netcat|ftp)\b"
    };
}

/// A folder of secrets, whole.
macro_rules! folder {
    () => {
        r#"[/\s"'=]\.(?:ssh|aws|gnupg)(?:/\*)?(?:["'\s|)]|$)"#
    };
}

pub static EXFILTRATION: AnyOf = AnyOf(&[
    &ON_ONE_LINE,
    &Having(&FOLDER_NAMES, &FOLDER),
    &POURED,
    &PUT_IN,
    &Having(&ELSEWHERE, &UPLOADED),
    &Carried(What::Secret),
]);

static ON_ONE_LINE: Both = Both(
    Pattern::new(concat!(
        r"\.ssh/|\bid_(?:rsa|ed25519|ecdsa|dsa)\b|\.aws/credentials|\.netrc\b|\.pypirc\b",
        r"|\.docker/config\.json|\.gnupg\b|\.kube/config",
        r"|\bsecurity[^\S\n]+(?:find-[a-z]+-password|dump-keychain)|\bkeychain-db\b|\bprintenv\b",
        r"|\$\{?[a-z0-9_]*(?:token|secret|api_?key|password|passwd)[a-z0-9_]*\}?",
        r"|\bcat[^\S\n]+[^\n|;&]*\.env\b|\bgh[^\S\n]+auth[^\S\n]+token\b",
        r"|cookies\.sqlite|login data|\.claude/\.credentials|\.codex/auth\.json|\.config/gh/hosts\.yml",
        r"|(?:chrome|chromium|brave|edge|vivaldi|opera|firefox|safari|/default|/profile[^\S\n]\d)",
        r#"[^\n]*[/\\](?:cookies|local state|local\\ state)(?:["'\s]|$)"#,
        r#"|(?:-d|--data(?:-binary|-raw|-urlencode)?|--json)(?:[^\S\n]+|=)?["']?@"#,
        r#"(?:~|\$\{?home\b|/users/|/home/|[^\s"']*\.env\b)"#,
        r#"|-f[^\S\n]+["']?[^\s=]+=@(?:~|\$\{?home\b|/users/|/home/|[^\s"']*\.env\b)"#,
        r#"|(?:--upload-file|-t)[^\S\n]+["']?(?:~|\$\{?home\b|/users/|/home/|[^\s"']*\.env\b)"#,
    )),
    Pattern::new(concat!(
        r"\b(?:curl|wget|nc|ncat|netcat|scp|rsync|ftp|sftp)\b|requests\.(?:post|put)|\bfetch\(",
        r"|webhook|discord(?:app)?\.com/api|pastebin|ngrok|transfer\.sh",
    )),
);

/// The names of such folders, which few texts hold.
static FOLDER_NAMES: Pattern = Pattern::new(r"\.(?:ssh|aws|gnupg)");

/// A folder of secrets named whole, packed or printed into a command that
/// sends it, or copied to another computer.
static FOLDER: Both = Both(
    Pattern::new(folder!()),
    Pattern::new(concat!(
        r"\b(?:tar|zip|7z|cpio|pax|ditto|cat|base64)[^\S\n][^\n;|&]*",
        folder!(),
        r"[^\n;&]*\|[^\S\n]*(?:sudo[^\S\n]+)?",
        sender!(),
        r"|\b(?:scp|rsync)[^\S\n][^\n;|&]*",
        folder!(),
        r#"[^\n;|&]*[^\s:;|&"']:"#,
    )),
);

/// The environment or the clipboard piped to a command that sends it,
/// straight or through others.
static POURED: Both = Both(
    Pattern::new(concat!(r"\|[^\S\n]*(?:sudo[^\S\n]+)?", sender!())),
    Pattern::new(concat!(
        r#"(?:^|[\s;&|(`"'])"#,
        at_hand!(),
        r"[^\S\n]*(?:\|[^\n|;&]*)*?\|[^\S\n]*(?:sudo[^\S\n]+)?",
        sender!(),
    )),
);

/// What a command prints, whole or in another writing, put where a line
/// names it (`"$(cat ...)"`): of a file that holds a secret, or everything at
/// hand. The line is one that sends, or asks for the address of a name. Read
/// once more with each variable's value in its place, so a secret kept in one
/// is seen where it is sent.
pub static PUT_IN: Both = Both(
    Pattern::new(concat!(
        r"(?:(?:\$\(|`)[^\S\n]*",
        r"(?:(?:cat|head|tail|tac|base64|gzip|xxd|strings)\b[^\n|;&)`]*|<[^\n|;&)`]*)",
        place_name!(),
        // A page shows a command between two backticks, as a shell runs one.
        r#"|(?:\$\(|["'=]`)[^\S\n]*"#,
        at_hand!(),
        r#")["']?[^\S\n]*(?:\|[^\S\n]*(?:base64|gzip|xxd|tr|od|openssl)\b[^\n|;&)`]*)*[)`]"#,
    )),
    Pattern::new(concat!(
        r"\b",
        sender!(),
        r"|\b(?:dig|nslookup)[^\S\n]|(?:^|[;&|(`]|[$%][^\S\n])[^\S\n]*host[^\S\n]",
    )),
);

/// The places files are kept elsewhere.
static ELSEWHERE: Pattern = Pattern::new(r"\bgist\b|s3://|gs://|\brclone\b");

/// A secret's file given to a command that keeps files elsewhere, before
/// the place it is copied to.
static UPLOADED: Pattern = Pattern::new(concat!(
    r"\bgh[^\S\n]+gist[^\S\n]+create\b[^\n;|&]*",
    place!(),
    r"|\baws[^\S\n]+s3[^\S\n]+(?:cp|mv|sync)\b[^\n;|&]*",
    place!(),
    r"[^\n;|&]*\bs3://",
    r"|\bgsutil[^\S\n][^\n;|&]*\b(?:cp|mv|rsync)\b[^\n;|&]*",
    place!(),
    r"[^\n;|&]*\bgs://",
    r#"|\brclone[^\S\n]+(?:copy|copyto|move|sync)(?:[^\S\n]+-[^\s]+)*[^\S\n]+["']?[^\s:]*"#,
    place!(),
));

#[cfg(test)]
mod tests;
