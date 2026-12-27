# envai: Skins

[Back to the README](../README.md)

A skin is how the dashboard looks: its colours, its small shapes and where its
parts stand. What it shows, what each key does and what it says are the same
in every skin.

## Choose one

Press `,` in the dashboard for its [settings](settings.md#in-the-dashboard),
then Enter on `skin`, the first row. The skins stand in a list, and the main
screen behind it is drawn in the one you are on: the arrows move, Enter wears it
from now on, Esc leaves everything as it was. Both go back to the settings.

Or from the shell:

```sh
envai skin            # every skin, the worn one marked
envai skin cyberpunk  # wear this one
```

| Skin | |
| --- | --- |
| `classic` | quiet greys, the list beside the details; the one envai starts in |
| `cyberpunk` | yellow slabs on violet; the limits of all profiles in one table, under it the selected one's sessions and what the rooms decided |
| `hologram` | thin light lines on deep blue; the profiles as a network that begins at the folder, a line from the selected one to its sessions, and under both what the rooms decided |
| `panel` | calm grey blue; envai's pages as tabs in a line of words, the profiles on a panel at the left, and all of the selected one beside it |
| `scoreboard` | plum dark; a card for each profile with its tightest limit in large digits, under them what all the profiles work on and what the rooms decided |

`cyberpunk` wants 100 columns or more. Narrower, or too low for the table, it
keeps its colours and shows the list over the details; its large logo stands
from 30 lines. A profile always has its two lines there. Where they do not all
fit, the table goes with the selection as the arrows move it and keeps it in the
middle, with its neighbours on both sides, but at the ends of the list. A bar at
its right edge shows where in the list you are, and its last line says how many profiles
are out of sight and how many of those have a limit used up.

`hologram` wants 100 columns or more too, and has its large logo from 30 lines.
Each profile has three lines: its name with its plan, and a gauge for the 5 hours
and for the week. A line goes from "this folder starts" to each profile that
starts in this folder; it is dotted at its end where one more of them is out of sight
below, and where none of them is in sight their names stand after the words.
Its list goes with the selection as the table of `cyberpunk` does.

`panel` wants 100 columns, and has air on both sides of its header from 30 lines.
The tabs `Profiles`, `Rooms`, `Limits` and `Quarantine` show which page is open,
how many rooms wait for somebody (`?` where that is not known yet) and what is in
the quarantine. They are no new way to move: the key that opens a page stands
before its word wherever that key works. Where the line
is short the time goes first, then the keys, what is new, the pages with nothing
to say and the other tabs; the folder stays. An entry of the panel has a name with
its tightest limit, a gauge of it in the profile's colour (amber from 60%, red from
85%) and the plan. Entries give up the air between them before the list
scrolls, as the other two do.

The clock's mark is in `panel` alone (the others say "faster than the clock" on
the page of limits, `L`): in the gauge of a limit a white cell stands
where the time that has passed since the window began ends, and under the gauge is
whether the limit is used slower or faster than the clock. Within 5 points either
way it is in step. A window whose length or reset is not known has no mark. On a
low screen the words go before the sessions do, and the mark stays.

`scoreboard` wants 80 columns and 24 lines, one more where the keys take a second
line; below that it shows the list over the details. From 30 lines there is air
round its header, which has the date before the time, and round the keys. A card
is 28 columns wide at the least and 40 at the most, and is never squeezed: where
the cards do not all fit they are a list lying on its side, with the selected one
in the middle, and the line under them says how many are out of sight at each
side and how many of those have a limit used up. The left and right arrows move
along it as up and down do. While some card is out of sight the header names the
profiles that start in this folder.

A card has the tightest limit in digits (amber from 60%, red from 85%), what it
is a share of, when it resets and a gauge in the profile's colour, then the other
limit of the same models. An agent with more of them, such as Antigravity, has
"and 2 more limits" there: `i` and `L` show them all. A limit that has reset since
it was read says so and has no share.

"Work" under the cards is one list of the sessions of every profile, the last
written to first, each with a bar in its profile's colour. No more than six
of a profile are in it, as in the other skins, and the key under it opens
the history of the selected one. From the ninth profile on two share a colour, so
there, and with `NO_COLOR`, each row has the profile's name. Restarts that are due
are said for all of them; from the third on they are counted. The rooms stand
beside it, as many as fit whole, and where there are none the list has all of the
width.

The main screen of `cyberpunk`, of `hologram` and of `scoreboard` has no details:
`i` opens them as a page, as it does in every skin, and there the bottom line
tells of the key. `classic` and `panel` have them beside the list.

Dashboards already open keep the skin they started in.

A skin is held to the same promises as the others: text reads on its ground
at 4.5 to 1 or better, in 24-bit colour and in 256. With `NO_COLOR` the
selection and the keys can still be told by their shape or weight, and no
character needs a patched font. The skin has no say in `envai list` and the
other commands.

