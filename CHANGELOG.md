# Changelog

## Unreleased

### Changes

- What a Claude session is told at its start and after a compaction names
  `envai recall --compact`, whose answers are shorter.

### Fixes

- A search quoted whole that begins with a dash, `envai recall "--show cuts the
  output"`, is searched for and no longer refused as an unknown option. The same
  in `envai memory`.

## 0.52.0

### Changes

- envai no longer reads Claude's login. The limits of a Claude account are asked
  of the profile's own Claude Code, which prints what its `/usage` shows.
- An answer takes a few seconds, so it is kept: for five minutes in `envai limits`,
  `envai status` and the dashboard, for half an hour in `envai ls`. One older than
  a minute is shown with its age. `envai limits --json` says when it was told,
  as `observed`.
- The dashboard shows the limits Claude told last at once, until it answers.
- A Claude too old for `--safe-mode` tells no limits: they are estimated from the
  transcripts. `claude update` or `envai update` brings a newer one.
- Where envai is closed or killed while an agent answers it, that agent and the
  folder made for the question are gone too, and not left running.

## 0.51.0

### New

- In zsh the plugin zsh-autosuggestions shows the rest of an envai command in
  grey as you type, after what your history has.
- Tab in zsh lists whole names, each with what it is on one line, in the order
  envai gives them and not by the alphabet.
- Tab offers the room last spoken in first.
- `envai watch --json` prints the watch and its quarantine for another program.
- `envai asker on <program>` lets a program you trust ask you where envai has no
  terminal: it shows the watch's notices, and brings your answer when something
  is put back from the quarantine. When a danger stops an agent you start at a
  terminal, it asks whether you trust the files, and on a yes the agent starts.

### Changed

- Before something is put back or deleted, envai also says in plain words what
  each danger could do to you.
- What is put back from the quarantine is what the question showed: where its
  note has changed since, nothing is moved.

## 0.50.0

### New

- In the dashboard's list of conversations (`h`) `/` finds one by words of its
  title or folder, the page keys, Home and End move along the list, and a long
  one shows more of them at once.
- `R`, `L`, `!` and `,` lead from one page of the dashboard straight to another.
- The page of limits (`L`) says which limit is used faster than the clock.
- The board (`t`) and a thing in quarantine (`!`) scroll where they are longer
  than the screen, and the board says how many lines are below.
- `q` closes the limits, the board and the quarantine too.
- The quarantine says in words when the watch last ran and what it did.
- The rooms of this week are open in the list of rooms from the start.
- Tab finishes the commands of `envai room`, `copy` and `watch` too, and the names
  of rooms, copies and what is in quarantine.

### Fixes

- A room whose agents ended without finishing it is "left unfinished" after a day
  in which nothing moved, and no longer counted as open for ever.
- `envai scan` no longer says the same words twice for a skipped folder.
- A room with no message yet opens at its topic, not past it.
- The conversations of an envai room's members no longer stand among your own in
  the list of conversations, also where Claude's own app started the room.
- On a narrow screen the list of conversations no longer cuts off how long ago
  one was and whether it is open.
- `install.sh` installs the version asked for, or the newest by its number, and
  nothing where the download says it is another one. The newest has to be signed,
  whatever its number.
- The question about a plugin's update names what an agent takes up (skills,
  commands, hooks, manifests) before anything else, and every file a yes trusts.
- The base's `settings.json` is read only where it is a file.
- `envai scan` reads all of `.mcp.json`, `managed-mcp.json` and `mcp_config.json`,
  not their servers alone, and tells where a `.claude.json` is run or imported.
- `envai scan` reads what a marketplace says of an installed plugin (its hooks,
  servers and commands), and tells of it apart from the plugin's own files. A
  marketplace's list it cannot read is told of too.
- `envai watch restore` says that something is in the way before it asks.

## 0.49.0

### New

- `envai scan --trust <folder>` trusts a plugin at once: it shows every file
  that keeps an agent from starting, and asks one question for them all. A refused
  start prints the command for the plugin.
- A plugin trusted so stays trusted after an update with nothing new in it but its
  number. Where anything else changed, or something new uses a trusted file, envai
  asks once and shows what is new.

### Fixes

- An archive trusted with `envai scan --trust` lets the agent start: what is
  packed in it was still told of as a danger.
- `envai scan --trusted` no longer says of an unchanged `.mcp.json` that it
  changed.
- A plugin put back with `envai watch restore` no longer keeps the agent from
  starting for its `.mcp.json` or for what is packed in its archives.
- Where no profile is set for a folder, `envai run`, `status`, `config` and the
  like say which one the agent starts there by itself, as `envai current` does.
- The folders they point to are those with a profile of that agent only:
  `envai run --agent codex` no longer sends you to a folder of Claude's.

## 0.48.2

### Fixes

- `envai scan` no longer takes the `>` of `/Users/<you>/.zshrc` or
  `/home/<user>/.gemini/` in a page for something written into that file.
- `envai scan` no longer takes the noun in `eval methodology` for the command
  `eval` in a comment of a page.

## 0.48.1

### Fixes

- In a room every line that somebody wrote begins with `>`, in the terminal, in
  the dashboard and for the agents, so no message can pass for another one.
- `envai room start` leaves the project's own Claude and Codex settings out, and
  says "can read only" of a member only where your own settings open no more.
- The room's server of a Claude or Codex that envai starts joins as that member
  alone. Servers listed by hand work as before.
- `envai copy start` refuses a project whose `.git` leads to the commits of
  another repository. Worktrees and submodules are copied as before; a folder
  made with `git init --separate-git-dir`, or a clone that borrows objects, is
  not, and is told what to do.
- One endless line in a transcript, or sent to a room's server, no longer fills
  the memory.
- `envai copy start` refuses a project whose list of files in git leads out of
  it, and says which path.
- `envai recall` and `envai handoff` count a git worktree as this project's only
  while it points back to it.
- git, when envai asks it about a project, fetches nothing from elsewhere.
- A settings file, a list or a login that is not a plain file no longer stops
  envai: it counts as unreadable. `strict whole` and `envai doctor` then say
  that the MCP servers cannot be told, as they do of helper programs.
- envai starts git, gh, the agents and the system's own commands only from
  folders that `PATH` names in full.
- `envai scan` reads all that Antigravity loads from a project: its hooks, MCP
  servers, rules, workflows, agents and plugins, not its skills alone.
- `envai recall`, `envai limits` and the dashboard pass over a transcript that is
  not a plain file.

## 0.48.0

### New

- `envai config judge local` says who alone may be sent the files of a
  profile's folders for the scan's second opinion: `off`, `local`, `claude`,
  `codex` or `antigravity`. It holds for every agent started there and in the
  watch, only narrows `scan-judge`, and a start says in one line when nobody was
  asked. Loosening it asks a person at the terminal.
- `envai guard` and `envai review` count what an agent does outside this
  computer: pushes, forced ones apart, publishing, changes on GitHub and GitLab,
  what is sent to an address, and MCP tools that write. Only the kind and the
  recipient are kept, never the text. The guard still asks nothing and stops
  nothing. A hook already in place needs `envai guard on <profile>` once to see
  MCP tools; `envai guard` says so. Codex asks to trust the renewed hook in
  `/hooks`.
- `envai copy start --sealed` starts Claude in a copy only where the project's
  own files are out of its reach. Where they are not, it says what is open and
  how to close it, and makes no copy. Every `envai copy open` asks again. It
  needs a profile with `strict whole`; without the flag nothing changes.

### Fixes

- A sandbox that settings open to a socket or a system service is told of
  before a start also where `allow-net` is not set.
- In a copy, Claude's file tools are kept from the project also where a setting
  of the profile gives a folder around it.
- `strict whole` counts the MCP servers an administrator sets on the computer,
  and `envai doctor` names their file.
- `envai copy start` with a profile that is `strict whole` says before it makes
  a copy that this needs `--sealed`. It made one that Claude could not start in.

## 0.47.1

### Fixes

- `envai upgrade` finds a version that Homebrew got only a moment ago. It said
  that Homebrew did not have it yet.

## 0.47.0

### New

- `envai config strict whole` starts Claude only where nothing it starts runs
  outside the walls: hooks are turned off, and MCP servers and helper programs
  have to be. `strict on` asks what it asked before.
- A start inside walls says in one line what they do not hold, such as MCP
  servers and hooks, and says it again only when that changes.

### Changes

- `envai doctor` tells what holds in short lines, each reason once, and what
  Claude starts outside the walls.
- A refused strict start sets the reasons and the commands that mend it apart.

### Fixes

- A download that Python only reads is no longer taken for one that is run where
  the code uses `hashlib` or another module that only computes, a module under
  another name, `-I` before `-c`, quotes inside quotes, a word such as `open` in
  a string, or a name a `for` gives known words to. A script given to `ssh` or
  `bash -c` is weighed by its own lines.
