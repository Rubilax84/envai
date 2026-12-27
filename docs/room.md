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

Where the scan finds something that needs a look, `start` says it once for
all agents, and again only when it changes (see
[scan.md](scan.md#danger-and-caution)). A danger stops the start every time.

If the time runs out or the agent exits without posting, envai records who
was dropped and why, stops that agent’s process group and continues with
the next member. Read the reasons with `envai room show`. Ctrl-C stops the
whole run. Start the same room again to continue with the members still in it.

A member whose usage limit is spent is not called. `start` looks at the
limits first, says who is left out and until when, and the others go on
without that member, which is dropped from this room. If fewer than two
could discuss, or nobody could write the summary, `start` stops, drops
nobody and lists the reset times. Start the room again after a reset. A
member whose limit envai cannot tell is called.

```sh
envai room say plan "Keep it under 100 lines"   # your words; they take no turn
envai room list                                 # all rooms, open ones first
envai room show plan                            # what was said
envai room show plan --follow                   # and what is said next
envai room decision plan                        # what was decided, and how
```

Every line that somebody wrote (a message, the topic, a summary) begins with
`>`. The lines without it are envai's: who spoke, whose turn it is. So what
looks like the heading of an entry after a `>` is a part of the message it
stands in. Long lines are wrapped at the terminal's width, each row with its
mark; output to a pipe or file keeps them whole.

`say` counts as your words only at a terminal. Run without one, as when an
agent runs it, the words are marked `a program, not the person`.

### Come back to a decision

When something new turns up after a room has finished, reopen it with that fact:

```sh
envai room reopen naming --fact "The name is taken on crates.io"
envai room start naming.2
envai room decision naming
```

`reopen` makes a new room, a review, with the members, rounds and turn limit
of the last one. The reviews of `naming` are `naming.2`, `naming.3` and so
on. Earlier rooms stay as they are. Name the first room or any review of it:
the newest one is reopened, and it has to be finished.

A review needs a fact, not just a different opinion. Its members are told to
check the fact first and to change only what it affects. An agent that runs
`reopen` for you has to add your request with `--asked`. Without a terminal
the command refuses to go on without it.

In the dashboard, press **o** on a finished room and type the fact. It opens
the same review and starts no agent.

The summary of a review restates the whole decision, so you never have to
piece it together. `decision` prints the newest one, whichever room of the
chain you name, and says when a later review is still open or ended without
one. If one member is left in a review, it checks the fact and writes the
corrected decision alone. `decision` then says that the others did not agree
to it.

`room show` ends with the review of the room, if there is one. `room list`
and the dashboard name it beside the status.

If you delete the first room but keep its reviews, `open` does not take the
name again: the old reviews would pass for the new room's. Choose another
name or move their folders away.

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
before that. **Older** starts collapsed. Each row shows the turn
limit and members in speaking order, with `(dropped)` beside anyone who
left. A dimmed row explains why a room could not be read.

A room that is not over but where nothing moved for a day is "left unfinished":
its agents ended with their terminal, and nobody is there to close it. It stands
among the closed ones by its age and is not counted as open. A message, or
`envai room start` in it, makes it open again.

A finished room says on a second line what it decided: the first line of its
summary that is not a heading. A line that ends with a colon, or is all in bold
or in capitals and ends no sentence, counts as a heading too. On a low screen
that line takes the place of the status, the turn limit and the members.

A room and its reviews stand together, where the newest of them belongs. The
earlier ones follow under it, newest first, one quiet line each. A room that
cannot be read stands with the other unreadable ones, and the rest of its
chain stays together. The number beside a collapsed group counts every room
in it.

| Key | Action |
| --- | --- |
| ↑ / ↓ | Move through rooms, or scroll one line in the reader |
| Enter / → | Expand a group or read the selected room |
| ← | Collapse a history group |
| PgUp / PgDn | Scroll a page |
| Home / End | Go to the beginning or end |
| s | Jump to the summary if one has been written |
| d | Show the decision that holds for the room and its reviews, as `envai room decision` prints it. Esc goes back |
| o | Reopen the room: type what is new and press Enter. The list selects the review, and a note says how to start its agents |
| Esc | Return to the list with the same room selected, then to the dashboard |
| q | Return directly to the dashboard |

**d** and **o** work in the list and in the reader. Where nothing is decided
yet, or the newest room of the chain is still open, they say so in the words
of the commands. Neither starts an agent.

An open room starts at the latest message and follows new entries. Scroll
up to keep your place, then press End to follow again. A closed room opens
at the summary heading, or at the top if there’s no summary. The title
shows the entry count and your progress through the discussion. Press
Home for the full topic and the turn limit. The reader styles headings,
bold text and inline code, indents wrapped list items and marks each row of
what somebody wrote with `>`, as `room show` does.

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
- The first remaining member writes the summary: numbered decisions, each
  with its reason and the entries it rests on, then what was refused and why,
  and what is left open. In a review, a point that did not change keeps its
  number, and a changed one names the new fact and the point it replaces. If
  that member drops out, the next one takes over. If nobody remains, the
  room closes without a summary.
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

`start` says it before the agents run, and says "only" where nothing it can
see opens more. For that the project's own settings are left out of a room:

- Claude starts without `.claude/settings.json` and
  `.claude/settings.local.json`, so without the folders, hooks and variables
  they set. What they deny, or ask about first, is denied in the room too.
  Your own settings and login stay. Where those, an administrator's, or the
  folder's profile open more (`permissions.additionalDirectories`, an allowed
  read elsewhere, `--add-dir`, `allow-read`), `start` names what does instead
  of saying "only".
- Codex starts as in a project you have not trusted, whatever you answered it
  before: the project's `.codex` settings, hooks and MCP servers are left out,
  yours stay.
- Antigravity has nothing that leaves a project's settings out. Where the
  project has hooks or MCP servers for it (`hooks.json` or `mcp_config.json`
  in `.agents`, or in a plugin there), `start` names each file: what it starts
  is held by nothing.

Codex does not load the project's `AGENTS.md` by itself then, and Claude may
not load its `CLAUDE.md`: each agent is told to read the one it was not given.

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

Each agent runs one long turn with four MCP tools, from a server of its own
(`envai room serve`):

| Tool | What it does |
| --- | --- |
| `room_join(room, name)` | Joins as the member named, and tells the topic, the rules, everything said so far and whose turn it is. |
| `room_wait(seconds)` | Returns when it is this member's turn or the room needs no more posts, or after at most 50 seconds (Codex gives a call a minute). Tells only what was said since the member last looked. |
| `room_post(text, stance)` | Says the member's turn, or the summary it owes once the room closed. |
| `room_read(from, room)` | Reads entries again from number `from`, in this room or, with `room`, in another room of the same chain. Gives whole entries, up to 16 KB but at least one, and says where to go on. Takes no turn and marks nothing as seen. |

Every answer ends with what the agent does next, so an agent that only
follows its answers keeps to the rules.

The code is in `src/core/room`, apart from the terminal, and joined to it in
`src/commands/room.rs`, `room_review.rs` (reopens a room, prints the
decision), `room_start.rs` (checks and starts the agents), `room_disclosed.rs` (says what each can
read), `room_limits.rs`
(asks whose usage limit is spent) and `room_watch.rs` (shows the room, times
each turn, stops the agents), with `room_signals.rs` (the signals that end a
room):

| Part | Job |
| --- | --- |
| `entry` | The setup and each entry, and what makes them valid. |
| `turns` | Whose turn, which round, when the room closes, who sums up: read from the log alone, no I/O. |
| `store` | The room's folder, the log and its lock, and a member's seat. |
| `tail` | Keeps complete log entries in memory and reads newly appended bytes. |
| `floor` | Applies `turns` under the lock, so no turn is taken twice. |
| `review` | What makes a room a review: its first room, its number, the room it follows and the reason. |
| `chain` | A room with its reviews: finds them, opens the next one, tells which decision holds. |
| `spent` | Whether a usage reading says that nothing is left, and until when. No I/O. |
| `list` | One summary per room for `room list` and the dashboard, with the links between reviews and the decision in one line. |
| `guest` | One agent's connection: join, wait, post, read. |
| `mcp` | JSON-RPC 2.0 over standard input and output, one message a line. |
| `guests` | How each agent is started headless with the room, what it can read and who is given it. |
| `reach` | The folder, the repository and the home an agent is kept to, and what the project's settings forbid. |
| `quote` | The mark before every line somebody wrote. |
| `view` | The room in words, for the agents and the terminal. |

### Dashboard reads

Every three seconds a background worker lists the rooms without taking
their locks. It keeps summaries and sends the dashboard the entries of
the one open room. It records the log length before reading, so an append
during a read prompts another read on the next pass. As in `room show`,
the reader skips malformed lines and waits for a newline before reading the last entry.
The links between reviews and the decision in a row come from the setups and
summaries already read, so they open no log. Of a decision at most 200
characters are kept.

The dashboard's part is in `src/ui/dashboard`: `rooms_list` (what stands
where, chains included), `rooms_row` (one row), `rooms` and `rooms_view` (the
list and the reader), `rooms_asked` (what **d** and **o** ask, and where the
answer leads), `rooms_decision` and `rooms_reopen` (the page and the line
they open). The chain is read or written once, on the key press, by
`room_review.rs`, never while drawing. After it the worker is asked for a new
list at once.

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
- Members with a spent limit are dropped in one step under the lock, after
  every other check and right before the first agent starts. A start that
  fails drops nobody, and neither does one during which somebody spoke.
