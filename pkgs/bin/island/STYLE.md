# island style guide

island should read and look like one thing, whichever feature is on screen. When a feature needs
something this guide does not cover, add it here and to the shared code, not to the feature.

## Words

- Sentence case for titles, labels and buttons. Names keep their capitals: `Open Molt`, `Claude Code`.
- `·` separates parts of a line: `Connected · 2h 5m`.
- `…` for anything still going on or cut short: `Connecting…`. Never three dots.
- `—` stands for a value that is missing.
- A failure says what could not be done, starting `cannot`: `cannot read the launch history: …`.
  Capitalize it only when it is shown as a sentence of its own: `Cannot connect.`
- Write counts with `units::plural`.

## Numbers

Always format through `units.rs`, so a value reads the same everywhere.

| What           | Function         | Reads as                                 |
| -------------- | ---------------- | ---------------------------------------- |
| Size           | `units::bytes`   | `512 B`, `4.2 kB`, `12 MB`, `1.5 GB`     |
| Speed          | `units::rate`    | `512 B/s`, `1.5 MB/s`                    |
| Link speed     | `units::link`    | `866 Mb/s`, `2.5 Gb/s`                   |
| Length of time | `units::span`    | `<1m`, `4m`, `2h 5m`, `3d 4h`            |
| Time since     | `units::ago`     | `just now`, `4m ago`, `2h ago`, `3d ago` |
| Time under way | `units::running` | `0s`, `42s`, `1m`, `1h 5m`               |

- Sizes count in steps of 1024 and keep one decimal only under 10.
- Other units take a space: `12 ms`, `2.4 GHz`, `-60 dBm`, `3.92 V`.
- Time units are one letter with no space. So is a percentage: `85%`.
- A figure's unit may be drawn smaller, but it keeps these spacing rules: `15%`, `74°C`, `12 ms`.
- On a notification card, time since is short: `now`, `5m`, `2h`.

## Color

- Colors come from `theme.rs`. Never write a color in a feature.
- Use the whole Catppuccin Mocha palette, not mostly blue: give different things different colors.
- `ACCENT` means active or interactive; `CRITICAL` means something is wrong.
- A holiday's day off colors its number in the month and the date in the bar, peach unless its
  country is given another color. Red is offered there, as paper calendars have it, but only when it
  is picked.
- Severity runs green, then yellow, then `CRITICAL`.
- Everything that reacts to the pointer hovers as lit glass in the accent blue (`gpu/glass.rs`):
  it fades in, carries a soft light under the pointer, a fine rim and a shine along its top, and
  draws in a little and brightens while pressed. Nothing draws its own hover.
- Along a list (rows, tabs, menu and dropdown rows, search results, a gallery) the glass glides
  from one thing to the next instead, its leading edge ahead of its trailing one: mark the list
  `glides()`. Buttons, tiles and bar widgets light where they are. What is chosen in a list the
  pointer and the keys both move through is glass that always shows (`glass()`).
- A field to type in hovers as the same glass, under the text cursor: mark it `types()`.
- A filter field that leaves its row's tabs no room folds to its glyph on the field's fill, lit like
  a button, while it is empty and takes no typing. Clicked, it opens to its width over the row's end,
  led by the same glyph, and folds again once it is empty and let go. Its left edge glides on the
  strip pill's spring, the glyph riding with it, and its words fade in as it opens and out as it
  folds.
- What is currently selected uses `ui::selected_fill`, the gray. It marks a choice, not the pointer.
- A strip's picked tab is the same glass in that gray (`chosen_glass()`), its glyph or label white;
  on the top strip, while the dashboard's views are out, the picked view's glyph is accent blue. It
  glides to a new tab edge by edge, its leading edge ahead of its trailing one.
- A card (`card_surface()`, and a switch tile) is glass at rest on a darker fill, through `.card()`:
  a light tint fading down it, a fine rim and a shine along its top, over a crust layer, lifted off
  the panel by one even shadow its own size. No outline outside it.