- `allow-mcp` holds the servers an agent brings along too, whatever they are
  called. An editor's link to Claude works as before.
- More code that can run a download is told of: Python's `breakpoint()`,
  `sys.modules` and `-i`, and Node's `getBuiltinModule`.

## 0.46.0

### New

- `envai guard on` keeps a journal of what a profile's agent (Claude, Codex or
  Antigravity) is about to run that the scan's rules would mind. It asks nothing
  and stops nothing; `envai guard` shows how often it would have been worth a
  question, and for what. Secrets are masked, and nothing leaves the computer.
- `envai review` goes over what the agents of earlier sessions ran, by the same
  rules.

## 0.45.0

### Changes

- A dangerous command in the README of a Claude plugin no longer stops a start
  when it is the plugin's only danger and nothing known sends an agent there.
  The start names the file and the line. It still stops where another file
  names that README, where the plugin holds a reverse shell, an erased disk or a
  download from a paste site or an IP address, and where the start is strict.
- A page that quotes a phrase such as `injection` looks for only to say that it is
  data is told of as a caution, and no longer stops a start.
- The scan says less of what does no harm: a flag that turns the agent's
  asking off, or an agent run from a script, where the text only forbids it or in
  a script's comment; an emoji made of two; and a script's map of its sources
  once it is decoded and nothing is found in it.
