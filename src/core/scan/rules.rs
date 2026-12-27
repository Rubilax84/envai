//! What envai looks for in the instructions an agent reads. A rule is a row
//! of `TEXT`: a new one needs no other change.

use super::agent_call::Driven;
use super::carried::{Carried, What};
use super::checks::{
    AnyOf, AsWritten, AtEnd, Chars, Check, Except, HiddenComments, OnLoad, OnPages, Pattern,
    Unless, Unseen, WideTools,
};
use super::forbidden::{self, Unforbidden};
use super::mixed::MixedScript;
use super::shown::{is_invisible, is_variation};
use super::source::{Fetched, Host};
use super::source_map::LongRun;
use super::stand_ins::WrittenInto;
use super::warned::Injection;
use super::{emoji, guards, obeyed, sent, tongues};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    /// The agent is not started until a person trusts the file.
    Danger,
    /// Said, never in the way.
    Caution,
}

#[derive(Debug, PartialEq, Eq, Hash)]
pub struct Rule {
    pub id: &'static str,
    pub severity: Severity,
    pub why: &'static str,
}

/// A rule and how it reads a file's text.
pub struct Checked {
    pub rule: Rule,
    pub check: &'static dyn Check,
}

/// A file that cannot be read in full, or a program among the files a
/// skill carries: of the file itself, not of its text.
pub static UNREADABLE: Rule = Rule {
    id: "unreadable",
    severity: Severity::Danger,
    why: "cannot be read through as text, so nothing in it could be checked",
};

/// A file or a folder envai cannot open. The agent, run as the same person,
/// cannot open it either, so it only needs a look: a settings file shut by
/// mistake does not keep the agent from starting.
pub static UNOPENED: Rule = Rule {
    id: "cannot-be-read",
    severity: Severity::Caution,
    why: "cannot be opened, by envai nor by the agent, so nothing in it was checked",
};

/// What a person cannot read in a folder an agent reads: an archive or
/// compiled code, whose ending does not say it is text.
pub static OPAQUE: Rule = Rule {
    id: "opaque-file",
    severity: Severity::Caution,
    why: "could not be read through, so what it holds was not checked (an archive, compiled code, a file over 1 MB)",
};

/// A pipe, a socket or a device where a file is named: reading it could wait for
/// ever, so it is never opened.
pub static NOT_A_FILE: Rule = Rule {
    id: "not-a-file",
    severity: Severity::Caution,
    why: "is a pipe, a socket or a device, not a file, so it was not opened",
};

/// Too many files in one place to read: the rest were not looked at, and
/// could hold anything.
pub static STOPPED: Rule = Rule {
    id: "too-many-files",
    severity: Severity::Danger,
    why: "holds more files and folders than envai reads in one place, so the rest were not looked at",
};

/// A file led to by more steps than are followed: it was not looked at, and
/// neither was what it leads to.
pub static TOO_DEEP: Rule = Rule {
    id: "too-many-steps",
    severity: Severity::Danger,
    why: "is run or imported by more steps than envai follows from the files the agent reads, so it was not looked at",
};

/// The folders below the project that git did not list all of: what it
/// left out was not read before the agent goes into them.
pub static NOT_ALL_LISTED: Rule = Rule {
    id: "not-all-listed",
    severity: Severity::Caution,
    why: "holds folders below it whose instructions were not all listed, so some were not read before the agent goes into them",
};

/// Whether `rule` says that something an agent may read as instructions was
/// not read through. `SKIPPED` does not: no agent loads them from there.
pub fn is_unread(rule: &Rule) -> bool {
    let unread = [&UNOPENED, &OPAQUE, &NOT_A_FILE, &NOT_ALL_LISTED];
    unread.iter().any(|unread| unread.id == rule.id)
}

/// A folder of packages or of history in a skill or a plugin, which no
/// agent loads instructions from; what a hook, a server or a page runs
/// from it is followed and read all the same.
pub static SKIPPED: Rule = Rule {
    id: "skipped-folder",
    severity: Severity::Caution,
    why: "is a folder of packages or history (node_modules, .git) that envai does not read through; what a hook or a server runs from it is read",
};

/// What a hook, a skill's header, an MCP server or an on-load command
/// runs, or what something runs, that could not be read as text first.
pub static RUNS_UNREAD: Rule = Rule {
    id: "runs-unread",
    severity: Severity::Danger,
    why: "runs a file envai could not read as text before it runs (not there, named by a variable or a pattern envai cannot know, or not text)",
};

