# Working with several agents

## Set up a project

Run `envai init` in a project folder. Pick **Private Claude login** to use
the current settings or defaults. Pick **Customize Claude** to choose a base
folder, version and file access. To reuse a login, select an existing profile
from the list. The agent name appears beside it. Review the folder and profile
before confirming. Declining leaves the setup unchanged.

```sh
envai init --preview
envai init --profile codex-work --preview
envai init --profile codex-work --yes
```

Replace `codex-work` with a name from `envai ls`. Reuse follows the same
folder rules as `envai use`. It changes the mapping for that agent only.
A private Claude login belongs to its own folder. For a new Codex login,
use `envai add team --agent codex` first. Antigravity has one local login.
Without an interactive terminal, the default remains a private Claude setup.

## Read a discussion

Press **R** on the dashboard to [browse rooms](room.md#rooms-in-the-dashboard).
Select a room with ↑ or ↓ and press Enter. Press **s** for the summary,
End to follow new messages or Esc to return to the list. For a snapshot
of all rooms, run `envai room list`.

For the outcome alone, run `envai room decision NAME`. If you learn something
new that matters to it, [reopen the room](room.md#come-back-to-a-decision)
with `envai room reopen NAME --fact "..."`.

## Compare usage

Press **L** on the dashboard, scroll with the arrow keys or j/k, and press
Esc or `q` to return. A limit used faster than its time passes says "faster than
the clock". The dashboard collects usage in the background once a
minute, and again as soon as a window it shows has reset; a Codex home
whose newest rollout is unchanged (same file, size and write time) is not
read again for up to ten minutes, or until a window it showed resets, and
Antigravity is asked at most every five minutes.
For a snapshot or machine-readable data, run the following commands.

```sh
envai limits
envai limits --agent codex --json
```

Each row describes a local profile. Profiles can share an account, so adding
the rows together can double-count usage. Claude's own
usage is asked of each profile's own Claude Code (see
[Claude limits](commands.md#claude-limits)), and Antigravity's of `agy` (see
[Antigravity limits](commands.md#antigravity-limits)); everything else is read
locally.

| Source in JSON | Meaning |
| --- | --- |
| `server` | Claude's shares as Anthropic counts them (`reported`, whole percent), resets in Unix seconds, the numbers `/usage` shows, and when they were told (`observed`, in Unix seconds). |
| `estimated` | Claude tokens counted locally over five hours and a week, where Claude Code could not tell. The agent can also report a refusal or reset. |
| `reported` | Percentages the agent itself told, with their UTC observation time: Codex's from a local token-count event, Antigravity's from `agy usage`, where `group` names the models a window holds for. Reset timestamps in JSON are Unix seconds. |
| `activity` | Recent session files for Antigravity or Codex when quota data is missing. A file count does not measure remaining allowance. |
| `unavailable` | No local data source found. |

Codex checks up to 16 recently modified rollouts among the newest 500 files,
reading up to 512 KB from each tail. Snapshots older than a week and windows
whose resets have passed are omitted. Activity counts cover seven days in
the most recent 500 candidate files. Resumed older sessions may be missed.

## Find a past decision

```sh
envai memory
envai memory sqlite --since 2w
envai memory "storage migration" --related --json
envai memory --agent claude --sessions 80 --limit 20
```

Memory derives candidate decisions, agreements and reasons from user and
assistant messages each time it runs. It uses recall's account and project
scope, including the same rules for `--everywhere`. It looks at the newest
40 eligible transcripts by default, skips tool calls and fenced code, and
keeps up to 500 characters per candidate after masking. It recognises
common phrases in English, Russian and Ukrainian. Implicit choices can be
missed and a suggestion may look like a decision. Check the speaker, time
and original message with `envai recall --show 'SESSION#NUMBER'`.

Without a query the newest distinct statements appear first. A query uses
matching words. On macOS the installed recall model can reorder up to 100
candidates by meaning. With `--related`, that pool can include recent
statements with no shared words. If the model is absent or fails, results
fall back to keyword matches. JSON reports the ranking method and counts of
unreadable and skipped transcripts. No second archive of messages is kept.

## Check for overlapping work

```sh
envai conflicts
envai conflicts src/core/agent.rs
envai conflicts src/commands --json
```

With Codeglance installed, the first command finds files claimed by multiple
owners. Supplying paths checks your planned edits against even a single
owner. Paths are read from the folder you type them in, links are followed,
and they are matched against claims from the repository root by whole path
components (`src/a` does not match `src/ab.rs`). A path outside the
repository matches nothing, and the repository root itself (`.` from the
top) names every claim, on purpose. Symbol claims count at file level.

A claim of your own session (the one `CLAUDE_CODE_SESSION_ID` names for Claude, `CODEX_THREAD_ID` for
Codex; run from another agent's shell both count; the
board shows the first eight characters of a session id) is not an overlap:
it is listed as "Claimed by this session", with no worktree advice. Any
other claim on a path you asked about is an overlap. `envai handoff` does the
same for the session it hands on, so that session's own claims on the files
it changed are left out. The dashboard board (**t**) highlights shared files.
The board is advisory. It is cut by Codeglance when too long, and then
`conflicts` says it may be missing claims (`"partial": true`); a note that
merely holds an ellipsis is not a cut. Commas, special characters and changes
to Codeglance's display format can make matches ambiguous. Unclaimed edits
are invisible.

For independent work envai suggests a Git worktree beside the repository
(`../<repository>-parallel`). It never creates one automatically. A detached
worktree starts at HEAD without uncommitted edits. Choose a free destination
and create a branch there before committing.

## Adding an agent adapter

1. Add a stable kind to `AgentKind` and its `ALL` list. Keep existing names
   readable in saved registries.
2. Implement the existing agent traits and register the adapter in
   `src/core/adapters.rs`. Declare supported login, launch and approval
   capabilities, the transcript format and a local usage reader.
3. Define the format reader, masking and account scope before enabling
   transcript discovery. When no counters are available, return
   `Usage::Unavailable`.
4. Test profile discovery, command parsing, scope isolation and dashboard
   rendering. Adapters are compiled into envai. A new format or account
   model still requires explicit integration and tests.