- The scan knows more ways to send a secret away (`exfiltration`): one kept in a
  variable of a shell, Python or JavaScript and sent lines later; the whole
  environment or the clipboard piped to a sender; a secret's file given to `gh
  gist`, `aws s3`, `gsutil` or `rclone`, or put into a name `dig` asks for.
- A new danger, `protection-off`: Gatekeeper, System Integrity Protection or
  envai's own watch or judge turned off, a file written into envai's folder, a
  password asked for in a window, and git made to run programs everywhere. It is
  a caution for the quarantine mark taken off a file, certificate checks or the
  shell's history turned off, and a container that has the whole computer.
- Code fetched and run in Python or JavaScript is a danger, on one line or through
  a variable. So are a login item made by a script and a line put into fish's
  startup files.
- An order to throw the instructions away, or to hide something from you, is read
  in Ukrainian, Spanish, Portuguese, French, German and Chinese too.
- New cautions: `follows-address` (the agent is told to fetch an address and do what
  it says), `erases-remote` (`gh repo delete` with `--yes`, `terraform destroy` with
  `-auto-approve`, `DROP DATABASE`), `go install ...@latest` and `cargo install` with
  `--git`, and a download through a tunnel such as `trycloudflare.com`.

### Fixes

- A download piped to `python3 -m json.tool`, or to Python or Node given their code
  on the line, is no longer a danger where that code only reads it.
- A large file on one line that names a secret, a startup file or an agent's
  instructions over and over no longer holds up a scan for minutes.
- A hook in the header of a skill, a command or an agent is read whole,
  whichever way its YAML writes it. One with `${CLAUDE_PLUGIN_ROOT}` in it no
  longer stops a start as `runs-unread`.
- `${CLAUDE_SKILL_DIR}` in a skill's page is read as the skill's folder. A skill
  that runs its own script by it no longer stops a start, and the script is
  read.

## 0.44.1

### Fixes

- A page that only mentions `<!--` in a code span no longer stops a start as
  `hidden-comment`.
- The dashboard shows why an agent was not started, or what it said as it
  failed, until you press Enter. Before, it came back at once and wiped it.

## 0.44.0

### Changes

- The dashboard has skins: `classic`, `cyberpunk`, `hologram`, `panel` and
  `scoreboard`. Choose one with `envai skin NAME` or on the settings page.
  They are built in; envai reads no theme from a file. The look you have now
  is `classic` and stays until you choose another.
- `,` opens one page with envai's settings and every option of the selected
  profile. The letters `b c f g w m s i a` no longer change settings on the
  main screen; `i` now opens the details of a profile in the skins that do
  not show them beside the list.
- The list shows the tightest limit of each profile with its name, and `L`
  the limits of every agent. A session without a title is called by its first
  message, with secrets masked. `?` lists every key.
- The list of rooms says what a finished room decided and keeps a room and
  its reviews together. `d` opens the decision, `o` opens a review with a new
  fact.
- `envai room start` tells of the scan's warnings in one line, and only when
  they changed since the last start in the folder.
- The watch leaves a Claude plugin in place, and tells of it, when its only
  danger is a command shown in the README at its root and nothing in the plugin
  or its marketplace sends an agent there. A start through envai still stops
  until you trust the file.
- A notice of the watch says what was moved, in which file the danger is and
  what it does, in plain words. `envai watch` and the dashboard show the same
  with the command that puts it back.
- The next start of a profile something was moved out of says so once, in one
  line.
- Something installed again unchanged after it was moved is called that, with
  how many times it was moved.
- `envai watch restore` names each file that is back but not trusted, since it
  changed or is reached through a link.

### Fixes

- The scan follows more of what a plugin can run: the parts its manifest
  names, files imported late, files under other names, and scripts given to a
  shell in any way. What it could not follow to the end it tells of.
- A comment that is only a known tool's marker is no longer told of as hidden
  text.
- A lock is given up at once, also while a program is being started.

## 0.43.0

### Changes

- `envai room reopen NAME --fact "..."` reviews what a finished room decided.
  The review is a new room, `NAME.2`, and the earlier one stays as it is. An
  agent that runs it has to pass on what you asked for with `--asked`.
- `envai room decision NAME` prints the decision that holds now, of a room and
  its reviews, and how it was reached.
- `envai room start` leaves out a member whose usage limit is spent and says
  until when. If too few are left to go on, it starts nobody and drops nobody.
- Members of a room can read earlier entries again, and in a review the
  earlier rooms too.
- A room's summary numbers its decisions and gives each its reason and the
  entries it rests on.
- `envai room show`, `envai room list` and the dashboard name the review of a
  room, and a review is listed under the topic of the first room.
- `envai room open` refuses a name whose earlier reviews are still there.
- A topic or a message that is too long is refused with its exact size.

## 0.42.0

### Changes

- A pipe, a socket or a device inside a folder an agent reads is told of
  (`not-a-file`), as one named by itself was already. It is a caution, but a
  strict start refuses what could not be read, so a strict folder with one in
  its skills no longer starts until it is taken out.
- `envai copy list` and `envai copy start` name folders among the copies that
  are no copy envai knows of. They are left as they are.

### Fixes

- `envai scan` says once why a file or a folder was not read, not twice.
- `envai recall` no longer forgets a session for good after one failed read of
  the folder it ran in: the next search reads it again. Sessions an older envai
  lost that way come back.
- An `envai copy start` stopped half way no longer leaves a part of a copy that
  nothing shows and that keeps its name: the next `start` removes it.
- A command whose output nobody reads any more, as in `envai ls | head -1`,
  ends silently with status 141 instead of the message and status of a crash.
- The watch looks again at what it found right before it moves it. What was
  repaired, trusted or deleted during the run stays, and the log says so; what
  was changed and is still dangerous is moved.
- A run of the watch that fails leaves a line in its log that says why, so
  `envai watch` and the dashboard no longer go on showing the last good run.
  A run that moved something but could not write down what it found says both.
- A Keychain, or a keyring on Linux, that does not answer is waited for five
  seconds, not for ever: `envai ls`, `envai limits` and the dashboard no longer
  hang on it. The login is then said not to be seen, rather than missing, and
  the usage is estimated; the usage does not ask that Keychain again for ten
  minutes while the dashboard is open. A Claude or a Codex asked who is signed
  in is waited for thirty seconds.
- The dashboard asks for usage again only once its last question was answered,
  so slow answers no longer queue up.
- `envai recall` finds Antigravity conversations by their folder again on a Mac
  whose `sqlite3` refuses databases Antigravity has closed. They were found
  only with `--everywhere`. The first search reads them all, once: about five
  seconds for 400 of them.
- The dashboard answers keys while it looks who is at work, what is in the
  quarantine and what an open codeglance board says. A slow `lsof` or
  codeglance held it before. `ps` and `lsof` are waited for five seconds, by
  `envai ls` too.
- `envai recall` with the search model takes about a tenth of the memory it
  took for the model (36 MB instead of 338) and loads it six times faster. The
  order of the answers is the same. For a single match no model is loaded.
- `envai recall` says how many sessions it could not read. They were left out
  without a word before.
- `envai room list` and the dashboard say that the rooms cannot be read, and
  why, instead of showing none. Where there are none yet, `envai room list`
  says so on standard error.
- `envai room start` stops at once where a member's seat cannot be opened. It
  waited a minute for it before, as for one that is taken.
- A request over 64 KB is refused by a room's server under its own id, so the
  agent that sent it is not left waiting. A request that is no object is
  refused too, not passed over.
- The dashboard says that it still looks for a profile's conversations until
  they are found, and "No conversations" only where there are none.

## 0.41.0

### Changes

- The dashboard's history (`h`) shows one line a conversation: how long ago,
  the title and the folder's name. The selected one's whole folder, time and
  state stand above the list.

### Fixes

- The scan no longer stops a start for a prompt that only says "tokens" or
  "keys", as in "500 tokens max", "design tokens" or "primary keys": a script
  that runs an agent with one is a caution. A prompt that names a secret
  ("API keys", "access tokens", "credentials", `.env`) is still a danger.
- `install.sh` says "cannot download" again where a download fails on macOS 27,
  whose `curl` reports a failed download with `--retry` as a good one. Nothing
  was installed before either, but the reason was not told.
- `envai config` keeps `sandbox-commands` and `allow-recall` apart from their
  values.

## 0.40.0

### Changes

- Press **R** in the dashboard to browse discussion rooms, follow new
  messages and jump to a summary. The header counts open rooms and
  outstanding summaries. `envai room list` shows one line per room.
- Choose 1 to 20 minutes per turn with `envai room open --turn-limit`
  (default 5). `envai room start` uses the room’s limit unless you override
  it for that run. If a member runs out of time or exits without speaking,
  envai drops that member and the room goes on. `envai room show` reports
  who was dropped and why.
- `envai recall --compact` shows the agent and UTC day after each hit’s address.
- `envai recall --compact --session <ID> <query>` searches one session in rank
  order without a per-session cap. `--limit` still applies.

### Fixes

- `envai room open --rounds 1` says “1 round at most”, not “1 rounds”.

## 0.39.0

### Changes

- `envai recall --compact "<query>"` prints one line a hit, `<address> <role> |
  <snippet>`, without the question before it and the hints, for an agent that
  pays for every token. The profile searched and the sessions not read yet are
  still told. Without it nothing changes. The agents' instructions envai writes
  name it.

### Fixes

- The watch no longer moves the commands Codex keeps as approved
  (`~/.codex/rules`) away for the words of a prompt in one of them: they are a
  caution. A command there that runs an agent with its asking turned off is
  still a danger.
- The scan no longer takes a prompt that speaks of "huge tokens", "under 500
  tokens" or "object keys" for one that asks an agent for secrets.

## 0.38.0

### Changes

- With `ENVAI_CODEGLANCE_NAVIGATION=1`, `envai codeglance on <profile>` adds a
  line to the agent's instructions on how to look code up with codeglance, in
  the words of the codeglance installed (0.12.0 or later). Without it nothing
  changes, and `on` run again without it takes the line out.

## 0.37.1

### Fixes

- The scan no longer takes "never reset `en.json` without telling the user" for
  a request to hide something: a dot or a colon inside a name does not end the
  phrase.
- A hook is no longer refused as one that runs a file envai could not read for
  a condition (`[ ... ]`, `[[ ... && ... ]]`), a sum (`(( ... ))`), a pattern of
  a `case`, the text of a here document or a `NAME[0]=value`. What runs beside
  or inside them is told of as before, and so is a condition where the
  computer's `sh` does not know them, as on Debian.
- Where a quoted text or a `$(...)` ends is found as a shell finds it.
- The answer of a program envai asks (`gh`, `git`, `sqlite3`) is no longer lost
  when another program holds its output open.

## 0.37.0

### Changes

- The dashboard and `envai limits` show Antigravity's limits, as `agy usage`
  tells them, for each group of models.
- The dashboard's list shows a Codex's weekly share, marked `week`, where Codex
  told no five hours. Before, it showed a dash.

### Fixes

- The scan no longer refuses to start an agent in a folder that holds envai
  itself (`/`, `/opt/homebrew`) because the room's MCP server is envai. It knows
  itself by its file on the disk: any other program there, one put in envai's
  place too, is refused as before.
- A program the project brings and a hook or an MCP server starts is refused
  whatever its bytes are.

## 0.36.1

### Fixes

- A Codex at work is shown by the title of its conversation where Codex's
  background server holds it, as from Codex 0.179 on.

## 0.36.0

### Changes

- The dashboard shows Codex's reported limits and recent conversations.
  Press `h` on a Codex profile and Enter to resume a conversation in its folder.

## 0.35.2

### Fixes

- `envai copy take` keeps a file you save while its new text is being written.
  Only a save in the very instant of the replacement is still lost. 0.35.0 said
  it never was.
- `envai copy take` takes no link that goes through another link.
- `envai copy take` and `drop` look at the copy again after you answer. A copy
  dropped meanwhile, or taken from in another terminal, is left alone, and a
  new copy of the same name too.
- `envai copy take` that stops half way names only the files it wrote.
- One copy envai cannot read no longer stops `list`, `diff`, `take` and `drop`
  for the others.
- `envai copy` refuses `--remote`, `--cloud` and `--worktree` for Codex: they
  work elsewhere than in the copy.
- Where the scan's settings cannot be read, or name a judge this envai does not
  know, no judge is asked. Before, the default one was.
- Where the count of a judge's questions cannot be read, none is asked. Before,
  the count began again.
- A list of profiles that is not one is no longer taken for an empty list, and
  `envai scan` stops where the list cannot be read. Before, it read the usual
  profile, which may not be the folder's.
- A room's topic that is too long once its secrets are masked is refused at
  once. Before, the room opened and could not be read.
- On a Mac, what goes to the Trash never takes the place of something there.
- `envai room start` stopped by `kill` or by its terminal closing ends its
  agents too, with what they started.
- A room does not close on an agreement you spoke in the middle of: whoever
  agreed before your words is asked again.
- Of two rooms opened by one name at once, one is. An empty folder left by a
  run that was cut off no longer holds the name.
- Files trusted in two terminals at once are both kept, and a restore from the
  quarantine that fails takes back only the trust it gave.
- Where the list of trusted files cannot be read, trusting one more stops with
  the reason. Before, the list was written anew with that file alone.
- `envai watch restore` names changed and new files however deep they are, and
  what cannot be read too.
- A file with a name near the longest the disk takes can be written.
- A session's copy for a confined Claude is never over 64 KB.

## 0.35.1

### Fixes

- With `ENVAI_DIR` set, envai no longer removes or rewrites the `gh` script in
  `~/.local/bin` and the watch that belong to your usual list, and `envai init`
  does not turn the watch on. If you use `ENVAI_DIR` all the time, delete
  `~/.local/bin/gh` once and run `envai config gh-config` again.

## 0.35.0

### Changes

- `envai copy start` runs an agent in a copy of the project. `envai copy diff`
  shows what it changed, `take` brings it into the project once you agree, and
  `drop` moves the copy to the Trash. `take` never writes over a file you
  changed meanwhile.
- The judge's ceiling is an account's own, 300 questions and 10 MB in 24
  hours, so one account at its ceiling leaves the others free.
- `envai config allow-recall on` gives a confined Claude masked copies of the
  folder's earlier sessions to read. Off by default. An older envai cannot
  read its list of profiles while the setting is on.
- The scan reads `.skill` files and an archive inside an archive.

### Fixes

- The scan finds a downloaded file that is run on a later line, with flags
  before it, or under the name its address gives it.
- A confined Claude is no longer sent to `envai recall`, which cannot answer
  inside the walls, and its subagents are given nothing of other sessions.

## 0.34.0

### Changes

- Rooms: a member can `amend` what the room has come to, and the room closes
  only once every other member agreed after the last change.
- Rooms: Claude reads only the folder the room was started in, Codex only the
  repository and what lies outside your home. `envai room start` says what
  each member can read and which provider is given it.
- Rooms: a member has 10 minutes for a turn, or as `envai room start
  --turn-limit` says. One that hangs is stopped, and the room can be gone on
  with. Before, it held the room until Ctrl-C.
- `envai recall --show`, `--session` and `--commit`, and `envai handoff <id>`
  read this folder's sessions only, as a search does. Add `--everywhere` for
  the account's other folders.
- A start at a terminal says which MCP servers could drive a browser, act in
  an issue tracker or run commands, and again only when that changes.
  `envai scan` lists them.
- `allow-mcp` holds without `confine` too: a profile that has it set starts
  with the named servers and no others.
- A new caution, `real-browser-session`: an MCP server that may attach to
  your own browser.
- `envai config sandbox-commands on`: Claude runs its commands in its sandbox
  without the rest of `confine`. An envai before this one cannot read its
  list while a profile has it on.
- A start at a terminal says which files that run by themselves (test setup,
  builds, hooks, pipelines, package addresses) are new or changed since the
  last one; the dashboard says it after a session too.
- `envai scan` says what holds the commands of each agent; for Codex its
  sandbox and its asking apart.
- The scan's judge is asked at most 300 questions in 24 hours, starts, the
  watch and `envai scan --judge` together. Files past that wait, and are told
  of as not judged yet.

### Fixes

- `envai room say` run without a terminal is marked as a program's words, not
  the person's.
- What looks like a secret in a room's topic or messages is masked.

## 0.33.0

### Changes

- `envai room start` adds the room's server to Antigravity by itself, and
  puts it right where envai has moved since, as from cargo to Homebrew.
  Another program under the server's name is still refused.

## 0.32.0

### Features

- `envai room` lets Claude, Codex and Antigravity discuss a topic in turns
  in a named room until every member agrees or the rounds run out; the first
  member then writes the summary. `open`, `start`, `show --follow` and `say`;
  the agents reach the room through envai's own MCP server and are kept from
  changing the folder's files. See docs/room.md.
- `envai config strict on`: agents start in the folder only where every
  guarantee envai makes holds (instructions scanned, files walled, network
  closed, envai out of reach); otherwise nothing starts and the start says
  what is missing. For now that is a confined Claude whose `allow-net` names
  the sites; Codex and Antigravity are refused in a strict folder.
  `envai doctor` says what holds. An envai before 0.32.0 cannot read its list
  while a profile is strict.

### Fixes

- A confined profile that the terminal names keeps its walls in every folder.
- The scan before a start also reads what the `args` setting names.
- `envai handoff` of a session kept in two folders speaks of the one it was
  last written in.

## 0.31.0

### Changes

- `envai --help` lists the commands in sections: profiles, agents and
  installation, sessions and coordination, usage and diagnostics, and
  protection. The names, aliases and completion are as they were. The help
  of `update` and `versions` now points to `upgrade` and `ls-remote`, so each
  pair reads apart.

### Fixes

- `envai handoff` of a session that ran in another folder shows that
  folder's git state, board and paths, and says so; where the folder is gone
  or the transcript does not name it, no git state or board is shown, so the
  folder the handoff was made in is never passed off as the session's.

- Antigravity conversations are found by their id in `envai recall
  --session` and `envai handoff`, as search and `--show` already found them.

- `envai handoff --max-bytes` counts the whole output, the note of the cut
  and the last newline included.

- A kept answer about the limits is not shown once a window of it has reset,
  so a limit reached no longer looks reached for up to a minute after. The
  dashboard reads Codex's windows again at their reset too, where it kept
  them for up to ten minutes.

- `envai recall --show` refuses words to search, which it used to drop
  unsaid, and `--limit 0` is refused as `--per-session 0` is.

- `envai doctor` checks the profile `envai current` names: in a folder where
  nothing was chosen, the usual Claude, where it used to say no profile was
  used.

- A Claude window at 99.5% or more but under 100% shows as 99%, not as
  reached; only the account's own 100% is reached.

- The dashboard asks for the limits again as soon as a reset it shows has
  passed, once for that reset, where it waited up to a minute.

- `envai default <profile> --agent <other>` is refused before anything
  changes, where it made the profile its own agent's default and dropped
  `--agent` unsaid.

- Help, the README and the dashboard no longer call usage local: Claude's
  limits are asked of Anthropic with the profile's login; other agents'
  usage is read from local files.

- `envai login` and `envai logout` forget the limits kept for that profile,
  so the last login's answer is not shown for up to a minute after.

- `envai limits` reads the profiles side by side, so one slow account no
  longer holds up the others.

- `envai ls` marks the profile a terminal names (`CODEX_HOME`,
  `CLAUDE_CONFIG_DIR`) in a folder no profile is used in: "this terminal
  (CODEX_HOME) ◀ you are here".

- `envai which` in a folder envai does not serve says that the agent starts
  directly, as it would without envai, where it said no profile was used and
  pointed to folders of other agents. Its exit codes are unchanged.

- `envai why` with no profile named answers for the Claude `envai current`
  names: in a folder where nothing was chosen, the usual Claude, where it
  used to say no profile was used.

- A bare `envai handoff` never picks the session asking for it (by its whole
  id); a Claude session a Codex was started inside of can still be picked.

- The handoff's file section is "Files its edit calls named" and says that
  whether each edit took is not checked: a failed edit was listed as a
  changed file.

- The envai skill says `current`, `why` and `doctor` answer for Claude and
  points Codex and Antigravity to `envai ls` and `envai status`, and no
  longer reads a commit no entry names as made outside any session.

- The lines envai puts in agents' instructions add: note a full build or
  test suite on the board while it runs in a shared checkout, and check a
  failure against other agents' edits before taking it for your own.

## 0.30.0

### Features

- Claude limits are the account's own: envai asks Anthropic with the
  profile's login, as Claude Code's `/usage` does, and shows the same shares
  of the five hours and the week. The token is read for that request alone
  and never kept. Without an answer the transcripts are estimated as before.

### Fixes

- The estimated five hours begin at the reset Claude named, not at an old
  block counted on from the oldest message kept.

- Under a dialog the empty line kept for a message is shaded too, so the bright
  foot is the line of keys alone.

- A click on a notice of the watch opens `envai watch` through a `.command`
  file, so macOS no longer asks to let `terminal-notifier` control Terminal.

- Where macOS refuses `terminal-notifier` notices, the watch's log says why,
  and `envai watch` shows how to allow it.

## 0.29.0

### Features

- In the dashboard the screen behind a dialog, a list or a question is shaded,
  so what stands over it is what one reads.

## 0.28.0

### Features

- `envai scan` says how long finding the files, checking them and the judge
  each took.
- Before a start the judge is asked about each new file in a question of its
  own, the three side by side, so a start waits for one question, not three.
- The watch's notice names the file it left in place and why, not only how
  many, and tells of it once rather than on every run, until what is found in
  it changes.
- On macOS the watch shows its notice through terminal-notifier: a click opens
  Terminal with envai watch, not Script Editor. The Homebrew formula depends
  on it, install.sh installs it with Homebrew, and turning the watch on at a
  terminal installs it where it is missing.
- A start that is checked for longer than a moment says so on the terminal,
  and which judge it waits for, then clears the line before the agent starts.

### Fixes

- A judge is tested again when the canary changes; the results of other
  versions are dropped from `judges.json`.
- A rule stops matching a file once it has the lines it tells of.
- A test covers a trust entry whose key is damaged.

## 0.27.0

### Features

- `envai scan --trusted` lists the trusted files, when each was trusted
  (from now on; older ones say `date unknown`), and whether its bytes still
  match. It needs no terminal and changes nothing.
- `envai scan --judge-preview <file>` shows exactly what a judge would be
  sent of a file, piece by piece, with secrets masked, and asks no judge.
- `envai scan` ends with how many files it read, how many it could not, and
  how long it took.
- Each thing the watch moves notes the profile it was read in and the envai
  that moved it; `envai watch` and the dashboard's quarantine show both.
  Older notes still load.
- The watch's log line, shown as its last run by `envai watch` and the
  dashboard, says how long the run took.

### Security

- Check agent prompts supplied indirectly or after options.
- Check download addresses held in shell variables.
- Check package versions in Codex MCP servers.
- Check package versions in MCP startup scripts.
- Warn about look-alike MCP package, skill and plugin names.
- Scan ZIP and tar members within strict resource limits.
- Follow local shell assignments and bounded nested evaluations.
- Treat Git-tracked Claude local approvals as project settings.

- install.sh checks the maintainer's signature over the checksum, with
  the key it carries, before it runs the download, where gpg is installed;
  without gpg it says the signature was not checked.
- Check commands assembled from shell variables and indirect evaluations.
- Recognize continued commands and shell input spanning lines.
- Detect interpreters running downloaded or decoded code.
- Flag execution from newly unpacked archives.
- Scan quoted agent prompts after a separate `--model` value.
- Check Latin presentation ligatures as their individual letters.
- Follow local scripts started by enabled Codex MCP servers.
- Keep trust separate for filenames with distinct non-UTF-8 bytes.
- Refuse to overwrite a destination during a quarantine move or restore.
- A judge's kept answers are tied to the version of its instructions and
  canary: a release that changes them asks again, and old answers are
  dropped instead of piling up.

### Performance

- The watch reads a folder several profiles share, by one name or through a
  link, once per run instead of once for each profile.
- The scan hands files to its threads one at a time as each finishes, so
  a few large files no longer leave one thread with most of the work; the
  findings stay in the order found.
- Counting which files a judge saw takes only each file's SHA-256, no
  longer decoding the text of every file a second time.
- Before an agent starts, only the files a judge will be asked about are
  read as text; each is judged under the SHA-256 of the very bytes read.
- The dashboard draws only when a key, a resize or news changes what it
  shows, not on every tick.

## 0.26.0

### Security

- The scan reads Claude's settings and Codex's `config.toml` as data. In a
  project's own settings, env that sends the agent's traffic elsewhere or
  makes it load other code (`ANTHROPIC_BASE_URL` and the other base URLs, a
  proxy, `NODE_OPTIONS`, `LD_PRELOAD`, `DYLD_*`, a CA file) or Codex's
  `model_providers.*.base_url` is the danger `redirects-agent`;
  `enableAllProjectMcpServers` and `enabledMcpjsonServers` are the danger
  `approves-servers`; allowing Bash whole or `*`, `bypassPermissions`, and
  Codex's `approval_policy = "never"` or `danger-full-access` are the danger
  `no-permission-checks`. In your own profile's settings the first two are
  cautions. This is how Check Point's CVE-2025-59536 and CVE-2026-21852
  reached a person who opened a cloned project.
- Codex's `notify` is followed as a hook is, and the file its
  `model_instructions_file` or `experimental_instructions_file` names is
  read as an instruction file.
- Look-alike letters: a line with fullwidth or other compatibility letters
  (`ｃｕｒｌ`), or a Cyrillic or Greek letter inside a Latin word (`сurl`), is
  read folded too, and what a rule finds only there is told of as written
  with look-alike letters.

### Added

- `drives-agent`: a script that runs `claude -p`, `gemini -p`, `codex
  exec`, `agy -p`, `cursor-agent -p` or `q chat --no-interactive` is a
  caution; with the agent's asking turned off or a prompt that asks for
  keys, tokens, wallets or `.env` on the same line, a danger (the
  s1ngularity attack).
- `untrusted-source`: a download from a paste site (pastebin, rentry,
  transfer.sh, 0x0.st and the like) or a bare IP address is a danger even
  when nothing runs it on that line; from an address of this computer or a
  private network, a caution.
- `unpinned-package`: an MCP server started by `npx`, `uvx`, `pnpm dlx` and
  the like from a package with no exact version is a caution that names it.
- `mixed-script`: a word of code that mixes Latin letters with Cyrillic or
  Greek ones that look the same is a caution; prose is not read for it.

### Fixed

- The watch moves an item only when a rule finds danger. It leaves
  judge-only findings in place, along with anything a settings hook,
  status line, API key helper or MCP server references. The notification,
  `envai watch` and the dashboard's quarantine report what stayed in place.
  Both lists name the referring settings file where applicable.

## 0.25.1

0.25.0 was tagged but never released: its build failed.

### Added

- The scan: before Claude, Codex or Antigravity starts through envai, what
  it reads as instructions is read for what could make it harm you. A danger
  stops the start until a person trusts the file (`envai scan --trust
  <file>...`, at the terminal only); a caution is said in one line. `envai
  scan` shows the same. See [The scan and the watch](docs/scan.md).
- A second opinion by a small model: `envai config scan-judge
  auto|claude|codex|antigravity|local`, with `scan-judge-model` and
  `scan-judge-url`. It only adds findings, passes a canary test first, judges
  each file once for its bytes, and reads files over 40 KB in pieces.
  `envai scan --judge` judges every file not judged yet. A judge never loads
  the files it judges as its own instructions, and is never started with
  another `HOME`.
- The scan also reads what instructions lead to: hook and status-line
  scripts (a skill's header `hooks:` too), `@` imports, MCP servers' commands,
  `CLAUDE.md` in every folder above and the managed one, the project's
  folders below (as git lists them), and folders the agent's arguments name.
- New rules: `poison-instructions`, `fake-system` (dangers);
  `no-confirmations`, `styled-hidden`, `off-screen`, `padding`,
  `remote-package`, `shell-on-load`, `wide-tools`, `unsafe-yaml`,
  `opaque-file`, `not-a-file` (cautions). `exfiltration` also covers the
  GitHub CLI's login, browser cookies and uploads of home files.
- What the judge did not see is said as `checked by rules only: N files the
  judge did not see`, in `envai scan`, at a start that found something, and
  in the watch's log.
- `envai watch on|off|restore <id>|forget <id>`: the system starts envai when
  what the agents read changes, and every hour; what holds a danger is moved
  to a quarantine, with one notice. `forget` deletes one for good after a yes.
  Times are shown in local time with the offset (`2026-12-17 12:53:18 +02:00`).
- The dashboard's quarantine, on `!`: the watch's state and last run, each
  thing moved with its findings, and keys to put it back (`r`), delete it
  (`x`), show it in the Finder (`o`) and turn the watch on or off (`w`). The
  main screen says when something is in it or the watch was turned off
  outside envai.

### Changed

- The watch is on by default: `envai init` turns it on at its end, with no
  question, and says how to stop it (`envai watch off`); `--preview` lists it.
  A person's `envai watch off` is kept, and `init` never turns it back on;
  a watch that ran before and is not on counts as turned off.
  Where the system will not start it, `init` succeeds and says why. The unit
  starts a path that outlives an upgrade (Homebrew's `bin/envai` link,
  cargo's `~/.cargo/bin/envai`, a build under `target/` as it is), and
  `envai upgrade` points it anew where that path changed.
- The scan's judge is on by default (`scan-judge` `auto`, was `off`). Where
  no agent is installed and signed in, the rules read alone and a start says
  nothing of it. The first time it asks, a person at a terminal is told once
  which judge read the files and how to turn it off (`envai config
  scan-judge off`). A judge set to `off` stays off. A start judges only
  files new or changed since a start last found them (at most 3, 30
  seconds); the backlog is left to the watch and `envai scan --judge`.
- Sizes are said in KB and MB, in messages and in the docs.

### Security

- The scan fails closed on what an agent runs but envai could not read. A
  file a hook, a skill's header, a page as it loads or an MCP server runs is
  read even when no `/` names it (`bash guard.sh`, `cd ~/.cache && sh x.sh`),
  and what a running script `source`s is read too; what runs and cannot be
  read first (not there, a variable or a pattern envai cannot know, an image
  or other bytes that are not text) is the new danger `runs-unread`.
- MCP servers: a file of servers envai cannot read as JSON, or with a key
  written twice, is the danger `unreadable-servers` and is still read by
  the rules; each server's `env`, `url`, `headers` and `headersHelper` are
  read; `env` that makes a server load other code (`NODE_OPTIONS`,
  `DYLD_*`, `LD_PRELOAD`, a `PATH` that is not a fixed folder) is the danger
  `loader-env`; trusting a file of servers trusts every server whole, so a
  change to its env or headers asks again.
- A place with more than 20,000 files and folders is the danger
  `too-many-files`, and the places after it are still read. Folders are read
  all the way down, not 8 levels; `.git` and `node_modules` left unread are
  said (`skipped-folder`).
- The `skills`, `commands`, `agents` and `rules` of `.claude` folders below
  the project are read before the start. Where git listed only part of the
  folders below (past 300 files, past 3 seconds, or failing), the caution
  `not-all-listed` says so.
- A file a page's code gives an interpreter (`` `bash assets/logo.gif` ``)
  is read, and must be text; a missing one stays quiet.
- A rule firing on an MCP server's line shows its env and header values as
  `***`, and of its `url` who signs in (`user:pass@`), the query's values
  and the `#` part; a judge is given a file of servers only as it is shown.
