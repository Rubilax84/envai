# Releasing envai

A release is an annotated tag `vX.Y.Z` whose text is the release note.
GitLab CI builds the Linux binaries from the tag and publishes the GitLab
release; the macOS binary is built on a Mac (it links Core ML) and uploaded by hand; crates.io and the Homebrew formula follow by hand, once CI is
green.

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

Commit as `chore: X.Y.Z` and push `main`.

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
into a shell line as it stood, and the backticks of a note ran. CI now
passes the note through a file, but the rule stays, since a note is read
by more than one tool.

```bash
git tag -a vX.Y.Z -F note.txt
git push origin vX.Y.Z
```

Tags `v*` are protected: only a maintainer can push one. CI then runs
`check`, `build` (cargo-zigbuild: a static musl binary for Linux on each of x86-64 and ARM64),
`upload` (refuses a tag that differs from `Cargo.toml`'s version, checks
the SHA-256) and `publish`, which makes the GitLab release with
`envai-macos`, `envai-linux-x64` and `envai-linux-arm64`, each with its
`.sha256`, and a link to each `.sha256.asc` that `scripts/sign-release.sh`
uploads later. Wait until the pipeline is green.

The macOS binary links Core ML and Metal from the macOS SDK, which GitLab's
Linux runner does not have, so it is built on a Mac from the tagged commit
(both kinds of Mac in one file) and uploaded to the same package, where the
release's envai-macos link points:

```bash
scripts/build-release.sh
scripts/publish-macos.sh vX.Y.Z
```

`publish-macos.sh` runs clippy and the whole suite on the Mac first and uploads
nothing unless both pass. It wants the tag checked out with nothing changed.
It refuses a program in `target/dist` of any other version.

Then, at once, the signatures. `envai upgrade` refuses a release it expects
signed until they are there (see "The signing key" below):

```bash
ENVAI_SIGNING_KEY=<fingerprint> scripts/sign-release.sh vX.Y.Z
```

It downloads each published program and its `.sha256` and checks one against
the other. The Mac one must also be the one in `target/dist`, and the Linux
ones those that the tag's own `build` job kept in GitLab
(`scripts/ci-built.sh`): every developer of the project can upload to the
package registry, none can change what a protected tag built. GitLab keeps
them for a week, so sign within it. When all three hold, it signs each
`.sha256` with the release key and uploads the signature beside it as
`.sha256.asc`, where the release's links already point.

What the signature on a Linux program does not say: that GitLab's runner
itself built it honestly. Nobody rebuilds it elsewhere to compare.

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
with gpg where gpg is installed; `tests/installer.rs` fails if the two copies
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

From then on every release runs `scripts/sign-release.sh` (step 4). A lost
or exposed key is replaced only by a release, signed by the old key while
it is still trusted, that pins the new one.

## 5. crates.io

Publish `envai-embed` before `envai` (whenever `envai-embed`'s version changed),
since `envai` depends on it by version on macOS:

```bash
cargo publish -p envai-embed --dry-run
cargo publish -p envai-embed
cargo publish -p envai --dry-run
cargo publish -p envai
```

Only after CI is green: a version on crates.io can be yanked but never
replaced.

It refuses a tree with changes nobody committed, so publish from the
tagged commit, before the formula or anything else is written.

## 6. Homebrew

The formula takes the SHA-256 that CI published beside the binary:

```bash
curl -fsSL https://gitlab.com/dryaglin.andrei/envai/-/releases/vX.Y.Z/downloads/envai-macos.sha256
scripts/formula.sh X.Y.Z <sha256> >Formula/envai.rb
```

Commit as `chore: the Homebrew formula of X.Y.Z` and push. GitHub's mirror,
which is the tap, follows within a minute.

## 7. Check it from outside

- The GitLab release page lists both files.
- `cargo search envai` shows the new version.
- `envai upgrade` on a Mac with the previous version moves to it, and so
  does `brew upgrade envai`.
- Each `envai-*.sha256.asc` is on the release page, and
  `gpg --verify envai-macos.sha256.asc envai-macos.sha256` holds.

## Traps

- CI minutes are a shared monthly pool: push `main` once with everything
  in it rather than commit by commit.
- Nothing personal goes into a commit, a tag or a note: no local paths, no
  private addresses. Commits use the GitLab noreply address.