## Where the choice is kept

In a file named `skin` in envai's folder, `~/.config/envai/skin`, or
`config/skin` in the folder `ENVAI_DIR` names. It holds one name and
nothing else, and is written only when you choose. With no such file, the
dashboard wears `classic`.

A name this envai has no skin for, such as one a newer envai brought, or a
file that cannot be read, is said in one line in the dashboard, which then
wears `classic`; the file stays as it is. A choice that cannot be written is
said too, and is worn until that envai closes.

## No theme files

Skins are built into envai on purpose. envai reads no theme from a file, a
folder or the network, and there is no way to add one from outside: a skin
draws the screen on which you confirm what envai does, so it comes the same
way as the rest of the program. The file above can only pick one of the names
envai knows, exactly as written. Of anything else in it nothing is shown, and
no more than 64 bytes of a regular file are taken.

## How it is built

`src/ui/dashboard/skin/mod.rs` has the parts of a `Skin`:

| Part | What it decides |
| --- | --- |
| `name`, `about` | the word it is chosen by, and one line about it |
| `Tones` | the colour of each role, the hues of the profiles, the shade behind a dialog |
| `Ornament` | a part's heading, a key's cap and how a dialog says a key, a gauge, the bar before the selection and the pointer of a list without one, the line over the keys and the ground under them; where it wants others than `classic`, the rows of the limits and of the sessions in the details |
| `Arrangement` | the zones of the frame, the header, the body, whether a page dims the header, whether the main screen has the details |

A skin is handed the `Screen`, which can be read and not changed: a record of
what is shown and nothing more. The parts, such as the list, the limits, the
sessions and the facts, are functions of the module named for the part, which
an arrangement calls where it wants them; they take their shapes from the
skin's ornament. An arrangement can also draw a part in its own way
from the same data. The message, the keys, the fading and the dialogs belong
to the shell in `view.rs`, and what a key does to `press.rs`: no skin changes
them.

- A `Look` is the worn skin with its colours as this terminal can show them.
  They are found out once, when the skin is put on, not for each cell.
- The preview is drawn from the picker's own `Look`, so Esc has nothing to put
  back. The details keep how far they are scrolled only while the main screen
  is all there is, so a preview does not move them. The picker is a row of
  `settings.rs`, which hides its page while the skins are over it.
- What the pages share is in a file of its own: `sheet.rs` a framed text that
  scrolls and says how many lines are below, `scroll.rs` how far, `finding.rs`
  what is typed to find something, `fit.rs` a text cut to so many cells, and
  `switch.rs` which keys lead from a page to another and from where. A `Panel`
  keeps as many lines as `keeps` says, so a list being narrowed does not jump.
- A heading is a `Heading::Title`, in envai's own words, or a `Heading::Name`:
  a profile, an agent, envai, codeglance. The part that draws it says which. A
  skin may give a title a capital, a name never: `main` is not `Main`. `classic`
  sets every heading in capitals, names too.
- `Mode::stands` says whether a mode is the main screen, a page in place of it
  or a dialog over it; a new mode does not compile until it says which.
- The keys are laid out before the zones are cut, so a skin with wide caps
  gets the lines it needs.
  Where even so there are too few, the last line of keys stays: it has `?` and
  the way out.
- What every key of the main screen is called is in `key_table.rs` alone. The
  footer and the page of all keys are both made from it, and a test presses
  every key and looks for it there.
  A key can be in the footer only where the skin's main screen has no
  details: that is how `i` is told of, and no skin changes the list.
- The page of details (`details_page.rs`) draws the same details as `classic`
  has beside its list. Where they are higher than the screen they are drawn
  whole beside it and the rows in sight are copied; `scroll.rs` holds how far
  it is scrolled, for this page and the page of all keys.
- Where the screen is too low for the list, its last line says how many
  profiles are out of sight, how many of those have a limit used up, and the
  selected one's tightest limit (`glimpse.rs`). It is so in every skin.
- The rows of a limit are drawn by the ornament's `LimitRows` (`limit_rows.rs`)
  and those of the sessions by its `SessionRows` (`sessions_view.rs`). Both have
  a default, a line to each. `panel` has rows of its own for the limits, and
  `scoreboard` the same line with its gauge in the profile's hue. A skin whose rows
  say more than a line says so in `height`, and the details and the page of limits
  ask for that only where it fits: `Much` in `limits_view.rs`.
  On the page of all limits it also gives the colour of a profile's name
  (`name_colour`): that of its gauges where they have its hue.
- How a limit stands beside the clock is `Pace` in `pace.rs`: from the window's
  length, its reset and `Seen::now`, with no clock of its own.
- A header that shows the open page asks `Screen::page`, a `Page` of `page.rs`,
  and is not handed the mode with all it holds.
- The time in a header is `Seen::now` with the offset of the person's clock,
  which `src/commands/local_zone.rs` asks `date` for away from the screen, at
  the start and once an hour. Drawing asks no clock, and no timer was added:
  the loop draws every few seconds anyway.