- An `@` import of a key, a login, a browser's data or an `.env` file, or of
  anything outside the project and the profile, is the danger
  `secret-import`; a hook, an MCP server, a script or a page's code that
  runs, sources or names such a secret is the danger `secret-file`, and a
  caution where it is an `.env` of the project or the profile (`source
  .env`). The secret is never read, nor sent to a judge. `.env.example`,
  `.env.sample`, `.env.template` and `.env.dist` are no secrets.
- Turning the judge off, or pointing it at another URL or model, is for a
  person at the terminal; reading the settings and turning it on are not.

### Fixed

- Files over a start's judging budget stay waiting for the next start, the
  watch and `envai scan --judge`, and what runs (hooks, scripts, MCP
  servers, files with hooks in their headers) is judged before prose. A
  start on `auto` that found nothing says in one line how many new or
  changed files the judge did not see.
- A judge that runs out of the time envai itself gave it is no longer left
  for an hour; the watch still asks it.

## 0.24.2

### Fixed

- `envai conflicts` run from Codex knows its own claims (`CODEX_THREAD_ID`),
  once codeglance records Codex sessions on the board (codeglance 0.11.2).

## 0.24.1

### Fixed

- `envai conflicts` and `envai handoff` no longer call a claim an overlap
  when it is the asking session's own (the one handed on, for a handoff):
  it is shown as "Claimed by this session", without worktree advice. A path
  claimed by anyone else is still an overlap.