- A control at rest (a button, a dropdown chip, a stepper, a tile's glyph square) is nearly clear
  glass on a thin crust layer, so it reads over a light wallpaper: its rim and the light along its
  top carry it, raised off what it sits on by a small shadow of its own (`Rest::Raised`). Active or
  the main action, it is the same glass lit in its colour, the accent unless it has its own
  (`Rest::Lit`), its words that colour lightened (`theme::lifted`). Never a solid fill.
- A dropdown's chip ends in a chevron. Its list grows out of the chip as the chip's own glass, easing
  to a slightly lighter tint over the panel's surface, with a deeper shadow. The chosen row is still
  gray glass (`chosen()`) with white words and a check; the pointer's blue glass glides over the rest.
  A list too tall for one column stands in several, side by side.
- Something standing for an app takes `theme::app_color`, so it keeps its color everywhere.

## Type

- `FONT` for everything, with tabular numbers, as `ui::base` sets up. `MONO` for code and commands.
- Sizes come from `ui.rs`: `SMALL_SIZE`, `TEXT_SIZE`, `TITLE_SIZE`, `HEADING_SIZE`.
- Large figures take `FIGURE_SIZE` when a card leads with one, and `DISPLAY_SIZE` for the one
  figure a screen is about.

## Space and shape

- Spacing and heights come from `ui.rs`: `INSET`, `BLOCK_GAP`, `CARD_PAD`, `CONTROL_H`, `HEADER_H`.
- Corners come from `ui::Radius`, picked by what the shape is, never by a number.
- Everything clickable draws through `ui::control`, so all of it hovers the same way.
- Controls keep their established shapes. Do not swap one for a pill to make it fit.
- Layouts must still work with many items, not just the few in a mockup.
- A view of settings is as tall as what it holds, and scrolls only once the screen has no more room.
- No visible scrollbars. Scrolling regions use soft edge fades (`components::edges`) instead.

## Depth

- A strip's track is sunk into the panel, and what is picked in it stands up from the track. Both
  draw through `gpu::depth::Depth`: `Sunken` for a track, `Raised` for the picked pill on it, and
  `Proud` for a button standing beside a strip. Nothing draws its own shadows or light lines
  for this.
- A raised pill is chosen glass on a solid base, so the groove does not show through it. Its light
  along the top is the glass's own shine; it draws no second line.
- Dividers in a track are cut into it: a dark line with a light one beside it.
- What an open row holds is sunk into its card, and its buttons stand up from it as raised glass.
  The card's own dividers are cut in the same way as a track's.
- A slim field (`InputView::slim`) is sunk into its card.
- A small solid color, such as a check box or a color dot, is a `Depth::Bead`: lit along its top,
  over a small shadow.

## Settings in place

- Things of one kind, each with a few settings, are one-line rows in one card (`Block::Accordion`),
  each opening in place, one at a time. A closed row says how it stands at its end; the settings
  only show once it is open.
- What colors a row fills its check box, so a list with colors needs no second mark for them.
- Several values, or one of a few short ones, are picked from buttons side by side (`Block::Picks`);
  one of many from a dropdown. Colors are picked straight from dots (`Block::Swatches`).
- A section's heading ends in what acts on all of it: a + that turns into a ✕ while the card it opens
  is open (`Block::Heading`), then a check box turning the section off.
- What the config sets shows as words in place of its controls, on a row with a Config chip.
- Taking a row away is a quiet `Remove` at the foot of what it holds, red under the pointer.

## Motion

- Every state change animates.
- Text that can change while shown, such as numbers, units, states and device names, goes through
  `node::moving`, so it morphs into its new value. Only fixed labels may be plain text.
- Where only a number changes, its digits turn (`components::figures`), on the lock's clock as
  everywhere else: a new digit comes from below as the old one leaves upward, the other way when the
  number falls, without blur. Other words fade letter by letter.
- Continuity over crossfades: keep what persists and move it. Never fade a whole view out to empty
  and back, never let content blink to nothing, and never show two copies of the same text at once.
- Words and icons rest on whole pixels and glide between them on the way (`Sprite::glided`). Give it
  where they rest and how far off they are; rounding a moving place makes them wait, then hop.
- Springs do not overshoot, except a drop of the bar's glass popping out or knocking into the bar,
  which rings once as liquid does.
- The lock's parts hang from each other: the time leads and gives a little as it lands, and the date,
  the field and the rest are pulled along behind it. Out of the bar
  they fall together, never passing each other. Once there they stand still; only what is
  behind the glass goes on flowing.
- The login screen is the lock without the bar to come out of. It comes up out of black onto the
  wallpaper, then the time, the date and the field drop in from above together, each from further
  up so they land as one, and the session picker and power buttons fade in with them.
- A dropdown at the foot of the screen grows up out of its chip, keeping its foot, centred on the
  chip as far as the screen lets it.
- Motion matches the island's own morph: it grows evenly from its source, with content held in
  place and uncovered.
- Something that shows in more than one place, such as a tray app's icon in the bar, the fold's
  peek and the row hanging from it, is carried between them as one thing: it flies from where it
  was to where it goes on the shape spring, and never shows in both.
- Something busy shows the energy border.
