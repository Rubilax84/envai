# envai: Working in a copy

[Back to the README](../README.md)

`envai copy` starts an agent in a copy of your project. Your files stay as
they are until you have looked at what it changed and taken it. Use it for a
task, a dependency or a set of instructions you do not trust with the project
itself.

## Use it

```sh
envai copy start                            # Claude, in a copy of this project
envai copy start --agent codex -- exec "Update the parser"
```

When the agent ends, envai says how many files changed and what you can do:

```sh
envai copy diff               # every change not taken yet, as a list and as text
envai copy take               # into your project; asks first
envai copy take --only src    # these files or folders alone
envai copy open               # go on in the same copy
envai copy drop               # the copy goes to the Trash
envai copy list               # every copy, its project and its agent
```

With one copy of the project no name is needed. With several, name it:
`envai copy diff app-2`. A copy whose record envai cannot read is listed with
the reason, and the others go on working.

A `start` stopped before the copy was whole (Ctrl-C, a closed terminal) leaves
a part of it behind. The next `start`, of any project, removes it and says so.
A folder among the copies that envai did not mark as its own is never removed:
`start` and `list` name it.

### What is in the copy

The repository's commits on the branch you are on, and its files as they are
now, your uncommitted changes among them. Not in it:

- files git ignores, such as `.env` and `node_modules`, so a copy may need an
  install of its own;
- repositories inside the project and submodules, which `start` names;
- a remote: nothing can be pushed from the copy until somebody adds one.

Only a git repository can be copied, and not one that holds your home folder.

### Taking the changes

`take` is for a person at a terminal. It has no `--yes`, so an agent that runs
it changes nothing. It lists every change, and marks files that run by
themselves (`package.json`, a `Makefile`, CI) and those an agent or an editor
starts from (`CLAUDE.md`, `.mcp.json`, `.vscode`). If the copy is not as you
last saw it in full with `envai copy diff`, it says so.

A file is taken only where your project still holds what the copy was made
from. If any of the chosen changes cannot be taken, none is: name the others
with `--only`. These cannot:

- a file you changed too since the copy was made;
- a link that leads out of the project or into `.git`, or that goes through
  another link: where that one leads can change later;
- a repository made inside the copy. New files git ignores are not taken
  either; both are named.

Nothing is committed. Look at it with `git diff`, as at any other change.

## What keeps the agent in

| Agent | What holds |
| --- | --- |
| Claude | Its file tools and its commands change files only in the copy and do not read your project: Claude Code's own limits and its sandbox, which must be there for it to start |
| Codex | Its commands and edits change files only in the copy and temporary folders, and do not read your project: Codex's own sandbox. The rest of the disk it can read. What you approve outside the sandbox is not held |
| Antigravity | It starts in the copy with its own `--sandbox`, and that is all: its file tools can still reach your project by its path |

`start` says the same in a line. Not held for any of them: MCP servers and
hooks, which run outside the sandboxes, and the network. Settings of the
project or the profile that open more to Claude are named before it starts.
Arguments that would loosen the above, such as `--add-dir`, are refused, and
so are those that have Codex work elsewhere: `--remote`, `--cloud` and
`--worktree`.

A login kept in the project's own `.envai` does not start in a copy: name
another with `--profile`. In a [strict](settings.md) folder only its own
Claude may be started in a copy, and all that strict asks for is asked there
too.

Look at a copy with `envai copy diff`, not with `git` in its folder: the
`.git` there is the agent's to change, and its settings can name programs that
git runs.

## How it is built

- `core/copies/mod.rs`: making, finding and dropping copies. The copy is a
  clone through git's own transport, never a worktree, whose `.git` would be
  the project's. Files are copied from the working tree by git's list.
- `core/copies/record.rs`: what envai remembers of a copy, in `about.json`. A
  change of it, a `take` and a `drop` hold one lock for all copies, taken after
  the person's answer, and read the record again under it. A copy has an `id`,
  so a command that began before the copy was dropped leaves a new one of the
  same name alone; a `take` is refused where another came between.
- `core/copies/making.rs`: the name of a new copy, and what a stopped `start`
  left. While a copy is made, `.making-<name>` beside its record is held
  locked, by envai and by the git that writes the clone; the system frees it
  however they end. Only a copy with that file free and no record is removed,
  under the lock for all copies, so no name is taken meanwhile.
- `core/copies/base.rs`: what the copy held, in a bare git store of envai's
  own. No question is put to the copy's `.git`; attributes, filters, hooks and
  the person's git settings take no part. Every file is read again each time:
  a kept index would believe times an agent can set.
- `core/copies/take.rs` and `place.rs`: which change can be taken, looked at
  once for the list, again right before each write, and once more when the new
  file lies ready beside its place; no path is followed through a link.
- `core/staged.rs`: a file made whole beside its place and put there in one
  step. Where nothing was, it takes the place of nothing.
- `core/copies/holds.rs`: one `Keeper` per agent, with its arguments, those it
  refuses and what a person is told.
- `core/copies/marks.rs`: which files get a mark.

The copies are in `~/.local/share/envai/copies`, what envai knows of each in
`~/.config/envai/copies`, where a confined agent does not reach. With
`ENVAI_DIR` set, both are under it.

A copy costs the project's files once more (on a Mac's disk the bytes are
shared until one side changes) and its commits. `start`, `diff`, `take`, and
the question `drop` asks, read every listed file once. Nothing runs in the
background.

Known gaps: Antigravity is not held; a take that fails half way says which
files it took and does not undo them; a file you save in the very instant the
new one takes its place, or the old one is taken away, is lost, as no system
offers a replace that looks first.
