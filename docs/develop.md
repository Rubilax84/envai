# envai: Develop

[Back to the README](../README.md)

## Try it without touching your setup

`ENVAI_DIR=/tmp/try envai init ~/some/folder` keeps the list,
the download cache and the working copies in `/tmp/try`.

The home folder stays yours, and some things in it there is one of on a
computer. Each belongs to the list of profiles it was made for, and another
list leaves it as it is:

| What | With `ENVAI_DIR` set |
| --- | --- |
| the `gh` script in `~/.local/bin` | never changed or removed where your usual list made it; made for the moved list only where the place is free and one of its profiles names a gh folder |
| the watch | `envai init` does not turn it on; `envai watch on` does, unless it is another list's; `envai watch off` leaves another list's |
| an editor's setting | `envai ide` changes only one that names no program yet, and `--undo` only its own |

What you ask for by name is still done where it is: `envai config`, `envai
codeglance on` or `envai login` on a profile in your home folder, such as
`~/.claude-work`, change that profile. For a trial that cannot reach your home
folder, set `HOME` to another folder too, or use a container.

## Develop

```
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

GitLab runs the same on Linux for every merge request and push to `main`; on a
Mac only where the project has a runner for it. It builds each commit of `main`
for Linux on x86-64 and ARM64 with `scripts/build-release.sh`. The program for
both kinds of Mac links Core ML, so it is built on a Mac with the same script.
`scripts/release.sh` puts a version out from there in one go, once GitLab and
the Mac have both passed it: see [RELEASING.md](../RELEASING.md).

Cargo keeps every earlier build of envai and of its test programs in
`target`, which grows to tens of gigabytes. `cargo clean -p envai` removes them
and leaves what envai depends on built, so only envai itself is compiled again.

`src/core` knows nothing of the terminal, `src/ui` draws and decides nothing,
`src/commands` joins them. What is particular to Claude Code is in
`src/core/claude.rs`, to Codex in `src/core/codex.rs`, to Antigravity in
`src/core/antigravity.rs`; the agents envai only starts are told at work by
`src/core/outside_live.rs`, from what each says of itself in `Outside::watched`; another
assistant is another such file behind the traits of `src/core/agent.rs`. What
envai does with one it only starts, it asks of the `Outside` trait, and of
`SignsIn` where envai may sign its profiles in and out. Where
Claude comes from, whether a binary is genuine and whether a login exists are
traits (`ReleaseSource`, `SignatureCheck`, `Logins`, `Processes`), so the tests
download nothing and ask no Keychain. What a command can send out of
Claude's real sandbox is asked by `cargo test --test egress -- --ignored`: it
needs a Claude signed in and the network, and no gate runs it. A new `doctor` check is one function in the list.
On a Mac, `tests/dashboard/actions.rs` drives the dashboard itself in a terminal
of its own through `/usr/bin/expect`, with fake installers and agents in a home
of its own; elsewhere those tests are left out.

`scripts/smoke-mac.sh` tries on the Mac it runs on what the tests cannot say of
another processor: `envai run` starts an agent, a stub, and `envai memory` ranks
by meaning with the model. It works in a home of its own and prints the
processor, the version of macOS and whether Rosetta translated the program.
`scripts/smoke-mac.sh <envai> x86_64` runs the Intel half of the program on
Apple silicon, where Rosetta is installed; that is not a run on an Intel Mac.

Each folder of `tests` with a `main.rs` is one test program of many files, since
each program carries the whole crate and is linked again after every change. A
new test is a file in the folder of its subject: `cargo test --test recall
session::` runs one file. A test that changes its own process (its signals, its
environment, its folder) or measures it is a program of its own, in `tests`.

`tests/goldens` holds every screen of the dashboard to the pictures in
`tests/fixtures/screens`, cell for cell: the text, both colours and the
modifiers, in 24-bit colour, in 256 and in none. A change that means to leave
the look alone leaves the pictures alone. One that means to change it renews
them, and the diff shows what it changed:
`ENVAI_RENEW_GOLDENS=1 cargo test --test goldens`. How the look is kept apart
from the rest, and how a skin is added, is in [Skins](skins.md#how-it-is-built).