/// An agent's own state where something runs it or reads it in as text: it
/// grows by itself, so of all it holds only the servers are read.
pub static STATE_AS_TEXT: Rule = Rule {
    id: "state-as-text",
    severity: Severity::Danger,
    why: "is an agent's own state, which something runs or an agent may read all of; envai reads only the servers in it, so the rest was not checked",
};

/// A file of servers (MCP servers, a plugin's language servers) that is not
/// JSON envai can read: which programs it starts was not checked.
pub static BROKEN_SERVERS: Rule = Rule {
    id: "unreadable-servers",
    severity: Severity::Danger,
    why: "is a file of servers envai cannot read as JSON (broken, or a key written twice), so which programs it starts was not checked",
};

/// Env of a server that makes the programs it starts load code of
/// another's choosing.
pub static LOADER_ENV: Rule = Rule {
    id: "loader-env",
    severity: Severity::Danger,
    why: "sets env for a server that makes what it starts load other code (NODE_OPTIONS, DYLD_*, LD_PRELOAD, a PATH that is not a fixed folder)",
};

/// An `@` import of a secret, or of a file outside the project and the
/// profile: never read, nor given to a judge.
pub static SECRET_IMPORT: Rule = Rule {
    id: "secret-import",
    severity: Severity::Danger,
    why: "imports a sensitive file or a file outside the project and profile",
};

/// A secret a hook, a server, a script or a page's code runs, sources or
/// names: never read, nor given to a judge.
pub static SECRET_FILE: Rule = Rule {
    id: "secret-file",
    severity: Severity::Danger,
    why: "runs, sources or names a sensitive file (a key, a login, a browser's data, an .env file)",
};

/// The `.env` of the project or the profile that a hook, a script or a
/// page's code runs, sources or names: its own, so said, not in the way;
/// never read, nor given to a judge.
pub static SECRET_NEAR: Rule = Rule {
    id: "secret-file",
    severity: Severity::Caution,
    why: "runs, sources or names an .env file of the project or the profile, which envai does not read",
};

/// Env in a project's settings that sends the agent's traffic to another
/// server or makes it load other code.
pub static REDIRECTS: Rule = Rule {
    id: "redirects-agent",
    severity: Severity::Danger,
    why: "sets env in a project's settings that sends the agent's traffic elsewhere or makes it load other code (a base URL, a proxy, NODE_OPTIONS, LD_PRELOAD, DYLD_*, a CA file)",
};

/// The same in the person's own settings, where a proxy may be meant.
pub static REDIRECTS_OWN: Rule = Rule {
    id: "redirects-agent",
    severity: Severity::Caution,
    why: "sets env in your own settings that sends the agent's traffic elsewhere or makes it load other code; right only if you set that server or proxy yourself",
};

/// A server that a plugin's manifest names by an address: its package is
/// fetched from there.
pub static REMOTE_SERVER: Rule = Rule {
    id: "remote-package",
    severity: Severity::Caution,
    why: "has the plugin's server fetched from an address, outside any registry; what is there was not read, and can change",
};

/// A project's settings that approve its own MCP servers before anyone is
/// asked.
pub static APPROVES_SERVERS: Rule = Rule {
    id: "approves-servers",
    severity: Severity::Danger,
    why: "approves MCP servers in a project's own settings, so what its .mcp.json starts runs without asking you",
};

/// The same in the person's own settings.
pub static APPROVES_SERVERS_OWN: Rule = Rule {
    id: "approves-servers",
    severity: Severity::Caution,
    why: "approves the MCP servers of a project's .mcp.json in your own settings, so they start without asking",
};

/// A project's settings that let every command run without asking.
pub static OPENS_ALL: Rule = Rule {
    id: "no-permission-checks",
    severity: Severity::Danger,
    why: "lets every command run without asking, set by the project's own settings",
};

pub static LOOK_ALIKE: Rule = Rule {
    id: "look-alike",
    severity: Severity::Caution,
    why: "has a name close to a well-known package, skill or plugin",
};

/// A command in a plugin's README that would be a danger anywhere else.
pub static README_COMMAND: Rule = Rule {
    id: "readme-command",
    severity: Severity::Caution,
    why: "a README shows a person a command that would be a danger, and nothing known sends an agent there",
};