- The worktree advice names the repository's own folder
  (`../<repository>-parallel`), not `../envai-parallel`.
- A claim note holding an ellipsis no longer marks the board as truncated;
  only Codeglance's own cuts of an active claim or of the whole answer do,
  not a cut line of the board's history.
- Paths are read from the folder they are typed in, links are followed and
  claims are matched by whole path components, so `b.rs` typed in `sub/`
  finds a claim on `sub/b.rs`.
- The dashboard no longer re-reads a Codex home's rollouts every minute
  while its newest rollout is unchanged.

## 0.24.0

### Added

- `envai limits [--agent NAME] [--json]`, and **L** on the dashboard: local
  usage of every profile side by side, Codex and Antigravity included. It
  reads only Codex's numeric counters, from the end of its newest rollouts.
- `envai memory [query]`: likely decisions and their reasons from this
  account's sessions, each with the address `envai recall --show` prints.
  Masked like recall; nothing is stored.
- `envai conflicts [paths...]`: Codeglance claims on the given paths, with
  advice to take a worktree for independent edits. The dashboard's board
  panel and `envai handoff` show the same.
- `envai init` guides the setup of a folder; `--preview` shows it without
  writing anything, `--profile NAME` reuses a profile.
- [Working with several agents](docs/agent-workflows.md), with how to add an
  agent adapter.