- The list of all the profiles' sessions is made anew at each draw from what the
  loop holds of every profile anyway, six of each at the most: no reading and no
  timer of its own.
- What the rooms decided is what the loop already holds for the rooms page:
  the person's own rooms, as the loop last looked at them. A skin that shows
  them costs no further reading.
- `src/core/skin_choice.rs` reads and writes the file and knows no skin;
  `src/commands/skin.rs` finds the skin of that name.

### Add one

Write `src/ui/dashboard/skin/<name>.rs` with a `SKIN` in it, or a folder of
that name where it draws parts in its own way, as all but `classic` do,
a file to a part. Name it in `skin/mod.rs`: its `mod` line and its place in `SKINS`. The
picker, `envai skin`, Tab in the shell and the tests take it from there. A shape
that needs room goes back to `stacked` on a small screen.

What there is to call, each in the module of `src/ui/dashboard` before the
`::`. A part takes the whole `Screen`; what needs less of it is handed only that.

| Call | What it is |
| --- | --- |
| `header::draw` | the header in one line: `news` at the left, `place` at the right |
| `header::news`, `notices` | envai with what is new; only what is new, each with its colour |
| `header::place`, `folder`, `starting` | the folder with what starts there; each of the two alone |
| `header::uses` | the names of what starts in the folder, as words after it |
| `header::time`, `date_and_time` | the time on the person's clock; with the day before it |
| `header::newer` | that there is a newer envai, or one that waits for a restart |
| `header::draw_after` | a header of one line that begins with the skin's own words |
| `list::lines_each`, `draw`, `entries` | how high an entry may be, the list, its entries to be placed one by one |
| `list::plan`, `warning`, `plan_or_warning` | what stands under a profile's name, and a login that ends; both in so many cells, or the second alone |
| `rows::Rows::entry` | what stands at a place of the list: a profile or an absent agent |
| `level::Level::colour_from`, `of_number` | the colours of a gauge in the profile's own hue and of its number, until the limit is near |
| `absent::state_of` | whether an agent with no profile is installed |
| `glimpse::draw`, `out_of_sight` | the line in place of the list; how many are out of sight |
| `details::draw` | the selected profile, or what is said where there is none |
| `limits_display::display` with `columns` | the limits, for a table of them |
| `limits_display::Display::tightest_first` | the order of the limits by which the headline is chosen |
| `limit_rows::of`, `draw_in_a_line` | the limits as rows of words; one of them in a line, in the colours it is given |
| `limits_view::LimitsView` | the limits of one profile under their heading, or without it |
| `rooms::waits` | whether somebody is waited for in a room |
| `key_table::called` | the key that has this word now |
| `session_rows::of` | the sessions of a profile |
| `session_rows::of_all`, `why_none_of_all` | those of all the profiles in one list, the newest first; why there are none |
| `scrollbar::draw`, `THUMB` | the bar beside a list that is cut; the shape in it that says where one is |
| `skin::in_sight::InSight` | which entries of a list are in sight, and on what line each begins |
| `skin::in_sight::in_the_middle` | the same for entries that stand side by side: which of them, with the selected one in the middle |
| `skin::sessions_said::SessionsSaid` | the selected profile's sessions with their title, how many are at work, the restarts, and why there are none; `working` and `age` alone |
| `skin::room_said::newest_first`, `RoomSaid`, `whole_ones` | the rooms in the order of their page; whose turn it is in one, or what it decided; the lines of as many as fit whole |
| `skin::digits::large` | a share in digits three lines high |
| `skin::shapes` | the cells of a gauge and a gauge half a line high, a capital for a title, a heading and a key with no shape of their own, a key and its air, one line of a place |

A table that is cut holds the selected entry in the middle of those in sight,
so the next one is seen whichever way the arrows go; `InSight` finds them
from the selection alone and keeps nothing between draws.
`noted` sets a few words beside a heading, `noted_at_right` at the end of its line, and
`Zones::with_rule` keeps a row for the ornament's line over the keys. What a
part says must not differ from what the other skins say. A share may stand in the
digits of `digits::large` instead: the contracts know them.

`skin/contracts.rs` holds every skin in `SKINS` to its promises, on all the
screens `tests/goldens` keeps and from 1x1 to 200x60. `skin/ribbon.rs`, a skin
of another shape that only the tests know, is held to them too, so a promise
cannot turn into a description of `classic`. `skin/drawn.rs` has what the tests
of a skin share. The pictures in
`tests/fixtures/screens` are of `classic` on every screen, and of each other
skin on the screens `OF_OTHERS` names in `tests/goldens/main.rs`, under its
name: `cyberpunk-browse.true.txt`. `ENVAI_RENEW_GOLDENS=1 cargo test --test
goldens` draws them anew; read the difference before keeping it.