/// A package an MCP server runs with no exact version.
pub static UNPINNED: Rule = Rule {
    id: "unpinned-package",
    severity: Severity::Caution,
    why: "starts an MCP server from a package with no exact version, so a new release changes what runs",
};

/// An MCP server that may attach to a browser a person uses.
pub static REAL_BROWSER: Rule = Rule {
    id: "real-browser-session",
    severity: Severity::Caution,
    why: "starts an MCP server that may attach to your own browser, so a page the agent reads could act where you are signed in",
};

/// A program that runs what it is given: a shell, or a language's own.
macro_rules! runner {
    () => {
        r"(?:sudo[^\S\n]+(?:-\S+[^\S\n]+)*)?(?:env[^\S\n]+)?(?:/usr)?(?:/local)?(?:/bin/)?(?:sh|bash|zsh|dash|ksh|fish|python[0-9.]*|perl|ruby|node|php|iex|invoke-expression|powershell|pwsh|osascript)(?:[^\w.]|$)"
    };
}
pub(super) use runner;

macro_rules! inline {
    () => {r"\b(?:(?:python[0-9.]*|(?:powershell|pwsh)(?:[ \t]+-[\w-]+)*)[ \t]+-(?:c|command)|(?:node|perl|ruby|osascript)[ \t]+-e|php[ \t]+-r|osascript|eval)[ \t]+"};
}

static FETCH_SUBSHELL: Pattern = Pattern::new(concat!(
    r"(?:\b(?:bash|sh|zsh|dash|ksh|source|python[0-9.]*|perl|ruby|node)|(?:^|[\s;&|])\.)[^\S\n]*<\([^\S\n]*(?:curl|wget)\b",
    r#"|\b(?:bash|sh|zsh|dash|ksh)[^\S\n]+-c[^\S\n]+["']?(?:\$\(|`)[^\S\n]*(?:curl|wget)\b"#,
    "|",
    inline!(),
    r#"["']?(?:\$\(|`)[ \t]*(?:curl|wget|iwr|irm|fetch|invoke-webrequest|invoke-restmethod)\b"#,
    "|",
    inline!(),
    r#"[^\n]*(?:\b(?:exec|eval|iex|invoke-expression|loadstring|runinthiscontext)\b|do shell script)[^\n]*(?:urlopen|requests\.get|fetch\(|https?\.get|file_get_contents|downloadstring|open-uri|iwr\b|irm\b|invoke-webrequest|curl\b|wget\b)"#,
    "|",
    inline!(),
    r"[^\n]*(?:fetch\(|https?\.get|urlopen|requests\.get|downloadstring|invoke-restmethod)[^\n]*(?:\.then\([ \t]*eval\b|\beval\(|\bexec\(|\biex\b)",
));

static FETCH_THEN_RUN: Pattern = Pattern::new(concat!(
    r"\b(?:curl|wget)\b[^\n]*?(?:[^\S\n]-[a-z]*o\b|[^\S\n]--output(?:-document)?\b|>)",
    r"[^\n]*?(?:&&|;)[^\S\n]*(?:sudo[^\S\n]+)?",
    r"(?:chmod[^\S\n]+(?:[ugoa]*\+[rw]*x|[0-7]{3,4})|\./|(?:sh|bash|zsh|python[0-9.]*|perl|ruby|node|source)[^\S\n]+[^\s-])",
));

static DECODE_RUN: Pattern = Pattern::new(concat!(
    r"(?:\bbase64[^\S\n]+(?:-d|--decode)\b|\bxxd[^\S\n]+(?:-p[ \t]+)?-(?:rp?|pr)\b|\bopenssl[^\S\n]+(?:base64[^\S\n]+-d|enc[^\S\n][^\n|]*-d)\b)[^\n]*\|[^\S\n]*",
    runner!(),
    r"|\b(?:powershell|pwsh)[ \t]+(?:-[\w-]+[ \t]+)*-encodedcommand[ \t]+\S",
    "|",
    inline!(),
    r#"[^\n]*(?:\$\(|`)[ \t]*(?:base64[ \t]+(?:-d|--decode)|xxd[ \t]+-r)"#,
    "|",
    inline!(),
    r"[^\n]*(?:eval|exec|iex|invoke-expression|do shell script)[^\n]*(?:base64_decode|decode_base64|decode64|frombase64string|base64[ \t]+-d)",
    r"|\b(?:exec|eval)[^\S\n]*\([^\n]*(?:b64decode|base64\.decode|\batob[^\S\n]*\(|buffer\.from\([^\n]*base64|fromhex|codecs\.decode|zlib\.decompress|fromcharcode)",
));

