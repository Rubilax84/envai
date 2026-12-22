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

`cyberpunk` wants 100 columns or more. Narrower, or too low for the table, it
keeps its colours and shows the list over the details; its large logo stands
from 30 lines. A profile always has its two lines there. Where they do not all
fit, the table goes with the selection as the arrows move it, a bar at its right
edge shows where in the list you are, and its last line says how many profiles
are out of sight and how many of those have a limit used up.

The main screen of `cyberpunk` has no details: `i` opens them as a page, as it
does in every skin, and there the bottom line tells of the key.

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
| `Ornament` | a part's heading, a key's cap and how a dialog says a key, a gauge, the bar before the selection and the pointer of a list without one, the line over the keys |
| `Arrangement` | the zones of the frame, the header, the body, whether a page dims the header, whether the main screen has the details |

A skin is handed the `Screen`, which can be read and not changed. The parts,
such as the list, the limits, the sessions and the facts, are functions of the
`Screen` that an arrangement calls where it wants them; they take their shapes
from the skin's ornament. An arrangement can also draw a part in its own way
from the same data. The message, the keys, the fading and the dialogs belong
to the shell in `view.rs`, and what a key does to `press.rs`: no skin changes
them.

- A `Look` is the worn skin with its colours as this terminal can show them.
  They are found out once, when the skin is put on, not for each cell.
- The preview is drawn from the picker's own `Look`, so Esc has nothing to put
  back. The details keep how far they are scrolled only while the main screen
  is all there is, so a preview does not move them. The picker is a row of
  `settings.rs`, which hides its page while the skins are over it.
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
- The time in a header is `Seen::now` with the offset of the person's clock,
  which `src/commands/local_zone.rs` asks `date` for away from the screen, at
  the start and once an hour. Drawing asks no clock, and no timer was added:
  the loop draws every few seconds anyway.
- What the rooms decided is what the loop already holds for the rooms page:
  the person's own rooms, as the loop last looked at them. A skin that shows
  them costs no further reading.
- `src/core/skin_choice.rs` reads and writes the file and knows no skin;
  `src/commands/skin.rs` finds the skin of that name.

### Add one

Write `src/ui/dashboard/skin/<name>.rs` with a `SKIN` in it, or a folder of
that name where it draws parts in its own way, as `cyberpunk` does, a file to a
part. Name it in `skin/mod.rs`: its `mod` line and its place in `SKINS`. The
picker, `envai skin`, Tab in the shell and the tests take it from there. A shape
that needs room goes back to `stacked` on a small screen.

The data for a part of its own comes ready to draw: `limits_display::display`
with `columns` for a table of limits, `session_rows::of` for the sessions,
`Screen::notices`, `folder`, `starting` and `time` for a header, `out_of_sight`
and `scrollbar::draw` for a list that is cut. `noted` sets a few words beside a heading, and
`Zones::with_rule` keeps a row for the ornament's line over the keys. What a
part says must not differ from what the other skins say.

`skin/contracts.rs` holds every skin in `SKINS` to its promises, on all the
screens `tests/goldens` keeps and from 1x1 to 200x60. `skin/ribbon.rs`, a skin
of another shape that only the tests know, is held to them too, so a promise
cannot turn into a description of `classic`. The pictures in
`tests/fixtures/screens` are of `classic` on every screen, and of each other
skin on the screens `OF_OTHERS` names in `tests/goldens/main.rs`, under its
name: `cyberpunk-browse.true.txt`. `ENVAI_RENEW_GOLDENS=1 cargo test --test
goldens` draws them anew; read the difference before keeping it.
