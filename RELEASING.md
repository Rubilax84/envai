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
```

Judge `cargo test` by its exit status. CI runs on Linux, where `/tmp` is a
real folder and not a link: a test that leans on macOS paths passes here
and fails there.

## 2. The version

- `Cargo.toml`: `version`, then `cargo build` so that `Cargo.lock` follows.
- `README.md`: the `ENVAI_VERSION=` example of the installer.
- `scripts/formula.sh`: the version in its examples.

Where the agents envai keeps changed, the one-line description changes in
`Cargo.toml`, `scripts/formula.sh` and the GitLab and GitHub project
descriptions too.

Commit as `chore: X.Y.Z` and push `main`.

## 3. The live check

Nothing is tagged before the release was used the way people use it.
Green tests are not enough: they run envai as the tests set it up, not
against the agents, the profiles and the terminal of a real Mac.

```bash
cargo install --path . --locked
```

Then, with that binary:

- `envai list` and the dashboard (`envai`) show every profile as it is.
- `envai doctor <profile>` on a profile of each agent: no finding that the
  release should have fixed.
- `envai codeglance` lists who has it, when codeglance is installed.
- Every feature the release brings, used by hand: the key, the command or
  the screen, on a real profile.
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
`.sha256`. Wait until the pipeline is green.

The macOS binary links Core ML and Metal from the macOS SDK, which GitLab's
Linux runner does not have, so it is built on a Mac from the tagged commit
(both kinds of Mac in one file) and uploaded to the same package, where the
release's envai-macos link points:

```bash
scripts/build-release.sh
scripts/publish-macos.sh vX.Y.Z
```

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

Commit as `chore: the Homebrew formula of X.Y.Z` and push.

## 7. Check it from outside

- The GitLab release page lists both files.
- `cargo search envai` shows the new version.
- `envai upgrade` on a Mac with the previous version moves to it, and so
  does `brew upgrade envai`.

## Traps

- CI minutes are a shared monthly pool: push `main` once with everything
  in it rather than commit by commit.
- Nothing personal goes into a commit, a tag or a note: no local paths, no
  private addresses. Commits use the GitLab noreply address.