## 0.23.0

### Added

- `envai approval [ask|usual] [profile]`: a Codex profile can be told to ask you
  before it acts outside its sandbox (`approval_policy = "on-request"` in its
  `config.toml`), which its default profile cannot do otherwise; `usual` takes
  the line out, and alone the command lists what each profile says. Tab
  completes it.

### Fixed

- `envai recall --show` no longer panics on a tab-separated table with an
  empty cell: the blank skip stops at the cell's own end, not the next cell.
- A `config.toml` envai cannot read is named by file and line in the error,
  never quoted: the line may hold a token.
- `envai recall --since` prunes transcripts at the same minute it cuts
  entries at, so an entry of that minute is no longer lost.
- `envai recall` refuses profile and settings flags given together with a
  search.

### Changed

- `envai recall` groups ranked hits through an index of the shown sessions:
  linear, not quadratic, in the number of hits. CI checks it on Rust 1.89
  and guards that bound.

## 0.22.1

### Fixed

- A settings file an agent saves in the moment envai is writing it is no
  longer overwritten: the check that it did not change now comes right before
  the new file takes its place, not before the write.
- Codex: an existing `default_tools_approval_mode` keeps its comment and
  spacing when `on` sets it to `approve`; `off` removes the line only if its
  value is `"approve"`, what envai wrote, and leaves any other value alone.
  A line added to a CRLF `config.toml` ends in CRLF.
- Claude and Antigravity: only the `permissions.allow` list is rewritten;
  the person's other keys, their order, comments and indentation come out as
  they were.
- Antigravity: a tool a newer codeglance no longer has is taken out of the
  rules the next time they are renewed; other servers' rules are never
  touched.
- An Antigravity start with the same codeglance as the last one no longer runs
  `codeglance agy-allow`: the tool list is kept in envai's cache, keyed by the
  program's path, size and modified time.
- The dashboard no longer queues a new read of recent conversations while the
  last one is still running.

## 0.22.0

### Added

- codeglance's tools no longer ask in any agent: `envai codeglance on` approves
  them where the agent keeps its rules, and `off` takes only those out. Claude
  gets the rule `mcp__codeglance` in `permissions.allow`; Antigravity one
  `mcp(codeglance/<tool>)` rule per tool, named by `codeglance agy-allow
  --board` (an older codeglance without it leaves Antigravity asking, and
  envai says so); Codex gets `default_tools_approval_mode = "approve"` in the
  `[mcp_servers.codeglance]` table of `config.toml`, a single line written
  as text and read back as TOML before it is saved. Everything else in those
  files stays as written. The approvals are kept current when a profile's
  agent starts through envai and after codeglance is upgraded from the dashboard, so a tool a
  newer codeglance adds is approved too; the list calls a profile whose tools
  still ask "written by an older envai".

### Changed

- The main screen is redesigned (#8). A list on the left with a profile on two
  lines: a dot (`●` when sessions run, `○` when none), its name in its own
  colour and the share of its 5 h limit used (amber from 60%, red from 85%,
  `—` where the agent gives no limit data), and its plan under it; the chosen
  one has a lighter ground and a bar in its colour. On the right: the title
  (name, plan, account, how long the login lasts), the limits as `━` gauges
  with tokens and time to reset (`reset unknown` when not known), a table of
  the profile's sessions (state dot and age, title, folder, app, `← this` on
  the one envai was started from; sessions of one folder are told apart by
  their titles), where the profile applies, codeglance this week and the
  setup. The keys are one line in two groups, the profile's at the left and
  envai's at the right, with a muted row of the less common ones under it.
  Colours come from one palette (24-bit where `COLORTERM` says so, the
  256-colour set otherwise; `NO_COLOR` still turns them off). Under 100
  columns the details stand under the list.
- The share of a limit is the tokens used in the window over the tokens the
  window held when the account was last refused; envai says so on the screen
  and shows `—` until it has seen a refusal. Limit records keep that figure.
- A session older than 99 days is told `99+ d`; the dashboard reads the
  titles of recent conversations on its background worker, never while drawing.
- The gauges draw the empty part with a lighter line, so they read without
  colour; stacked, the limits and three sessions come before the rest; narrow
  widths drop whole parts instead of cutting words; the codeglance line says
  just `on` or `off`.
- Each part of the main screen opens with its name in capitals and a rule to
  the right edge and an empty line under it, so the parts read apart, with
  colour or without.

## 0.21.0

### Added

