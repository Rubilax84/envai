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
envai skin classic    # wear this one
```

| Skin | |
| --- | --- |
| `classic` | quiet greys, the list beside the details; the one envai starts in |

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
| `Ornament` | a part's heading, a key's cap, a gauge, the bar before the selection |
| `Arrangement` | the zones of the frame, the header, the body, whether a page dims the header |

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
- `src/core/skin_choice.rs` reads and writes the file and knows no skin;
  `src/commands/skin.rs` finds the skin of that name.

### Add one

Write `src/ui/dashboard/skin/<name>.rs` with a `SKIN` in it, and name it in
`skin/mod.rs`: its `mod` line and its place in `SKINS`. The picker, `envai
skin`, Tab in the shell and the tests take it from there. A shape that needs
room goes back to `stacked` on a small screen.

`skin/contracts.rs` holds every skin in `SKINS` to its promises, on all the
screens `tests/goldens` keeps and from 1x1 to 200x60. `skin/ribbon.rs`, a skin
of another shape that only the tests know, is held to them too, so a promise
cannot turn into a description of `classic`. The pictures in
`tests/fixtures/screens` are of `classic` alone.
