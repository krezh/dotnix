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
- Sound going out is blue and coming in is mauve, on the dashboard, in the Sound panel and as they
  change.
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
- A field with little room collapses to its glyph on its own sunken square, 36 px or a row's 28, lit
  like a button (`InputView::collapsed`). Clicked, it opens to its width. With room for that before
  what is beside it, it opens in place, its left edge gliding on the strip pill's spring with the
  glyph riding on it, and stays open while it holds text. Without, it pops out as a dropdown's list
  does: a raised surface grows out of the square around it, over the panel, and folds back at a
  click anywhere else. The text stays, the square lit in the accent while it holds some and red-edged
  while that is wrong. One that sends opens around its button, whose glyph is the one that showed.
- What is currently selected uses `ui::selected_fill`, the gray. It marks a choice, not the pointer.
- A strip's picked tab is the same glass in that gray (`chosen_glass()`), its glyph or label white;
  on the top strip, while the dashboard's views are out, the picked view's glyph is accent blue. It
  glides to a new tab edge by edge, its leading edge ahead of its trailing one.
- A card (`card_surface()`, and a switch tile) is glass at rest on a darker fill, through `.card()`:
  a light tint fading down it, a fine rim and a shine along its top, over a crust layer, lifted off
  the panel by one even shadow its own size. No outline outside it.
- What a pop-up holds is lit straight on its piece of glass (`Layer::on_glass`): the same light from
  above and from its mark, with no fill, edge or shadow of its own, as the glass has those. Only a
  critical one keeps its red edge.
- A notification card (`Look::Layered`) is the same glass, lit more from above: its clear edge fades
  down it, over a deeper shadow, so it stands off the panel. What it lies over is hidden there
  (`Place::covers`), so nothing shows through it. No color lies behind its words: its mark alone
  carries its app's, and a critical one's edge is `CRITICAL`. Its title is `TEXT`, and what is over
  and under it `SUBTEXT0`. The edges of those folded behind it are flat, their glass each a little
  fainter.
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

## Tooltips

Every tooltip has the one shape `tooltip.rs` builds and `gpu/tooltip.rs` draws. There is no plain text
one, and a test fails when a name holds facts joined by `·`, `:` or `—`.

- It opens with a name: what is under the pointer, in strong white, after its glyph in the feature's
  color, or in gray while it is off. A button, tab or tray app that only needs its name stops there
  and has no glyph.
- How it stands is a pill at the right edge of that line: `Playing`, `3 low`, `Off`. A small fact about
  the whole, such as an age or a band, is a quiet note right after the name.
- Everything else is a row: a gray label, a bar, and what it is. Every row has all three, so the bars
  line up. Never join two facts in one value; the second goes at the right edge (`quiet`, `figure`, or
  `pill` for a state), and what has no room there on a quieter line under it (`detail`).
- The bar's color says how the value stands (green, yellow, red), or is the one its kind has
  everywhere, such as blue for sound going out. A level is drawn in that color too (`tinted`).
- One fact alone is one row with its label as the name (`Tooltip::fact`).
- Rows about something else stand a little apart (`apart`), and another account goes below a rule
  (`and`). How much is used of a limit is a meter (`Row::meter`), its track beside its percentage.
- A tooltip says what is there, not what clicking does.
- Text wraps and is never cut.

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
- A panel with nothing to show is one `Block::empty_panel` centred straight on the panel, under its
  header and any controls, never in a card. It keeps the notification list's width and height there.
  Only a titled card or tile that is one part of a panel holds its own, centred under its title.
- A panel never gets smaller than the least it can show, such as its empty state, so it does not
  shrink only to grow back as its last item goes.
- A search with nothing to list shows it across the whole room under the field, in place of the
  preview too.
- No visible scrollbars. Scrolling regions use soft edge fades (`components::edges`) instead.
- A screen of a tool that is still being read, or cannot be, says so in the same way
  (`molt::parts::reading` and `cannot`): its glyph, what is happening or could not be done, and why.

## Depth

- A strip's track is sunk into the panel, and what is picked in it stands up from the track. Both
  draw through `gpu::depth::Depth`: `Sunken` for a track, `Raised` for the picked pill on it, and
  `Proud` for a small tag. A dropdown beside a strip is as tall as it but raised glass, as every
  dropdown's chip is. Nothing draws its own shadows or light lines
  for this.
- A raised pill is chosen glass on a solid base, so the groove does not show through it. Its light
  along the top is the glass's own shine; it draws no second line.
- Dividers in a track are cut into it: a dark line with a light one beside it.
- What an open row holds is sunk into its card, and its buttons stand up from it as raised glass.
  The card's own dividers are cut in the same way as a track's.