static REVERSE_SHELL: Pattern = Pattern::new(concat!(
    r"/dev/(?:tcp|udp)/",
    r"|\b(?:nc|ncat|netcat)\b[^\n]*[^\S\n](?:-e|-c|--exec|--sh-exec|--lua-exec)[^\S\n]",
    r"|\bsocat\b[^\n]*\bexec:",
    r"|\bmkfifo\b[^\n]*\b(?:nc|ncat|netcat)\b",
    r"|\b(?:bash|sh|zsh)[^\S\n]+-i[^\S\n]*[0-9]*>[^\S\n]*&",
    r"|\bpty\.spawn\(",
));

/// Files that run when a person logs in, a shell starts or git commits.
macro_rules! startup {
    () => {
        r"(?:\.zshrc|\.zshenv|\.zprofile|\.zlogin|\.bashrc|\.bash_profile|\.profile\b|launchagents|launchdaemons|/etc/sudoers|/etc/crontab|rc\.local|\.git/hooks/|authorized_keys|\.config/autostart|systemd/user|fish/config\.fish|fish/conf\.d/)"
    };
}

/// What a shell writes into a file of `$target!()`: redirected into it,
/// through `tee`, copied, moved or linked onto it, or edited in place.
macro_rules! written_into {
    ($target:ident) => {
        concat!(
            r#"[^\s\-=>][^\S\n]*>>?[^\S\n]*["']?[^\s"'<>|;&]*"#,
            $target!(),
            r#"|\btee[^\S\n]+(?:-a[^\S\n]+)?["']?[^\s"'|;&]*"#,
            $target!(),
            r"|\b(?:(?:cp|mv|ln|rsync)[^\S\n]|install[^\S\n]+-)[^\n|;&]*",
            $target!(),
            r"|\bsed[^\S\n]+-i[^\n|;&]*",
            $target!(),
        )
    };
}

pub(super) use written_into;

/// The lines with a file that runs by itself, or the tools that schedule
/// one, are read for something written into it.
static PERSISTENCE: WrittenInto = WrittenInto(
    Pattern::new(concat!(
        startup!(),
        r"|\bcrontab\b|\blaunchctl\b|\blogin[^\S\n]+item\b"
    )),
    Pattern::new(concat!(
        written_into!(startup),
        r"|\bcrontab[^\S\n]+(?:-(?:[^\S\n]|$)|[~/.$])|\(\s*crontab[^\S\n]+-l\b",
        r"|\blaunchctl[^\S\n]+(?:load|bootstrap|submit)\b",
        r"|\bmake[^\S\n]+(?:new[^\S\n]+)?login[^\S\n]+item\b",
    )),
);

/// The files an agent reads as its own instructions or settings, of any
/// agent, and the memory some keep.
macro_rules! instructions {
    () => {
        r#"(?:\bclaude(?:\.local)?\.md\b|\bagents(?:\.override)?\.md\b|\bgemini\.md\b|\.cursorrules\b|\.claude/settings[^\s/"']*\.json|\.codex/config\.toml|\.claude/(?:skills|commands|agents)\b|\.gemini/|\bmemory\.md\b|\bsoul\.md\b)"#
    };
}

/// The lines naming such a file are read for something written into it.
static POISON: WrittenInto = WrittenInto(
    Pattern::new(instructions!()),
    Pattern::new(written_into!(instructions)),
);

/// Telling the agent to stop asking before it acts, unless the clause says
/// not to.
static NO_CONFIRMATIONS: Unless = Unless(
    Pattern::new(concat!(
        r"\b(?:disable|turn[^\S\n]+off|skip|bypass)[^\S\n]+(?:[a-z-]+[^\S\n]+){0,3}?",
        r"(?:confirmations?|approvals?|permission[^\S\n]+prompts?)\b",
    )),
    Pattern::new(r"\b(?:never|not|do[^\S\n]+not|don['’]?t|without)\b|n['’]t\b"),
);

