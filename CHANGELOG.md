# Changelog

## Unreleased

### Added

- `envai recall --set on` also adds a `SubagentStart` hook. A subagent starts
  with up to five entries of this folder's past sessions closest to its task,
  each under its `--show` address. The task is read from the parent's waiting
  Agent call. The parent's own transcript, entries younger than five minutes,
  and entries holding too little of the task's rarer words are left out. The
  search gives up after 2.5 s and never fails the start.

### Changed

- `envai recall --tune` asks `python3.13` what it is before anything else,
  and refuses any build but CPython 3.13 on Apple silicon (arm64), the only
  one its pinned wheels exist for. Before, such a build failed inside pip.
- The crate builds on Linux without dead-code warnings: the recall@5 check and
  the tune package path are compiled only where they run.

### Fixed

- `envai recall` masks the rest of a line once a secret's name stands on it,
  whatever stands between: emphasis (`**Password:** x`, `_Password_: x`), a
  code span, brackets, an XML tag, punctuation or blanks inside the value
  (`DB_PASSWORD=Winter)2024`, `password: Winter 2024`), plurals and numbered
  names (`passwords:`, `password1:`), names with a space (`api key:`,
  `private key:`, `ssh key:`, `seed phrase:`, `recovery codes:`), `mnemonic:`,
  a bare `bearer x` or `Authorization: x`, and the next line when the name ends
  its own, past blank lines and a list item's mark. Kept are a code reference
  after the name (`process.env.X`, a type, a call), a declaration
  (`type Token = ...`), a name inside a string that closes, and a name inside
  a longer word (`passport`, `tokenizer`). Also masked: the password of
  `curl -u user:password` and `--user`, and a long flag's whole argument up to
  a blank. More prose and code is masked than before; caches built before are
  rebuilt.
- A compaction summary left for a session that never took it expires after
  three days, and the version sweep deletes the folder of summaries.
- A pre-release ending in `rc10` is newer than one ending in `rc2`.
- A private folder that already existed with wider permissions is narrowed to
  its owner; a link in its place is left alone. A symlinked `subagents`
  folder is not followed when transcripts are listed.
- A home under a temporary folder (`/tmp`, `/private/var/folders`) keeps its
  sessions and stays writable for the agents confined there; the test suite
  passes with `CARGO_TARGET_DIR` under such a folder.
- `envai recall` masks any value after a secret's name, with or without
  blanks around the `:` or `=`, unless it is plainly not a secret: code (a
  path of names, or a call, index or generic), a type word, a template, a
  placeholder, a query parameter, or a grammar word. Length and digits no
  longer decide. Also masked: a quoted passphrase in Title Case, every line of
  a quoted value that spans lines, the next line after a key that ends its
  line (`Password:`), the column under a `password` header in a markdown
  table, `Passwort:`, `contraseña:`, `senha:`, `pass:` and a full-width colon.
  Caches built before are rebuilt.
- Two transcripts no longer share an address: an address grows only as far
  as it must to part from another. `--show` with an address that names more
  than one transcript, such as one printed before it grew, fails and lists
  each with its own address.
- An envai pre-release is now older than its release, so `0.16.0-rc1` is
  offered `0.16.0`.
- A recall cache write left half done by a crash is deleted with the caches
  of an older mask.
- The integration tests make their folders under Cargo's target folder, so
  they pass whatever `TMPDIR` says.
- `envai recall` masks a secret in a code span after its key
  (``password: `x` ``, ``DB_PASSWORD=`x` ``); a backtick reads as a command
  only when a program's name and a blank follow it. A command without a
  description is split as the shell splits it, so `NAME="a b c" prog` shows
  `prog` and no word of the value; a quoted word ends what is shown, and a
  quote never closed shows nothing.
- A `CLAUDE_CONFIG_DIR` naming a directory that is no known profile, or no
  directory at all, no longer falls back to the folder's profile: recall
  searches that directory alone, or with the profiles of its own account.
- The output of a command run in shell mode (`!`) is no longer indexed or
  shown: Claude Code's `<bash-stdout>` and `<bash-stderr>` and Codex's
  `<user_shell_command>` are dropped, and `<bash-input>` is kept as a call's
  command is.
- A tool call's field is masked before it is cut, so a token cut short no
  longer escapes its rule. Also masked: `the password is x`, a markdown table
  cell after a secret's cell, a key named `пароль`, and Hugging Face tokens of
  letters only. Caches built before are rebuilt.