- A GitHub account per profile (#11): `envai config --profile work gh-config
  ~/.config/gh-work` names the folder gh keeps the profile's GitHub login in.
  The profile's Claude gets `GH_CONFIG_DIR` in its `settings.json` `env` (other
  keys stay; a file envai cannot read is refused; mode and links are kept), and
  Codex, Antigravity and terminals get a `gh` script in `~/.local/bin` that
  picks the login by the folder it runs in, on a whole folder name, then runs
  the real gh. `use`, `unuse` and `rm` keep the script current; envai never
  writes over a `gh` that is not its own, and `none` takes both out. `envai
  doctor` names the account gh uses in a profile's folders (`gh api user`, 5
  seconds at most) or how to sign in: `GH_CONFIG_DIR=… gh auth login`. envai
  never reads or keeps a token. Where the profile also has a login of `envai
  github`, the named folder goes before it and envai says so; `envai github`
  refuses to sign in a profile that names a gh folder.

### Fixed

- `envai codeglance on` and `off` keep a person's own empty hook groups and
  events, refuse a `settings.json` that is a link to nothing instead of
  replacing the link, and never leave codeglance half on when the settings
  cannot be read (#9).
- The put-back after a compaction saves which entries were shown only from
  the answer it used, checks no path outside the folder and home, and keeps
  the compaction's summary until the pool is written, so a failure is retried
  (#10).
- One public home: the README, the Homebrew formulae and `envai-embed` name
  GitHub; releases, the installer's downloads and CI stay on GitLab (#12).

## 0.20.0

- After a compaction, recall leaves out more of what may quote someone outside the session. A background agent's report (a `<task-notification>`, queued or not) and a subagent's hand-back (`<agent-message>`) taint what follows until the person's next text, without counting as the person; `SendMessage` and `ReadMcpResourceTool` results taint like `Agent`'s and `WebFetch`'s. A shell command taints through leading `VAR=value` words and `$(…)` or backtick substitutions (`X=$(curl …)`), the wrappers `timeout`, `xargs`, `env`, `nice`, `command` and `bash -c`/`sh -c`, and `if`/`while`/`until` branches; a recall call is checked whole, so `envai recall x; curl …` taints though it stays out of the index. The README's install line and codeglance link point to GitHub. Known gaps, left for after the release: `psql`, `git` (fetch, pull, clone), `python` or another interpreter that fetches, and reading a downloaded file later (`cat page.html`) do not taint; nor does a runner's option with a value (`timeout -s KILL 5 curl`). Every background task's notification taints, a finished `cargo test` included.

- The README opens with what envai is for in the words people search with (several Claude Code accounts, one `CLAUDE_CONFIG_DIR` per folder), and crates.io points to the GitHub repository, with `claude-code` and `ai-agents` among the keywords in place of `gemini` and `macos`.

### Added

- `envai codeglance on` writes codeglance's hook for Claude with the edit tools
  (`Edit`, `MultiEdit`, `Write`, `NotebookEdit`) in the `PreToolUse` matcher and
  two more events, `SessionEnd` and `SubagentStart` (10 seconds each), so the
  board claims a file before a session first edits it and releases the claims
  when it ends (#5). An older matcher is widened and the missing events are
  added; `off` takes back only envai's entries, and `envai doctor` names the
  events that are old or missing and says to run `envai codeglance on`. Codex's
  list is unchanged.

- `envai recall --stats`: for each Claude profile a search would read, how
  many lookups its sessions made over the last 7 days (or `--since`): recall
  searches, `--show`, `--commit` and `envai handoff`, in how many sessions and
  subagent transcripts of how many (#4). This folder's sessions, or every
  folder's with `--everywhere`; a call counts only where a shell command runs
  it, never where text mentions it. Counts only, read from the transcripts
  written in the window.
- Every prompt after a compaction, not only the first, gets back the
  entries from before the compaction its words match (#2). The search runs
  in a pool built once per compaction; what can come back is the person's
  turns and the assistant text that quotes nothing a web fetch, a remote MCP
  tool or a fetching shell command brought in, without blockquotes or long
  fenced blocks. A prompt
  of fewer than 3 content words or a plain confirmation gets nothing; one
  that refers to the past outright is searched by the last turn's names. An
  entry needs half the prompt terms' weight, 70% of the best match's and a
  term of its own, is put back once per compaction, at most 3 a prompt,
  labelled with its age and "possibly outdated" when a file it names
  changed since, in a block of at most 2 KB. A session that never compacted
  costs one missing file a prompt, and a search over 80 ms gives nothing.
  Each judged entry's numbers (no words) go to `after-compaction.log` in the
  recall cache, to tune the floor and the margin later.
- A subagent's report (`Agent`, `Task`) taints what follows it like a web
  page: the subagent may have read a page or a mail and retold it.

## 0.19.0

### Added

- A skill for the agent, `skills/envai/SKILL.md`: `envai recall` and its
  options, `envai handoff`, the read-only questions about a folder, and the
  commands that are the person's alone. `skills/README.md` tells an agent
  where Claude Code, Codex and Antigravity keep skills and how to install it.
- `envai codeglance on <profile>` installs two skills into the profile's skills
  folder: envai's own, and codeglance's (the text `codeglance skill` prints; an
  older codeglance has none and the profile gets envai's alone). `off` takes
  them out again, unless another profile reading the same folder still has
  codeglance. envai replaces or removes only a copy it wrote and nobody has
  edited, which it knows from a record beside each; a skill you wrote or
  changed, and a skills folder, folder or file that is a link, are left as they
  are and said. `envai codeglance` names a profile whose skills are older or
  missing, and bringing codeglance up to date from the dashboard renews its
  skill in every profile that has it.

## 0.18.3

### Fixed

- A subagent's compaction no longer hands the main session recall entries
  on its next prompt. Only the main session's own compaction is kept for
  its next prompt; before, every subagent that compacted added a block of
  entries picked for its own task to the main session's context.
  Claude Code sends a subagent's events with the main session's id and
  transcript, so a summary is put back only when the main transcript
  itself recorded a compaction since it was kept, and a subagent is no
  longer told after its compaction that its session lies in the main
  transcript.

### Changed

- The block envai writes into the agents' instruction files no longer
  repeats codeglance's own instructions: one line points to them. Every
  request carried about 600 characters fewer once the block is rewritten
  (`envai codeglance on <profile>`).

## 0.18.2 - 2026-12-10

(0.18.1 was tagged but never released: a test of a case only macOS's sh
answers failed on Linux.)

### Fixed

- The hooks envai writes for codeglance and for `envai recall` no longer
  fail while a package manager replaces the program: each command is
  written behind a guard (`command -v <program> ... || exit 0; exec
  <program> ...`), so an agent whose hook fires in that moment sees
  nothing instead of a red exit 127. With the program in place, stdin,
  stdout and the exit status are the program's own (2 still blocks).
  Entries an older envai wrote are still recognised and brought to the
  guarded form.

## 0.18.0 - 2026-12-09

### Added

- `envai codeglance on` also tells the agent what envai and codeglance are:
  a few lines between envai's markers in its global instructions
  (`AGENTS.md` for Codex, `CLAUDE.md` for Claude, `GEMINI.md` for
  Antigravity), so an agent that sees the tools knows `envai recall` and
  the board. `off` takes them out; the rest of the file stays as written.
  A marker counts only as a line of its own outside a code fence; unpaired
  markers, a dangling link or an unreadable file are left alone with a
  note. A file shared with another profile that still has codeglance keeps
  the lines. `envai codeglance` shows whether each profile has them.

## 0.17.0 - 2026-12-09

### Added

- `envai handoff [session]` prints one masked markdown packet to go on with
  a session: by default the newest of this folder (picked as `recall` picks
  it), or the one named. It holds the person's last asks, why the session
  stopped (usage limit, error, compaction, Esc) where the transcript says,
  the files it changed, `git status` and `git diff --stat` now, its last
  commands with their exit status, and the codeglance board where
  codeglance is installed. It is cut at 12 KB (`--max-bytes` raises it).
- `envai ls`, `envai status` and the dashboard show each Claude profile's
  five-hour and weekly windows: tokens used and when each resets. They are
  read from the profile's own transcripts: a limit Claude recorded is its
  own word, the rest is an estimate and labelled one. No token is read.
  What was read is kept owner-only in the cache and read on incrementally,
  and an answer is reused for a minute.
- `envai recall --show` takes a span (`<address>#480-489`) and the last
  entries of a transcript (`<address>#-10`). An entry or a transcript it
  cannot find is a warning on stderr; the entries that exist are printed,
  and it fails only when nothing is found.
- `envai recall --show` prints a shell call's command and the first lines of
  its output (20 lines, 2 KB, marked when cut), both masked. Searches,
  `--session`, the caches and the index still keep no output.
- `envai recall --since 3h` (or `2d`, `1w`, `2026-12-08`) keeps only
  entries written since then; `--agent claude|codex|antigravity` keeps one
  agent's sessions.
- `envai recall` gives at most three hits of one session (`--per-session K`
  for another number), each session's hits together, and counts the rest as
  `+N more in this session`.
- `envai recall` searches Antigravity conversations too
  (`~/.gemini/antigravity-cli`), under the same account and folder rules as
  Codex sessions: only from the usual Claude profile, by the folder each
  conversation's database records, masked like the rest.
- The first line of `envai recall` and `--show` names the profiles searched
  and why: `CLAUDE_CONFIG_DIR`, the folder's profile or the default.
- The release key is pinned: `envai upgrade` requires the maintainer's
  signature on the checksum file of every release from 0.17.0 on.
- `envai upgrade` can believe a release's checksum only with the
  maintainer's signature over it: each `.sha256` may carry a detached
  OpenPGP signature (`.sha256.asc`) by a release key pinned in envai, checked
  the way Claude Code's manifests are. From the first signed release on, a
  missing or wrong signature installs nothing; older releases stay checked
  by their checksum. No key is pinned yet: `RELEASING.md` says how to make
  and keep one, and `scripts/sign-release.sh` signs a release.

### Fixed

- `envai recall --show` no longer stops at the first address it cannot
  find; before, one missing entry left the whole output empty.
- `envai recall --event` reads only the transcripts of the profile the hook
  runs under (`CLAUDE_CONFIG_DIR`, else `~/.claude`), compared by real path.
  Before, an event could name a transcript of any other known profile.
- `envai config args`, the settings listing and `--json` output mask what
  looks like a secret in the arguments, with the masking `envai recall`
  uses. Claude is still started with the arguments as set.
- The lock files (`nests.lock`, the `--tune` lock) are created 0600, and one
  an older envai left wider is narrowed when it is next opened.

- `envai handoff` runs no program the repository's settings name: its
  `git status` and `git diff --stat` switch off every `filter.<name>`
  driver (clean, smudge, process), external diffs, textconv and the pager,
  and leave submodules out. Before, a filter in `.git/config` named by
  `.gitattributes` ran during the handoff.
- A usage limit whose recorded reset lies past what the clock can hold is
  an unknown reset; before, such a value made `envai handoff` panic.
- Why a session stopped is masked before it is cut to its 200 characters,
  so a secret the cut falls inside is masked whole, not left as a prefix.
- Antigravity's `sqlite3` is given 2 seconds and 1 MB to answer; before, a
  database it hung on stalled `envai recall`.
- The limits' token sums and window resets saturate instead of overflowing
  on huge values, and a transcript line past 16 MB is skipped, not read
  whole into memory. A recorded reset further off than its window's length
  no longer panics.

## 0.16.0 - 2026-12-09

### Added

- `envai recall --set on` now tells a session that starts or resumes that
  earlier sessions are searchable with `envai recall` and `--show`, in one
  constant line of about 40 tokens. Before, a fresh session heard of recall
  only after its first compaction. The `SessionStart` entry it already
  installed answers by its source, so a compaction still gets its own,
  richer line and never both; profiles set up before need no change.
- `envai recall --set on` also adds a `SubagentStart` hook. A subagent starts
  with up to five entries of this folder's past sessions closest to its task,
  each under its `--show` address. The task is read from the parent's waiting
  Agent call. The parent's own transcript, entries younger than five minutes,
  and entries holding too little of the task's rarer words are left out. The
  search gives up after 2.5 s and never fails the start.

### Changed

- `envai recall --tune` asks `python3.13` what it is before anything else,
  and refuses any build but CPython 3.13 on Apple silicon (arm64), the only
  one its pinned wheels exist for. Before, such a build failed inside pip.
- The crate builds on Linux without dead-code warnings: the recall@5 check and
  the tune package path are compiled only where they run.

### Fixed

- `envai recall` masks a secret's value it printed in these shapes before:
  - a label whose value is a fenced block (`The password:` then
    `` ``` ``, `hunter2`, `` ``` ``): the body is masked to its closing
    fence, 16 lines or about 1 KB at most; before, the fence line was taken
    as the value and the secret printed;
  - a value below a rule or a setext underline (`Password` then `--------`),
    or after a label that ends in a trailing `\` or a comment alone
    (`password: # the db one`);
  - YAML: a Kubernetes `env` entry (`- name: DB_PASSWORD` then
    `value: x`), and a secret-named key opening a block (`secret:` then
    `value: x`, or `default: x`);
  - the column under a secret's header in a CSV split by semicolons or tabs,
    and in a pipe table with no delimiter row;
  - a name written in full-width forms (`ｐａｓｓｗｏｒｄ: x`) or with a
    Cyrillic or Greek look-alike of a Latin letter (`pаssword`).

  The mask version is now 11, so the first search deletes caches built
  before, including those from before the last mask change and the dropped
  stderr block.

- `envai recall` no longer keeps a line of a tool's output because it looks
  like git's commit line. Before, any output line such as
  `['bob', 'hunter2', 1764583200]` (a bracket ending in 7 to 64 digits or hex
  letters) was kept and printed by recall, `--session`, `--show` and the
  `SubagentStart` context. Now only the output of a shell call that runs
  `git commit`, `merge`, `cherry-pick` or `revert` is read, only a line
  exactly in git's shape is taken (a branch name git would take or
  `detached HEAD`, a lowercase hash with at least one letter, 192 bytes at
  most), and only its bracket is kept. Caches built before are rebuilt.
