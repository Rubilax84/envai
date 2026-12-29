# Releasing envai

A release is an annotated tag `vX.Y.Z` whose text is the release note.
`scripts/release.sh` makes it from a Mac, in one command: GitLab CI checks the
commit on `main` and builds the Linux programs, the Mac checks it too and
builds its own (it links Core ML), and when both have passed the script tags,
uploads, signs and publishes. By hand are only the version, the note and the
live check.

```bash
git push origin main                  # the commit "chore: X.Y.Z"; CI starts
scripts/release.sh X.Y.Z note.txt --rehearse       # optional: publishes nothing
scripts/release.sh X.Y.Z note.txt --live-checked "$(git rev-parse HEAD)"
```

Do the live check (section 3) while CI runs: the rehearsal beside it builds and
tests on the Mac, and the release then takes both results as they are.

## 1. The tree is green

```bash
cargo fmt --check
cargo clippy --all-targets
cargo test
cargo audit
```

`cargo audit` tells of known holes in the dependencies, and CI runs it too. One
that does not reach envai goes into `.cargo/audit.toml` with the reason; any
other is mended before the release.

Linux CI runs the tests and checks all targets with the minimum Rust
version (1.89.0). To include the macOS suite on that version, set the GitLab
project variable `MACOS_RUNNER_TAG` to a Mac runner tag, such as
`saas-macos-medium-m1` on eligible GitLab.com projects. A self-managed
Mac needs Xcode and rustup or Homebrew. When enabled, the macOS job must
pass before upload. Without a runner tag, run the Mac tests locally.

Run the recall grouping benchmark from the repository root.

```bash
mkdir -p target
rustc --edition 2024 -O -D warnings ci/recall_bench.rs -o target/recall-bench
target/recall-bench
```

Compare medians on the same machine. CI checks result order, hidden hit
counts and a bound on key comparisons so a return to quadratic grouping
fails even when runner timing varies.

## 2. The version

- `Cargo.toml`: `version`, then `cargo build` so that `Cargo.lock` follows.
- `README.md`: the `ENVAI_VERSION=` example of the installer.
- `scripts/formula.sh`: the version in its examples.
- For each changed command, check its CLI help, README, docs/ and skills/ for outdated behavior, examples and defaults.

Where the agents envai keeps changed, the one-line description changes in
`Cargo.toml` (`envai --help` shows it too), `scripts/formula.sh` and the GitLab and GitHub project
descriptions too.

Commit as `chore: X.Y.Z` and push `main`. Push nothing more until the release
is out: a later push stops the checks of this one, and the script says so.

## 3. The live check

Nothing is tagged before the release was used the way people use it.
Green tests are not enough: they run envai as the tests set it up, not
against the agents, the profiles and the terminal of a real Mac.

```bash
cargo build --release --locked
```

Not `cargo install`: it leaves a second envai on the Mac, before Homebrew's
in the PATH, which no upgrade of the first one brings along. Then, with
`target/release/envai`:

- `envai list` and the dashboard (`envai`) show every profile as it is.
- `envai doctor <profile>` on a profile of each agent: no finding that the
  release should have fixed.
- `envai codeglance` lists who has it, when codeglance is installed.
- Every feature the release brings, used by hand: the key, the command or
  the screen, on a real profile.
- A room with Antigravity leaves this build in its MCP servers, and the scan
  stops Antigravity started in a folder that holds the build, `agy mcp`
  commands included. Afterwards take the `envai-room` entry out of
  `~/.gemini/config/mcp_config.json` by hand, then check that
  `grep -c target/ ~/.gemini/config/mcp_config.json` says 0 and that `agy mcp
  list` runs. The next room adds the installed envai.
- A release that changes what envai does on Linux is also used there: the
  static build (`target-linux/dist`, made the way `build` makes it) run as
  a plain user in a fresh Ubuntu container.
- A release that changes what envai writes for codeglance also passes
  codeglance's own live check (its `scripts/live-check.sh`).

What could not be tried live is said in the release's review before the
tag, never left out.

## 4. The note and the tag

Write the note in a file: a sentence on what the release is, then a list.
**No backticks and no dollar signs in it.** GitLab once put a tag's text
into a shell line as it stood, and the backticks of a note ran. Now no shell
line sees its words, but the rule stays, since a note is read by more than one
tool. Keep the file outside the checkout, which has to be clean.

`scripts/release.sh` then does the rest, each step a script of its own in
`scripts/release`:

| Step | What it does |
| --- | --- |
| `ready.sh` | refuses a changed or unpushed tree, a version that is not the same everywhere, a changed `envai-embed` with its old version, a bad note, a `main` or `v*` that others than maintainers may push, a missing login or key |
| `main-green.sh` | waits for CI of this very commit on `main` |
| `mac.sh` | at the same time: `cargo audit`, clippy, the tests and the build on this Mac |
| `ci-built.sh` | takes the Linux programs from the `build` job of that pipeline |
| `tag.sh` | tags the commit with the note and pushes the tag |
| `upload.sh` | uploads the programs and checksums and reads each back; the signatures after the next step |
| `sign.sh` | signs each checksum, if GitLab holds the very files of this Mac |
| `gitlab-release.sh` | makes the release page with a link to each file |
| `public.sh` | downloads all nine files as anyone does and compares them |
| `crates.sh` | publishes to crates.io what is not there yet, `envai-embed` first |
| `homebrew.sh` | writes the formula, pushes it to `main` and waits for GitHub's mirror, which is the tap |

Last, `envai upgrade` brings this Mac to the version. `git pull` afterwards
brings the formula's commit.

- **It broke off?** Run the same command again. Each step looks at what is there
  already: what is ours is left, what is missing is made, and anything else
  under the same name stops it. A step is not made twice.
- **The order is for safety.** Nothing is tagged before everything is checked
  and built. People see the release once it is whole and signed. crates.io comes
  after the page was read back, since a version there can be yanked but never
  replaced.
- **What was built is kept** in `~/.local/state/envai-releases/X.Y.Z-<commit>`
  (`ENVAI_RELEASES` names another folder). Keep it until the release is out: a
  second build may differ, and would not be taken for the first.
- **The load of the Mac:** the command in `ENVAI_HEAVY`, such as `nice`, is put
  before the part that builds and tests.

The tag starts no pipeline: it names a commit that `main` has checked. Only
maintainers can push `main` and `v*`, so what the job of `main` built is as good
as what a job of the tag would. The package registry is different: every
developer of the project can upload to it. So nothing is signed, and nothing
goes into the formula, on the word of the registry.

What the signature on a Linux program does not say: that GitLab's runner
itself built it honestly. Nobody rebuilds it elsewhere to compare. GitLab keeps
the build for a week, so release within it.

## The signing key

`envai upgrade` believes a downloaded program by its checksum, and the
checksum by the maintainer's signature over its file: a checksum fetched
from the same place as the program says only that the download is whole.
The public key is kept in envai itself (`keys/envai-release.asc`), pinned by
its fingerprint `4ACE37AD7E65A92DEF66A2EA8D88C0463A57C9A9` in
`src/core/release_key.rs`, as Anthropic's is for Claude Code. Every release
from 0.17.0 on must be signed (`FIRST_SIGNED` in `src/core/own_signing.rs`);
older ones are left to their checksum. `tests/fixtures/own-signing` holds a
file `gpg` signed with the key, so the tests prove a `gpg` signature passes
envai's check.

`install.sh` carries the same key and fingerprint, and checks the signature
with gpg where gpg is installed; `tests/programs/installer.rs` fails if the two copies
of the key differ. A new key goes into both.

How the key was made, once, on the maintainer's Mac (the secret key never goes
into the repository, CI or a project variable):

1. `brew install gnupg`.
2. `gpg --quick-generate-key "envai release signing" ed25519 sign never`,
   with a passphrase. The primary key itself signs (no signing subkey):
   envai checks the signature against the primary key.
3. Keep a copy of the secret key off this Mac, in a password manager or on
   an offline drive: `gpg --armor --export-secret-keys <fingerprint>`.
   Without it no later release can be signed, and every envai that pins
   the key refuses releases signed by any other.
4. `gpg --armor --export <fingerprint> >keys/envai-release.asc`.
5. In `src/core/own_signing.rs`, `envai()` returns
   `Some(Self { key: ReleaseKey::pinned(include_str!("../../keys/envai-release.asc").into(), "<FINGERPRINT>".into()), first: "X.Y.Z".parse().expect("a version") })`,
   where `X.Y.Z` is the release that first ships the key: it and every
   later one are signed. Commit both with that release.

From then on every release is signed by `scripts/release/sign.sh`. A lost
or exposed key is replaced only by a release, signed by the old key while
it is still trusted, that pins the new one.

## 5. Check it from outside

The script has read back the release page and upgraded this Mac. Left to look
at: the note on the release page, and `brew upgrade envai` on another Mac.

## Traps

- The runner takes one job at a time: push `main` once with everything
  in it rather than commit by commit.
- Nothing personal goes into a commit, a tag or a note: no local paths, no
  private addresses. Commits use the GitLab noreply address.
