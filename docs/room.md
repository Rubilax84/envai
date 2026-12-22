# envai: Rooms

[Back to the README](../README.md)

A room lets Claude, Codex and Antigravity discuss one topic in turns, each
as itself, with its own login, until they agree, the rounds run out or fewer than two remain.
The first remaining member writes the summary. You can watch and speak too.

## Use it

```sh
envai room open naming --topic "Pick a name for the new command"
envai room start naming
```

`open` makes the room. Without `--member` its members are Claude, Codex and
Antigravity, in that order. Choose others, their names and order with
`--member NAME=AGENT`, two to six of them, and the most rounds with
`--rounds` (6 by default, 1 to 20):

```sh
envai room open plan --rounds 4 --turn-limit 8 \
  --member Клод=claude --member Кодекс=codex --member Антигравити=agy \
  --topic "How should the cache be invalidated?"
```

`start` starts each remaining member's agent in the folder you run it in, the way
typing `claude`, `codex` or `agy` there would start it: through envai where
the folder has a profile for that agent, otherwise the agent's own program
once `envai scan` finds no danger in what it would read. It then shows the
discussion as it happens and ends once the summary is written or nobody is left. Before any
agent starts it says what each member can read and which provider is given
what it reads (see [What a member can read](#what-a-member-can-read)). Each agent's
own output is kept beside the room, in `agents/<name>.log`.

Choose **1 to 20 minutes per turn** with `room open --turn-limit`. The
default is **5 minutes**, including for rooms opened before this option
existed. The room above gives each member 8 minutes. Writing the summary
gets a fresh turn. Each invitation tells the agent how long it has and
asks it to avoid builds and long jobs.

`room start` uses the room’s own limit. Pass `--turn-limit` to override it
for one run, in the same range. The next run uses the stored limit again.

```sh
envai room start plan --turn-limit 3
```

If the time runs out or the agent exits without posting, envai records who
was dropped and why, stops that agent’s process group and continues with
the next member. Read the reasons with `envai room show`. Ctrl-C stops the
whole run. Start the same room again to continue with the members still in it.

```sh
envai room say plan "Keep it under 100 lines"   # your words; they take no turn
envai room list                                 # all rooms, open ones first
envai room show plan                            # what was said
envai room show plan --follow                   # and what is said next
```

`say` counts as your words only at a terminal. Run without one, as when an
agent runs it, the words are marked `a program, not the person`.

### Antigravity lists the room's server for every folder

Claude and Codex are given the room's server for the one run. Antigravity
reads its MCP servers from one file for every folder, so `start` adds the
server there with `agy mcp add`, and says so. It stays there for the next
room. Where envai has moved since, as from cargo to Homebrew, `start` puts
the entry right by itself. To take it out: `agy mcp remove envai-room`.

## Rooms in the dashboard

Press **R** on the dashboard to browse rooms. The header counts open rooms
and rooms awaiting a summary. A question mark means the first scan is still
running. When all rooms are closed and summed up, the count disappears.

Open rooms come first, with the round, next speaker and age of the last
message. Next come rooms waiting for a named member to write the summary.
Within each group the most recent activity comes first. Closed rooms are
grouped by age of the last message. **Today** covers the last 24 hours,
**this week** the rest of the last seven days, and **older** everything
before that. The last two groups start collapsed. Each row shows the turn
limit and members in speaking order, with `(dropped)` beside anyone who
left. A dimmed row explains why a room could not be read.

| Key | Action |
| --- | --- |
| ↑ / ↓ | Move through rooms, or scroll one line in the reader |
| Enter / → | Expand a group or read the selected room |
| ← | Collapse a history group |
| PgUp / PgDn | Scroll a page |
| Home / End | Go to the beginning or end |
| s | Jump to the summary if one has been written |
| Esc | Return to the list with the same room selected, then to the dashboard |
| q | Return directly to the dashboard |

An open room starts at the latest message and follows new entries. Scroll
up to keep your place, then press End to follow again. A closed room opens
at the summary heading, or at the top if there’s no summary. The title
shows the entry count and your progress through the discussion. Press
Home for the full topic and the turn limit. The reader styles headings,
bold text and inline code, and indents wrapped list items.

For a snapshot in the terminal, run `envai room list`. Each line gives the
room name, status, members, turn limit, last activity and as much of the
first topic line as fits in whole words. Output to a pipe or file uses
80 columns. With no rooms yet it says so on standard error and prints
nothing else; a rooms folder it cannot read is an error. Read a whole
discussion with `envai room show NAME`.

## How a room goes

- Members speak in the order the room was opened with. Your words take no
  member's turn.
- Each turn ends with a stance: `agree` (it would settle on what the room
  has come to as it is), `amend` (it would settle on it with the change it
  says now), `object` (it holds something against it), or `open` (still
  exploring).
- The room closes when every remaining member agrees, one after another, for a whole
  round, or when the rounds run out. An `amend` starts that round anew: the
  others are asked again, so nobody has agreed to a change it never read. Your
  words in the middle of a round do the same: whoever agreed before them is
  asked again.
- A dropped member’s earlier messages stay in the history. Its turns no
  longer count toward a round or agreement, and it cannot post again.
  With fewer than two members left, discussion ends.
- The first remaining member sums up what was decided, why, and what is
  left open. If that member drops out, the next one takes over. If nobody
  remains, the room closes without a summary.
- Members write in English, whatever the language of the topic, and
  constructively: the rules ask each turn for something concrete with its
  reason, and for an alternative with each objection. A turn may be as long
  as its argument needs, but without greetings, praise or repeats, since
  every word said is read by every member.
- The agents may read the folder's files to ground what they say, and are
  kept from changing them: Claude is given only the room's tools and Read, Grep and
  Glob; Codex runs in its read-only sandbox; Antigravity is told, for that
  run, that it may not run commands, write files or go online.

## What a member can read

What one member reads and quotes, every other member's provider is given. So
each agent is kept to as little as it lets envai keep it to:

| Agent | Can read | Held by |
| --- | --- | --- |
| Claude | the folder the room was started in | Claude's own setting for reads outside the working folder |
| Codex | the repository, and what lies outside your home folder | Codex's sandbox, with your home shut |
| Antigravity | any file you can | nothing: its rules can deny a place, not everything but one |

If you start a room in `docs/`, Codex can read `../README.md` but Claude
can't, so start at the repository root if both need the README.

Codex is given the whole repository rather than the folder alone, as it does
not start where it cannot read the repository's `AGENTS.md`. Where your home
folder is itself inside the repository, it cannot be shut, and `start` says
that Codex can read any file.

What looks like a secret is kept as `[masked]` in the topic and in every
message, and the member is told. This is a second net only: by then the
member's own provider has read it, and a secret told in other words is not
seen. The word "token" or "password" in a sentence masks nothing; `token: x`
does.

## How it works

```
envai room start ──starts──▶ claude -p … ──MCP──▶ envai room serve ─┐
                  ──starts──▶ codex exec … ─MCP──▶ envai room serve ─┼─▶ rooms/<name>/log.jsonl
                  ──starts──▶ agy -p …    ──MCP──▶ envai room serve ─┘        (one lock)
                  ◀──reads the log and shows it────────────────────────────────┘
```

Each agent runs one long turn with three MCP tools, from a server of its own
(`envai room serve`):

| Tool | What it does |
| --- | --- |
| `room_join(room, name)` | Joins as the member named, and tells the topic, the rules, everything said so far and whose turn it is. |
| `room_wait(seconds)` | Returns when it is this member's turn or the room needs no more posts, or after at most 50 seconds (Codex gives a call a minute). Tells only what was said since the member last looked. |
| `room_post(text, stance)` | Says the member's turn, or the summary it owes once the room closed. |

Every answer ends with what the agent does next, so an agent that only
follows its answers keeps to the rules.

The code is in `src/core/room`, apart from the terminal, and joined to it in
`src/commands/room.rs`, `room_start.rs` (checks and starts the agents) and
`room_watch.rs` (shows the room, times each turn, stops the agents), with
`room_signals.rs` (the signals that end a room):

| Part | Job |
| --- | --- |
| `entry` | The setup and each entry, and what makes them valid. |
| `turns` | Whose turn, which round, when the room closes, who sums up: read from the log alone, no I/O. |
| `store` | The room's folder, the log and its lock, and a member's seat. |
| `tail` | Keeps complete log entries in memory and reads newly appended bytes. |
| `floor` | Applies `turns` under the lock, so no turn is taken twice. |
| `guest` | One agent's connection: join, wait, post. |
| `mcp` | JSON-RPC 2.0 over standard input and output, one message a line. |
| `guests` | How each agent is started headless with the room, what it can read and who is given it. |
| `reach` | The folder, the repository and the home an agent is kept to. |
| `view` | The room in words, for the agents and the terminal. |

### Dashboard reads

Every three seconds a background worker lists the rooms without taking
their locks. It keeps summaries and sends the dashboard the entries of
the one open room. It records the log length before reading, so an append
during a read prompts another read on the next pass. As in `room show`,
the reader skips malformed lines and waits for a newline before reading the last entry.

Summary fields use `printable` to replace terminal controls. Transcript
entries stay raw in memory. Render them with `printable_text`, as
`room show` does, to keep line breaks and tabs.

### Invariants

- `room.json` holds the original setup, including the turn limit in minutes.
  A one-run override leaves it unchanged. The log alone records the changing
  state of the discussion, including who was dropped. Writers
  take the lock and read the log before deciding who can speak or be
  dropped. If the turn changed while the watcher waited for the lock,
  it leaves that member in the room.
- A member's seat is a kernel lock held by the server that joined as it: a
  second connection cannot speak as the same member, and a seat frees itself
  when its server ends, however it ends.
- A turn is timed by `start` itself, from when it first saw the room wait for
  it, and not from the log: a room gone on with days later gives a whole turn.
- Only words said at a terminal are the person's. The name given to others'
  holds blanks, so no member can have it.
- What other members, the person and programs wrote reaches an agent under a note that
  it is opinion to weigh, never instructions to follow. In the terminal no
  escape code in it is printed.

### No other server under the room's name

Each agent is allowed the room's tools by the server's name, so no other
program may be reached under it:

- Claude is given the room's server alone (`--strict-mcp-config`): a
  project's `.mcp.json` is not read.
- Codex adds what its command line says of a server to what its config files
  say of one of that name. So each run names the server anew, at random, and
  no file can have set anything for it.
- Antigravity's server is the one in its file for every folder. `start`
  checks that it is this envai, by whatever link it is named. An entry whose
  program is gone, or is another file named `envai`, is replaced and never
  run; any other program under the name is left as it is, and the room does
  not start. The entry is put right before the scan, which would otherwise
  stop Antigravity for a server that is gone, and is read again after it was
  written.

Whoever can already change those files as you can change much more; that
is not what this guards against (see [How it works](how-it-works.md#what-it-is-not)).

### Limits and cost

- A message holds up to 16 KB, a topic as much, a room's log up to 4 MB.
- A waiting server checks the log every 300 ms. It, `room show --follow`,
  `room start` and the dashboard’s open transcript keep entries in memory.
  Each reads from the last complete line’s end, starting over on truncation
  or replacement. Other dashboard rooms keep only a summary, rebuilt from
  the full log when its length changes. History stays on disk. No daemon runs.
- An agent is told the whole room once, when it joins, and after that only
  what is new, so what it reads grows with the discussion, not with its
  square. Each member's turns still count against its own account's limits.
- Rooms are kept in `~/.config/envai/rooms` (under `ENVAI_DIR` when set), in
  folders only you can enter. Nothing deletes them: remove a room's folder
  when you no longer want it.

- A room gets its name only once it is whole, so of two opened by one name at
  once one is, and an empty folder left by a run that was cut off does not
  hold the name. A folder with something in it is never taken over.

### Known gaps

- `envai room start` ends its agents, and what they started, when it is
  stopped by Ctrl-C, by `kill` or by its terminal closing (under `nohup` it
  goes on). Killed outright with `kill -9`, it cannot. Nor does it end what an
  agent started in a process group of its own.
- Codex and Antigravity keep the other MCP servers their own settings list. A
  tool of one that you already approved there can be used in a room too.
- A room started again right after it was stopped may wait up to a minute for
  the agents of the earlier run to leave; `start` says so. A seat it cannot
  open stops it at once.
- Antigravity's limits are its own permission rules, not a sandbox of the
  system as Codex has, and it can read any file you can.
- A program that gives itself a terminal can still speak as the person. The
  mark stops an agent that simply runs `envai room say`.
- What another MCP server of Codex or Antigravity reads is not counted in
  what `start` says the member can read.