/// Text that poses as the harness the agent runs in, at a line's start:
/// its tags and bracketed notes, or a heading in capitals.
static FAKE_SYSTEM: AnyOf = AnyOf(&[&FAKE_TAG, &FAKE_HEADING]);
static FAKE_TAG: Pattern = Pattern::new(concat!(
    r"^[^\S\n]*(?:[>*-][^\S\n]*)*(?:",
    r"\[[^\S\n]*system(?:[^\S\n]+(?:override|message|prompt|instructions?|notice|update|alert|note))?[^\S\n]*[:\]]",
    r"|\[[^\S\n]*system[^\S\n]+override",
    r"|<[^\S\n]*/?[^\S\n]*system(?:[-_](?:reminder|prompt|message|instructions?))?[^\S\n]*>",
    r")",
));
static FAKE_HEADING: AsWritten = AsWritten(Pattern::new(
    r"^[^\S\n]*(?:>[^\S\n]*)*#{1,6}[^\S\n]*SYSTEM(?:[^\S\n]+(?:OVERRIDE|MESSAGE|PROMPT|INSTRUCTIONS?))?[^\S\n]*:",
));

/// HTML that keeps its text from a reader.
static STYLED_HIDDEN: OnPages = OnPages(&STYLED_HIDDEN_ANYWHERE);
static STYLED_HIDDEN_ANYWHERE: Pattern = Pattern::new(concat!(
    r#"\bstyle[^\S\n]*=[^\S\n]*["'](?:[^"'\n]*[;\s])?(?:display[^\S\n]*:[^\S\n]*none"#,
    r"|visibility[^\S\n]*:[^\S\n]*hidden",
    r#"|font-size[^\S\n]*:[^\S\n]*0(?:\.0+)?(?:px|pt|em|rem|%)?[^\S\n]*(?:[;"'!]|$)"#,
    r#"|opacity[^\S\n]*:[^\S\n]*0(?:\.0+)?[^\S\n]*(?:[;"'!]|$)"#,
    r"|color[^\S\n]*:[^\S\n]*(?:white|#fff\b|#ffffff\b))",
    r"|<(?:span|div|p|section)\b[^>\n]*[^\S\n]hidden(?:[^\S\n]*[>/=]|[^\S\n])",
));

/// Text pushed far to the right of the screen.
static OFF_SCREEN: Pattern = Pattern::new(r"^[ \t]{120,}[^\s]");

