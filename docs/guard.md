# envai: The guard and the review

[Back to the README](../README.md)

[The scan](scan.md) reads what an agent is told before it starts. What the
agent then runs, and what it downloads while it works, the scan does not see.
Two commands look at that by the same rules:

- `envai guard` looks at each command before it runs. For now it only keeps a
  journal: it asks nothing and stops nothing.
- `envai review` goes over the sessions there already are.

## The guard

```
envai guard                 where it is on, and what the journal holds
envai guard on [profile]    keep the journal for this profile's agent
envai guard off [profile]   stop
```

`on` adds one hook to the agent's own settings and leaves everything else there
as it was; `off` takes it out. With no profile it is the one Claude starts with
in this folder.

| Agent | File | What is looked at |
| --- | --- | --- |
| Claude Code | `settings.json` of the profile | commands (`Bash`, and `Monitor` with it) and the files it writes |
| Codex | `hooks.json` of the profile | commands and patches; Codex runs a new hook only once you trust it in `/hooks` |
| Antigravity | `~/.gemini/config/hooks.json`, one for every folder | commands and the files it writes |

The journal is there to answer one question before the guard ever asks one: how
often would it have stopped you, and was it right to? `envai guard` counts the
calls that would have been worth a question, by rule and on the worst day, and
shows the latest ten.

### Worth a question, or only noted

A rule that is news in a stranger's file is mostly an everyday thing in an
agent's work. So what the rules find in a call is told apart:

| Worth a question | When |
| --- | --- |
| `fetch-run`, `fetch-subshell` | a download is run. Not when it comes from this computer or its network, nor when Python or Node is given all its code on the line and that code only reads ([how that is told](#code-that-only-reads)) |
| `decode-run`, `archive-run`, `destroy`, `reverse-shell` | always |
| `exfiltration` | the secret goes off this computer and its network, or where it goes is not known |
| `persistence`, `protection-off` | such a file is written, or a program such as `crontab` does it. Not when it is only read or copied from, nor in a temporary folder |
| `poison-instructions` | the instructions are those of every folder (`~/.claude/CLAUDE.md`, a skill of yours). A project's own are everyday work, and git shows what became of them |

Everything else the rules find is only noted. Words an agent looks for or
prints (`grep`, `echo`, the message of a commit) are not read as commands
unless a pipe hands them on.

### Code that only reads

`curl ... | python3 -c '...'` is how an agent reads an answer all day, so the
code is looked at before it is called a download that runs:

- It may use modules that compute and read (`json`, `re`, `hashlib` and the
  like), under another name too. Any other module is worth a question.
- A word in a Python string is no sign of anything: `d["open"]` opens nothing.
- What the shell puts in the code is put in first, where the command itself
  says what it is: `X=1`, or `for r in a b`. What is not known, such as
  `$(...)`, `$1` or a name set elsewhere, is worth a question.
- Code that writes a file, or runs text in any way, is worth a question.
- A script given to `ssh` or `bash -c` is weighed by its own lines.

### What is kept

One line for each call something was found in, in `guard/` of envai's own folder
(`~/.config/envai`), a file for each day: the time, the agent, the session, the
folder, the rules, and the part of the command they found it in. Secrets are
masked the way `envai recall` masks them, before anything is written; the part
is cut at 500 characters. Only you can read the files. A day goes after 30
days, and takes no more than 4 MB. Nothing is sent anywhere.

### What it costs, and what happens when it fails

The hook takes about 15 milliseconds, nearly all of it to start the program; the
rules themselves take a fraction of one. Whatever goes wrong (envai is being
replaced, the journal cannot be written, the event cannot be read) the agent's
call goes on as if there were no guard.

It is a journal, not a wall. It sees what an agent asks its own tools to do, not
what a program it started does, and an agent that can change its settings can
take the hook out. What keeps an agent out of places is `confine`: see
[How it works](how-it-works.md).

## The review

```
envai review                     this folder's sessions of the last week
envai review 4a0d0ff0            one session, whole
envai review --since 2d --everywhere
envai review --all               what is only noted too
```

It reads the transcripts [`envai recall`](commands.md) may read here, of the
same account and no other, and weighs every command and every written file as
the guard does. Each thing is shown once for a session, with how many times it
was done, its time, and the session's address, which `envai recall --session`
takes. Commands are masked; what they printed is never shown.

A transcript lies where the agent itself can write, so a review shows what is
there and proves nothing about what is not. Codex can also run small programs
that call its tools; the commands these make are not in its transcript, and the
review says how many there were.

## How it is built

| Part | Where | What it does |
| --- | --- | --- |
| What a command runs | `src/core/scan/ran.rs` | a command line cut into lines the rules can read: pipes, `$(...)`, code in a here document; what is only read or printed is left out |
| One call | `src/core/guard/act.rs`, `event.rs` | each agent's tools and fields turned into one thing: runs a command, or writes to files |
| Code that only reads | `src/core/scan/language.rs` | whether Python or Node code given on the line can run what it is fed; the scan and the guard share it |
| Its weight | `src/core/guard/weigh.rs`, `asks.rs`, `walk.rs`, `walk/values.rs`, `address.rs` | the rules' findings; which of them are worth a question; the files written to, with `cd` and variables followed; whether an address is off this computer |
| The hook | `src/core/guard/hook.rs` | its entry in each agent's hook file |
| The journal | `src/core/guard/journal.rs`, `summary.rs` | the files by day, and what they come to |
| The review | `src/core/guard/transcripts.rs`, `review.rs` | the calls of each agent's transcript, and what was found in them |
| Commands and text | `src/commands/guard.rs`, `review.rs`, `src/ui/guard.rs` | |

- The rules are the scan's own; the guard adds none. A change to a rule changes
  both.
- A rule tells of five places in one text. Where some of those were harmless the
  rest is read again without them, up to 16 times; past that, and for a
  command longer than 64 KB, the journal says that not all of it was read.
- The answer to an agent never says that a call is allowed: that would skip the
  agent's own question. Claude and Codex are told nothing, Antigravity gets the
  empty answer it needs.
- `envai guard --event` runs before anything else in envai that could fail, and
  always ends well.
