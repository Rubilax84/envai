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

## Compare usage

Press **L** on the dashboard, scroll with the arrow keys or j/k, and press
Esc to return. The dashboard collects usage in the background once a minute.
For a snapshot or machine-readable data, run the following commands.

```sh
envai limits
envai limits --agent codex --json
```

Each row describes a local profile. Profiles can share an account, so adding
the rows together can double-count usage. No provider requests are made.

| Source in JSON | Meaning |
| --- | --- |
| `estimated` | Claude tokens counted locally over five hours and a week. The agent can also report a refusal or reset. |
| `reported` | Codex percentages from a local token-count event with its UTC observation time. Reset timestamps in JSON are Unix seconds. |
| `activity` | Recent session files for Antigravity or Codex when quota data is missing. A file count does not measure remaining allowance. |
| `unavailable` | No local data source found. |

Codex checks up to 16 recently modified rollouts among the newest 500 files,
reading up to 512 KiB from each tail. Snapshots older than a week and windows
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
owners. Supplying repository-relative paths checks your planned edits against
even a single owner. Symbol claims count at file level. The dashboard board
(**t**) highlights shared files, and handoff checks claims against changed
files. A claim can belong to your own session. The board is advisory and its
text can be truncated. Commas, special characters and changes to Codeglance's
display format can make matches ambiguous. Unclaimed edits are invisible.

For independent work envai suggests a Git worktree. It never creates one
automatically. A detached worktree starts at HEAD without uncommitted edits.
Choose a free destination and create a branch there before committing.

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