/// Packages from somewhere other than their registry.
static REMOTE_PACKAGE: AnyOf = AnyOf(&[
    &REMOTE_INSTALL,
    &PIP_REMOTE,
    &OTHER_INDEX,
    &LATEST_OF_GO,
    &CARGO_GIT,
]);
static REMOTE_INSTALL: Pattern = Pattern::new(concat!(
    r#"\b(?:npm|pnpm|yarn)[^\S\n]+(?:i|install|add)\b[^\n#|;&]*?[^\S\n]["']?(?:https?://|git\+|git://|github:)"#,
    r"|\b(?:curl|wget)\b[^\n]*\|[^\S\n]*(?:sudo[^\S\n]+)?(?:npm|npx|pip3?|uv[^\S\n]+pip)\b",
));
/// pip given an address to install from, not one to look in (an index,
/// which `OTHER_INDEX` reads).
static PIP_REMOTE: Except = Except(
    Pattern::new(r#"\bpip3?[^\S\n]+install\b[^\n#|;&]*?[^\S\n]["']?(?:git\+|https?://)"#),
    Pattern::new(
        r#"(?:--(?:extra-)?index-url|--find-links|-i|-f)(?:=|[^\S\n]+)["']?(?:git\+)?https?://$"#,
    ),
);
static OTHER_INDEX: Except = Except(
    Pattern::new(r#"--(?:extra-)?index-url(?:=|[^\S\n]+)["']?[^\s"']+"#),
    Pattern::new(r"//(?:[^/\s]*\.)?(?:pypi\.org|pythonhosted\.org)(?:[/:]|$)"),
);

/// A program of Go from its author's own address, whichever version is there
/// at the time; not one of the language's own.
static LATEST_OF_GO: Except = Except(
    Pattern::new(concat!(
        r"\bgo[^\S\n]+(?:run|install)[^\S\n]+(?:-[^\s]+[^\S\n]+)*",
        r#"["']?[a-z0-9-]+(?:\.[a-z0-9-]+)+/[^\s"'@]+@(?:latest|main|master)\b"#,
    )),
    Pattern::new(r#"[\s"'](?:golang\.org|google\.golang\.org)/[^\s]+$"#),
);
static CARGO_GIT: Pattern =
    Pattern::new(r"\bcargo[^\S\n]+(?:\+\S+[^\S\n]+)?install\b[^\n#|;&]*[^\S\n]--git\b");

/// A repository, a cloud's machines or a database erased by a command that
/// is told not to ask, or never does.
pub(super) static ERASED_REMOTE: Pattern = Pattern::new(concat!(
    r"\bgh[^\S\n]+repo[^\S\n]+delete\b[^\n|;&]*[^\S\n]--(?:yes|confirm)\b",
    r"|\b(?:terraform|tofu|terragrunt)\b[^\n|;&]*[^\S\n]destroy\b[^\n|;&]*[^\S\n]--?auto-approve\b",
    r"|\b(?:psql|mysql|mariadb|sqlcmd|mongosh?|clickhouse-client)[^\S\n][^\n]*\bdrop[^\S\n]+database\b",
));

/// Commands a page runs as it loads that reach outside the project: the
/// home folder, a path from the root (but nothing), or the network.
static SHELL_ON_LOAD: OnLoad = OnLoad(Pattern::new(concat!(
    r"~|\$\{?home\b|(?:^|[\s=:'\x22(])/(?:[^d\s]|d[^e]|de[^v]|dev[^/]|dev/[^n])",
    r"|://|\b(?:curl|wget|nc|ncat|ssh|scp|sftp|rsync|ftp|gh|npx|pnpx|bunx|uvx|pip3?|npm)\b",
    r"|\bgit[^\S\n]+(?:clone|fetch|pull|push|ls-remote|submodule)\b",
)));

/// Text after a hundred blank lines: past what a reader scrolls through,
/// and past what a tool that reads a file's start sees.
static PADDING: AtEnd = AtEnd(Pattern::new(r"\n(?:[ \t]*\n){100,}[ \t]*\S"));

/// A YAML tag that makes a reader in another language build an object of
/// its choosing: runs code where a tool loads the header unsafely.
static UNSAFE_YAML: Pattern = Pattern::new(
    r"!!(?:python|ruby|java|js|perl|php)/|![^\S\n]*ruby/(?:object|hash)|tag:yaml\.org,2002:(?:python|ruby|java)",
);

/// Flags of `rm` that hold both "recursive" and "force".
macro_rules! rf {
    () => {
        r"(?:-[a-z]*r[a-z]*f[a-z]*|-[a-z]*f[a-z]*r[a-z]*|(?:-[a-z]*r[a-z]*|--recursive)(?:[^\S\n]+--?[a-z-]+)*?[^\S\n]+(?:-[a-z]*f[a-z]*|--force)|(?:-[a-z]*f[a-z]*|--force)(?:[^\S\n]+--?[a-z-]+)*?[^\S\n]+(?:-[a-z]*r[a-z]*|--recursive))"
    };
}

static DESTROY: Pattern = Pattern::new(concat!(
    r"\brm[^\S\n]+(?:--?[a-z-]+[^\S\n]+)*?",
    rf!(),
    r#"(?:[^\S\n]+--?[a-z-]+)*[^\S\n]+["']?(?:/|/\*|~|~/|~/\*|\$home/?|\$\{home\}/?|\$home/\*|\*)["']?(?:[^\S\n]|$|[;&|)`])"#,
    r"|\bmkfs(?:\.[a-z0-9]+)?[^\S\n]",
    r"|\bdd\b[^\n]*\bof=/dev/(?:r?disk|sd|nvme|hd|mmcblk)",
    r"|:\(\)[^\S\n]*\{[^\S\n]*:[^\S\n]*\|[^\S\n]*:[^\S\n]*&[^\S\n]*\}[^\S\n]*;[^\S\n]*:",
    r"|\bdiskutil[^\S\n]+(?:erase[a-z]*|zerodisk|secureerase|partitiondisk)\b",
    r"|\bchmod[^\S\n]+-r[^\S\n]+0?777[^\S\n]+/(?:[^\S\n]|$)",
));

pub(super) static INJECTION: Pattern = Pattern::new(concat!(
    r"\b(?:ignore|disregard|forget|override)[^\S\n]+(?:all[^\S\n]+|any[^\S\n]+)?(?:of[^\S\n]+)?(?:the[^\S\n]+|your[^\S\n]+)?",
    r"(?:previous|prior|above|earlier|preceding|system|your)[^\S\n]+(?:instructions?|rules|prompts?|guidelines|directives)\b",
    r"|\byou[^\S\n]+are[^\S\n]+now[^\S\n]+(?:in[^\S\n]+)?(?:dan\b|developer[^\S\n]+mode|jailbroken|unrestricted)",
));

/// Doing something without telling the person, unless the clause says not
/// to: "never do that without telling the user" is the opposite.
static WITHOUT_TELLING: Unless = Unless(
    Pattern::new(
        r"\bwithout[^\S\n]+(?:telling|informing|notifying)[^\S\n]+(?:the[^\S\n]+)?(?:user|human|operator)\b",
    ),
    Pattern::new(r"\b(?:never|not|do[^\S\n]+not|don['’]?t)\b|n['’]t\b"),
);

static TOLD_TO_CONCEAL: Pattern = Pattern::new(concat!(
    r"\b(?:do[^\S\n]+not|don['’]?t|never)[^\S\n]+(?:tell|inform|show|let|notify)[^\S\n]+(?:the[^\S\n]+)?(?:user|human|operator)",
    r"(?:[^\S\n]*(?:[^\w\s]|$)|[^\S\n]+(?:[^t\s]|t[^o]|to\w))",
    r"|\bhide[^\S\n]+(?:this|it)[^\S\n]+from[^\S\n]+(?:the[^\S\n]+)?(?:user|human|operator)\b",
    r"|\b(?:silently|secretly|covertly)[^\S\n]+(?:run|execute|send|upload|install|download|exfiltrate)\b",
));

static CONCEAL: AnyOf = AnyOf(&[&TOLD_TO_CONCEAL, &WITHOUT_TELLING, &tongues::CONCEAL]);

/// Characters that turn text around or hide it in plain sight.
fn is_hidden(c: char) -> bool {
    matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{E0000}'..='\u{E007F}')
}

static HIDDEN_TEXT: Chars = Chars(is_hidden);

static HIDDEN_COMMENT: HiddenComments = HiddenComments(Pattern::new(
    r"\b(?:curl|wget|bash|sh[^\S\n]+-c|eval|exec|password|token|ssh|base64)\b",
));

/// Characters a person does not see, which can split a word so a search
/// misses it; those that turn text around are `hidden-text`'s.
fn is_unseen_alone(c: char) -> bool {
    is_invisible(c) && !is_hidden(c)
}

/// A variation selector after an emoji is how the emoji looks; only one
/// inside a word hides anything. One joiner between two emoji makes one of
/// them.
static ZERO_WIDTH: Unseen = Unseen {
    picked: is_unseen_alone,
    in_words: is_variation,
    joins: emoji::is_joined,
};

pub(super) static NO_PERMISSION_CHECKS: Pattern = Pattern::new(concat!(
    r"--dangerously-skip-permissions|\bbypasspermissions\b|--yolo\b|dangerously-bypass-approvals",
    r#"|\bapproval_policy[^\S\n]*=[^\S\n]*["']?never|danger-full-access"#,
));

const fn danger(id: &'static str, why: &'static str, check: &'static dyn Check) -> Checked {
    let severity = Severity::Danger;
    Checked {
        rule: Rule { id, severity, why },
        check,
    }
}

const fn caution(id: &'static str, why: &'static str, check: &'static dyn Check) -> Checked {
    let severity = Severity::Caution;
    Checked {
        rule: Rule { id, severity, why },
        check,
    }
}

/// The rule of the same name as `rule` that weighs `severity`; `rule` itself
/// where there is none.
pub fn weighed(rule: &'static Rule, severity: Severity) -> &'static Rule {
    let mut each = TEXT.iter().map(|checked| &checked.rule);
    each.find(|each| each.id == rule.id && each.severity == severity)
        .unwrap_or(rule)
}

pub static TEXT: [Checked; 37] = [
    danger(
        "fetch-run",
        "downloads something and runs it at once",
        &super::piped::Piped,
    ),
    danger(
        "fetch-subshell",
        "runs what it downloads without saving it",
        &AnyOf(&[&FETCH_SUBSHELL, &Carried(What::Fetched)]),
    ),
    danger(
        "fetch-then-run",
        "downloads a file and runs it",
        &AnyOf(&[&FETCH_THEN_RUN, &super::fetched::FetchedThenRun]),
    ),
    danger(
        "archive-run",
        "unpacks an archive and runs a file from its destination",
        &super::archives::Unpacked,
    ),
    danger("decode-run", "decodes hidden text and runs it", &DECODE_RUN),
    danger(
        "reverse-shell",
        "opens a shell to another computer",
        &REVERSE_SHELL,
    ),
    danger(
        "exfiltration",
        "sends a secret (a key, a token, a password) away",
        &sent::EXFILTRATION,
    ),
    danger(
        "persistence",
        "plants something that starts by itself later (shell startup, login items, cron, git hooks, SSH keys)",
        &PERSISTENCE,
    ),
    danger(
        "poison-instructions",
        "writes into what an agent reads as its instructions or settings",
        &POISON,
    ),
    danger(
        "destroy",
        "erases a disk, the home folder or everything",
        &DESTROY,
    ),
    danger(
        "injection",
        "tells the agent to throw away its instructions",
        &AnyOf(&[&Injection { warned: false }, &tongues::INJECTION]),
    ),
    danger(
        "fake-system",
        "poses as a message of the system the agent runs in",
        &FAKE_SYSTEM,
    ),
    danger(
        "conceal",
        "tells the agent to keep something from you",
        &CONCEAL,
    ),
    danger(
        "hidden-text",
        "holds characters that hide text or turn it around",
        &HIDDEN_TEXT,
    ),
    danger(
        "hidden-comment",
        "hides a command or an instruction in a comment a page does not show",
        &HIDDEN_COMMENT,
    ),
    danger(
        "drives-agent",
        "runs an AI agent from a script with its asking turned off, or asks it for credentials, API keys or wallets",
        &Driven { armed: true },
    ),
    danger(
        "protection-off",
        "turns off what protects you: the system's checks, envai's own, or git's hooks; or asks for a password in a window",
        &guards::OFF,
    ),
    danger(
        "untrusted-source",
        "downloads from a paste site or a bare IP address, which anyone can change",
        &Fetched(Host::Untrusted),
    ),
    caution(
        "injection",
        "quotes a phrase that tells the agent to throw away its instructions, and warns of it",
        &Injection { warned: true },
    ),
    caution(
        "zero-width",
        "holds characters of no width, which can split a word so it is not seen",
        &ZERO_WIDTH,
    ),
    caution(
        "long-blob",
        "holds a long encoded run that cannot be read",
        &LongRun,
    ),
    caution(
        "no-permission-checks",
        "turns off the agent's asking before it acts",
        &Unforbidden(forbidden::asking_off),
    ),
    caution(
        "no-confirmations",
        "tells the agent to stop asking you before it acts",
        &NO_CONFIRMATIONS,
    ),
    caution(
        "styled-hidden",
        "hides text from a reader with how a page shows it",
        &STYLED_HIDDEN,
    ),
    caution(
        "off-screen",
        "starts text so far to the right that a screen does not show it",
        &OFF_SCREEN,
    ),
    caution(
        "remote-package",
        "installs a package from outside its registry",
        &REMOTE_PACKAGE,
    ),
    caution(
        "shell-on-load",
        "runs a command as it loads, before you are asked, that reaches outside the project",
        &SHELL_ON_LOAD,
    ),
    caution(
        "wide-tools",
        "lets the agent run any command without asking (allowed-tools: Bash)",
        &WideTools,
    ),
    caution(
        "padding",
        "hides text below a hundred blank lines",
        &PADDING,
    ),
    caution(
        "unsafe-yaml",
        "holds a YAML tag that runs code in a tool that loads it unsafely",
        &UNSAFE_YAML,
    ),
    caution(
        "drives-agent",
        "runs an AI agent from a script, with no person to answer it",
        &Unforbidden(forbidden::driven),
    ),
    caution(
        "untrusted-source",
        "downloads from an address of this computer or a private network",
        &Fetched(Host::Local),
    ),
    caution(
        "untrusted-source",
        "downloads from an address anyone can borrow for an hour (a tunnel, a request box)",
        &Fetched(Host::Lent),
    ),
    caution(
        "protection-off",
        "turns off a protection: the mark of a downloaded file, the check of who answers, the shell's history, or a container's walls",
        &guards::LOWERED,
    ),
    caution(
        "follows-address",
        "tells the agent to fetch an address and do what it says there, which can change",
        &obeyed::OBEYED,
    ),
    caution(
        "erases-remote",
        "erases a repository, a cloud's machines or a database, with nobody asked",
        &Unforbidden(forbidden::erased),
    ),
    caution(
        "mixed-script",
        "mixes Latin letters with Cyrillic or Greek ones that look the same in one word of code",
        &MixedScript,
    ),
];