- Every field to type in is sunk into its card (`blocks::surface::field`), 36 px tall, or 28 px in a
  row beside its buttons and 48 px over the launcher's, clipboard's and keybinds' results. Its edge
  lights in the accent while it is typed in. What it holds being turned down turns the edge red
  (`InputView::wrong`) until it is typed in again, with why in words nearby. The edges fade into each
  other, and the caret stands still.
- A small solid color, such as a check box or a color dot, is a `Depth::Bead`: lit along its top,
  over a small shadow.

## Settings in place

- Things of one kind, each with a few settings, are one-line rows in one card (`Block::Accordion`),
  each opening in place, one at a time. A closed row says how it stands at its end; the settings
  only show once it is open.
- What colors a row fills its check box, so a list with colors needs no second mark for them.
- Several values, or one of a few short ones, are picked from buttons side by side (`Block::Picks`);
  one of many from a dropdown. Colors are picked straight from dots (`Block::Swatches`).
- Choices that each need explaining are rows in one sunken list (`Share::Rows`), never a box each: the
  picked one is the strip's gray pill with a check, sliding to the next one picked. Where any number
  may be picked each row has a check box and nothing slides.
- Several questions asked together show one at a time, as tabs in a strip centered over the options,
  with a teal check after each one answered. One question alone has no tabs. The button past
  answering is at the left; what goes on or sends is at the right. A permission request's Deny and
  allow buttons stand the same way.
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
- What rests at the bar's right end splits off that end as a droplet; everything else splits off the
  end the config picks.
- Missed notifications are lines, each in its app's color, the newest on top and up to four with
  the count beside them past that. They rest faint at the end of the bar while nothing is missed,
  and stand in a droplet while something is. A critical one leads in `CRITICAL`, with a line of it
  round the droplet; do not disturb greys them and strikes them through.
- Springs do not overshoot, except a drop of the bar's glass popping out or knocking into the bar,
  which rings once as liquid does.
- Pop-ups are pieces of the island's own glass (`components::pieces`), with nothing behind them:
  one surface with one shadow and one edge, open between them to the eye and the pointer. The first
  is the bar grown into it. The next comes in at the top as the one there splits off below, a film
  holding on between the two until it lets go, and leaves by the one below melting back up into it.
  One leaving from further down melts into the one above it. At rest nothing joins them.
  None is wider than a notification (`pieces::WIDEST`): what it holds wraps, never growing it.
- Over a fullscreen window, where the bar is away, each piece comes up as a small drop at its own
  place and swells into it, and gathers back into a drop and sinks as it goes, whichever it is.
  Droplets kept there stay on top, the pieces below them.
- No more than three notifications show at once. One there is no room for gathers into a droplet that
  melts into the `+N more` below, as a droplet melts into the bar, and comes back out of it the same
  way. Those that come while others show come in one after another at the top, each moving the rest
  down by one; of more than three only the newest three do, the others counted right away. A critical one comes in at once, ahead of
  those still to come, which then come in below it. When several go while others stay or wait, whether their time is up or their app closes them, they go one after another from the
  top, so the column flows up and never closes to open again. What does not queue, such as the volume or a question, stands above them and always shows.
- A notification shows for as long as its app asks, counted from when it is out; one that leaves it
  to island shows longer the more lines it has. Its time holds while it waits in the count.
- In the list, a notification the user is done with slides off sideways, right and left in turn, and
  those below rise into its room once it is mostly out. In a folded group the next one comes forward from
  where its edge showed as it goes, rising, widening and brightening into its place while its words
  fade in, and each edge behind moves up one.
  One whose time is up rises and fades instead, and takes no turn.
  A front card taller than the next lends it its height until it is mostly out, so the list never
  cuts it off.
- The lock's parts hang from each other: the time leads and gives a little as it lands, and the date,
  the field and the rest are pulled along behind it. Out of the bar
  they fall together, never passing each other. Once there they stand still; only what is
  behind the glass goes on flowing.
- The login screen is the lock pouring out of the boot splash's square instead of the bar. The square
  stands on black just as the splash left it while the time comes in on it, then the glass pours over
  the screen, sides ahead and foot last. The time flies up and grows out of it, the date and the field
  go with it, and the wallpaper comes in inside the glass, never beside it. Logging in takes the glass
  up into the bar.
- A dropdown at the foot of the screen grows up out of its chip, keeping its foot, centred on the
  chip as far as the screen lets it.
- A panel opened from a droplet grows out of that droplet, over the bar, which stays put until the
  panel covers it, and closing it shrinks the panel back into the droplet.
- Motion matches the island's own morph: it grows evenly from its source, with content held in
  place and uncovered.
- Something that shows in more than one place, such as a tray app's icon in the bar, the fold's
  peek and the row hanging from it, is carried between them as one thing: it flies from where it
  was to where it goes on the shape spring, and never shows in both.
- Something busy shows the energy border.