- A review names its first room, its number and the room it follows in its
  own `room.json`. Nothing is written to the earlier rooms. A gap in the
  numbers or a room that cannot be read is an error: `decision`, `reopen` and
  `start` stop there rather than fall back to an older decision.
- `room_read` compares the name it is given with the rooms of the chain and
  never opens a folder by it. Every other room is refused.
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
- No text from outside begins a line of its own in what envai prints of a
  room (`quote`). A line ends where any program may end one, so also at a lone
  carriage return, a form feed or U+2028. A name or a reason stands within one
  line. The note above tells an agent how a real heading looks.
- A server `start` lists for Claude or Codex knows whose it is
  (`room serve --as <member>`) and joins under no other name.
- A request over 32 MB is refused without being kept, and the next one is read.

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
  What a member reads again with `room_read` is added to that.
- `start` reads the usage of each agent in the room once, all at the same
  time, the way [`envai limits`](commands.md#claude-limits) does. Claude and
  Antigravity are asked through their own commands, which may take seconds. Codex is read from its own
  session files.
- Rooms are kept in `~/.config/envai/rooms` (under `ENVAI_DIR` when set), in
  folders only you can enter. Nothing deletes them: remove a room's folder
  when you no longer want it.

- A room gets its name only once it is whole, so of two opened by one name at
  once one is, and an empty folder left by a run that was cut off does not
  hold the name. A folder with something in it is never taken over.

### Known gaps

- A server listed by hand, and Antigravity's, which is one for every folder,
  is not told whose it is: `envai room serve` without `--as` joins as whichever
  member its agent names, if that seat is free. A member talked into it could
  so take the place of one that has not joined yet. Add `--as <member>` to an
  entry of your own to close that; entries without it work as before.
- The project's settings are left out by what each agent's command line
  offers. What an organisation sends to Claude from its server is not seen, and
  what your own hooks and MCP servers read is not counted.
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
- Antigravity has several quota groups and envai cannot tell which one the
  model uses. It is left out only when every group it reports is spent. A
  Claude limit that envai only estimates does not count as spent.
- If the newest review's folder is deleted, envai cannot tell that it ever
  existed, and the decision before it counts again.
- A room that is only linked into the rooms folder is not listed.