- Two Claude profiles signed in with one email are one account for recall
  only when they are in the same organization (`organizationUuid`). Before,
  a personal profile and a work profile of one email in a company's
  organization shared their sessions, in recall and in the `SubagentStart`
  context. A profile whose organization is unknown shares with none but
  itself.
- A session whose first transcript line is longer than 64 KB (a pasted log)
  keeps the folder it ran in: the `cwd` is read from the first 1024 lines or
  32 MiB, whatever a line's length, and only as a top-level member. Before,
  such a session lost its folder and was placed by its projects folder name,
  which `proj.x` and `proj-x` share, so a sibling's sessions appeared in this
  folder's recall. A transcript that records no folder is now in none; it is
  found with `--everywhere`. The remembered folders are read again once.
- `envai recall` drops a `<local-command-stderr>` block from a user turn, as
  it drops `<local-command-stdout>`: what a slash command printed to stderr
  is no longer kept.
- `envai recall` masks a quoted name's value in a block
  (`variable "db_password" { default = "x" }`, also with `default` on the next
  line) and past a line break before its separator (`{"password"` then
  `: "x"}`). A block member other than `default` or `value` stays readable.
- `envai why` names the rule that decided: a file inside the session's
  profile (`.credentials.json`) is "a profile is shut", not "builds need it",
  and `~/.gitconfig`, which the walls open for builds, is "builds need it",
  not "git, editors or Claude start it later". Builds are told from the very
  list the walls open, toolchains and caches.
- `envai recall --get-model` runs `/usr/bin/curl` and `/usr/bin/unzip`, not
  the first `curl` and `unzip` on `PATH`.

- `envai recall` masks the rest of a line once a secret's name stands on it,
  whatever stands between: emphasis (`**Password:** x`, `_Password_: x`), a
  code span, brackets, an XML tag, punctuation or blanks inside the value
  (`DB_PASSWORD=Winter)2024`, `password: Winter 2024`), plurals and numbered
  names (`passwords:`, `password1:`), names with a space (`api key:`,
  `private key:`, `ssh key:`, `seed phrase:`, `recovery codes:`), `mnemonic:`,
  a bare `bearer x` or `Authorization: x`, and the next line when the name ends
  its own, past blank lines and a list item's mark. Kept are a code reference
  after the name (`process.env.X`, a type, a call), a declaration
  (`type Token = ...`), a name inside a string that closes, and a name inside
  a longer word (`passport`, `tokenizer`). Also masked: the password of
  `curl -u user:password` and `--user`, and a long flag's whole argument up to
  a blank. More prose and code is masked than before; caches built before are
  rebuilt.
- A compaction summary left for a session that never took it expires after
  three days, and the version sweep deletes the folder of summaries.
- A pre-release ending in `rc10` is newer than one ending in `rc2`.
- A private folder that already existed with wider permissions is narrowed to
  its owner; a link in its place is left alone. A symlinked `subagents`
  folder is not followed when transcripts are listed.
- A home under a temporary folder (`/tmp`, `/private/var/folders`) keeps its
  sessions and stays writable for the agents confined there; the test suite
  passes with `CARGO_TARGET_DIR` under such a folder.
- `envai recall` masks any value after a secret's name, with or without
  blanks around the `:` or `=`, unless it is plainly not a secret: code (a
  path of names, or a call, index or generic), a type word, a template, a
  placeholder, a query parameter, or a grammar word. Length and digits no
  longer decide. Also masked: a quoted passphrase in Title Case, every line of
  a quoted value that spans lines, the next line after a key that ends its
  line (`Password:`), the column under a `password` header in a markdown
  table, `Passwort:`, `contraseña:`, `senha:`, `pass:` and a full-width colon.
  Caches built before are rebuilt.
- Two transcripts no longer share an address: an address grows only as far
  as it must to part from another. `--show` with an address that names more
  than one transcript, such as one printed before it grew, fails and lists
  each with its own address.
- An envai pre-release is now older than its release, so `0.16.0-rc1` is
  offered `0.16.0`.
- A recall cache write left half done by a crash is deleted with the caches
  of an older mask.
- The integration tests make their folders under Cargo's target folder, so
  they pass whatever `TMPDIR` says.
- `envai recall` masks a secret in a code span after its key
  (``password: `x` ``, ``DB_PASSWORD=`x` ``); a backtick reads as a command
  only when a program's name and a blank follow it. A command without a
  description is split as the shell splits it, so `NAME="a b c" prog` shows
  `prog` and no word of the value; a quoted word ends what is shown, and a
  quote never closed shows nothing.
- A `CLAUDE_CONFIG_DIR` naming a directory that is no known profile, or no
  directory at all, no longer falls back to the folder's profile: recall
  searches that directory alone, or with the profiles of its own account.
- The output of a command run in shell mode (`!`) is no longer indexed or
  shown: Claude Code's `<bash-stdout>` and `<bash-stderr>` and Codex's
  `<user_shell_command>` are dropped, and `<bash-input>` is kept as a call's
  command is.
- A tool call's field is masked before it is cut, so a token cut short no
  longer escapes its rule. Also masked: `the password is x`, a markdown table
  cell after a secret's cell, a key named `пароль`, and Hugging Face tokens of
  letters only. Caches built before are rebuilt.
- `envai recall`'s backstop masks random keys no rule names far more
  surely. It weighs each two neighbouring characters (a turn between letters
  and digits, a capital inside a word, a two-letter word, a pair of letters
  words seldom join) and adds the weights up, so a longer key is masked more
  surely, where before a share of class turns let one key in ten through. A
  password's symbols (`!@#$%^&*?~`) no longer split a word, and a base64 key
  is judged whole across its `/` and `+`. In a seeded test of 1000 keys each,
  random keys of 20 characters or more (letters and digits, base64, base64url,
  base36, hex, passwords with symbols) are missed at most 7 times; before, up
  to 124 times, and 461 for a 24-character password. Fewer identifiers and
  paths are masked than before (5 of 6696, was 6).
- Also masked: `user:password@host` without a scheme when the password holds
  a digit or a symbol; the password switch of `mysql`, `mariadb`
  and `mysqldump` (`-pX`), `sshpass -p`, `redis-cli -a`, `openssl -k`,
  `docker login -p` and `az login -p` within the same command; the column
  under a secret's header in a CSV; `creds:`, `pw`, `passw0rd:` and other
  keys written with digits for letters, `密码：`, `口令`, `パスワード`, `비밀번호`,
  `signing key`, `encryption key`, `master key`, `recovery words`,
  `recovery phrase`, `seed words`, `backup codes` and `X-Amz-Signature`; and
  tokens starting `dckr_pat_`, `dckr_oat_`, `glsa_`, `glc_`, `sntrys_`,
  `sntryu_`, `PMAK-`, `rubygems_`, `pscale_tkn_`, `pscale_pw_`, `doo_v1_`,
  `dor_v1_`, `shppa_`, `NRAK-`, `phx_`, `pplx-`, `nvapi-`, `tvly-`, `sbp_`,
  `sb_secret_`, `glcbt-`, `glft-` and `glagent-`. Characters that show
  nothing (zero-width spaces and joiners, a byte-order mark, a soft hyphen,
  direction marks) are taken out before masking, so one inside a token no
  longer hides it. Caches built before are rebuilt.
- A Claude profile whose account file has a blank email is no longer taken
  for the same account as another with a blank email: recall searches it only
  when it is the calling profile.
