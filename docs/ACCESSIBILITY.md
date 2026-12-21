# Accessibility, checked

What was looked at on 2026-12-21 in the release build, how, what it showed and what was changed. The aim is WCAG 2.2
level AA in both themes. Only what was run is written here.

## How it was looked at

The release exe ran on a copy of an Episode 4 client with a scratch profile. A script read the page as it was drawn,
in the dark theme and then in the light one:

- **Text contrast**: every drawn piece of text, its colour (with the opacity of what it is in) against the colour
  under it; a gradient counts with its worst stop. 4.5:1 is asked, 3:1 from 24 px (or 18.66 px bold) up. Text of a
  switched-off control is left out, as the rule leaves it out.
- **Names**: every button, link, field, drop-down, tab, switch, menu row, option, dialog, grid, list and image has a
  name a screen reader can say.
- **Mouse-only controls**: anything drawn with a pointing hand that the keyboard cannot reach.
- **Edges**: the edge of each field and drop-down against the surface it is on (3:1 is asked of what shows a control).
- **The keyboard**, with real key presses: Tab pressed 70 times from the top of the window, and 40 times inside the
  record editor; where the focus was after each, and whether it was drawn.
- **Size of what is pressed**: every button, field, tab and menu row under 24 by 24 CSS pixels (WCAG 2.2, 2.5.8).
- **Window sizes**: the page drawn 1100 x 680, 1480 x 920 and 2560 x 1400 CSS pixels, each at a device scale of 1,
  1.25 and 1.5, in both themes: anything outside the window or cut by the box around it, and any text cut short
  with no tooltip that says it whole. The size and the scale were set in the page (the WebView's device emulation),
  not in Windows' display settings.

Screens read in both themes: Home, a client's Tables page, its Client folder, Settings, Find with results, Quick edit
with and without results, the Changes, Problems and References drawers, the item table (and with a row selected),
the record editor, Batch edit, Create new Item, the More menu, the filter builder, the Columns menu, the list's
notes, Grades, the database compare, and the Server, Databases, Effects and Patches pages.

## What it showed

| Check | Dark | Light |
|---|---|---|
| Text under the asked contrast | none (lowest 5.62:1) | none (lowest 4.54:1) |
| Controls without a name | 1 (below) | 1 (below) |
| Mouse-only controls | none | none |
| Tab order set by hand (`tabindex` above 0) | none | none |
| Focus drawn at each of 70 Tab stops | all but 1 (below) | all but 1 (below) |
| Buttons under 24 by 24 pixels | about 20 kinds (below) | the same |
| Outside the window or cut, at the 9 sizes | 2 buttons of one menu at 1100 x 680 (below) | the same |
| Record editor: focus stays inside for 40 Tabs, Escape gives it back to the table | yes | not repeated |
| Find: Tab stays in its box, Escape gives the focus back to where it was | yes | not repeated |
| Quick edit: Escape gives the focus back to its button; Tab closes it and goes on, as a drop-down list does | yes | not repeated |

The one dark-theme line the script flagged on Home (3.76:1) was a false alarm: the bright stop it counted is a glow
behind the figure at the right, not under the text.

Already there before this pass, and seen working: one polite live region for announcements, named landmarks
(`nav` "Studio", `main`, `aside` "Details", two tab lists), `lang="en"`, a gold ring on `:focus-visible`, the grid's
active cell drawn as an outlined cell with the row tinted and marked at its left edge, Tab leaving the grid at its
first and last column, and `prefers-reduced-motion` ending every transition and animation.

## What was wrong, and what was changed

1. **A drop-down showed the keyboard's focus only as a tint of its 1 px edge.** Its classes take the ring away, which
   is right for a box with a caret and wrong for a drop-down, which has none. A drop-down now keeps the 2 px ring
   (`select:focus-visible`, `src/styles/index.css`).
2. **The edge of a field was too faint**: 1.64:1 in the light theme and 2.35:1 in the dark one, and 1.39:1 for the
   record editor's boxes, where 3:1 is asked. Fields, drop-downs and the track of a switch that is off now take a
   stronger edge, `--color-edge` (3.5:1 on the card surface in both themes, 3.1:1 at the least), and a lighter one
   under the pointer. Other lines keep `line` and `line-strong`.
3. **The light theme's gold line was 2.95:1 on white** (the keyboard's ring and the active cell's outline).
   `--color-gold` in the light theme is now `#b87e00`, 3.5:1 on white. Gold text and gold fills have their own
   tokens and did not change.
4. **An icon beside a name was an image with an empty name** (ten places pass no label). It is now hidden from a
   screen reader there, and an image with its name where one is given (`IconSprite.tsx`).

5. **Buttons under 24 pixels.** The Columns panel's pin and move arrows were 16 by 16 and its Fit 23 by 17; a tab's
   close button 20 by 20; the client list's arrow 20 wide; the status line's Output, Jobs and client buttons 22 high;
   "Go to" in References 20 high; and some text buttons 16 to 23 high. All are 24 or more now. Left as they are: a
   text button inside a sentence ("Another kind"), the one-line folds on the Tables and Settings pages, and three
   search boxes whose drawn box is the taller frame around them.
6. **At 1100 x 680 the Columns panel ran under the table card's lower edge**: its last two buttons, "Fit all" and
   "Restore default", could not be reached. A panel under a toolbar button is now no taller than the room under it
   (`keepInside`, `src/features/table/common.ts`), and fits again when the window changes size.
7. **A database's name on the Databases page was cut short with no tooltip.** It has one now.

After the changes, in the rebuilt release exe: no text under the asked contrast, no control without a name, field
edges 3.50:1 (light) and 3.55:1 (dark), the focus drawn at all 70 Tab stops (in the grid as the active cell's
outline), nothing outside the window or cut at any of the 9 sizes on the table, the Columns panel and the record
editor, and none of the other panels (Create new, the filter builder, Grades, the database compare, Find, Quick
edit) losing a control at 1100 x 680.

`tests/ui/theme.test.ts` holds the edge and the gold line at 3:1 on `bg-0`, `bg-1` and `bg-2` in both themes, and the
rules above in the stylesheet; `tests/ui/layout.test.ts` holds the panel's room.

## What was not checked

- **A screen reader.** Neither Narrator nor NVDA was run; names and roles were read from the page, not heard.
- **Typing with an IME**, and text undo inside each field.
- **Windows' own 125% and 150% display scaling, and a real large display.** The sizes above were set in the page.
- **Windows' own contrast themes** (forced colours).
- **The world editor and the map views**: they are outside this work and were not read.
- **Every dialog.** The sound editor, the text editor, the model viewer, Review changes with changes in it, the
  patch and key dialogs and the format-change dialogs were not read by the script.
- **Differences shown by colour alone.** The script cannot judge this; the grid's changed cells, the database marks
  and the status badges carry a mark or a word as well, as seen in the screens above, but this was not gone through
  list by list.
