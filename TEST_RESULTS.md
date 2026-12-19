# Test results

What was run, on what, and what it gave. Only runs that happened are listed. Real client files are never written by
a test: each run below read them and worked on copies, in memory or in a scratch folder.

## 2026-12-18: every map of four clients (`--map-check`)

`data-studio.exe --map-check <client>\data.sah`, a debug build, on one PC. The clients are the four the real-data
tests use (Episodes 4, 5, 6 and 8).

| Client | Maps | Fields | Dungeons | Refused | Places | Saved unedited | Add 400 and take out | Move and move back | Exit |
|---|---|---|---|---|---|---|---|---|---|
| Episode 4 | 80 | 29 | 51 | 0 | 379,993 | 80 as before | 80 as before | 69 as before, 11 have no place | 0 |
| Episode 5 | 91 | 33 | 58 | 0 | 486,713 | 91 as before | 91 as before | 81 as before, 10 have no place | 0 |
| Episode 6 | 103 | 34 | 69 | 0 | 558,882 | 103 as before | 103 as before | 89 as before, 14 have no place | 0 |
| Episode 8 | 147 | 48 | 97 | 2 | 740,823 | 145 as before | 145 as before | 123 as before, 22 have no place | 1 |

- "As before": after the trial the copy is byte for byte the file.
- "Saved unedited": the map's bytes are saved to a scratch file and opened again, and the client's reader must take
  the saved file. This trial does not run the writer of edits (a value set to what it already holds is not written);
  the other two trials do.
- Every step of a trial is saved to a scratch file, flushed, and read back from the disk before it is checked (five
  saves a map). The first runs of the day tried the copies in memory only and gave the same numbers; the table is
  the run with the saves. No scratch folder was left behind.
- Each client took 4 to 8 seconds with the saves (2 to 3 in memory). The largest map holds 66,201 places in
  5,961,519 bytes.
- Episode 8's two refused maps are `146.wld` and `147.wld`: the one name of their music list is the byte 0x01, and the
  client's reader refuses a control byte in a name. The exit code 1 is theirs.
- `Login2.wld` reads as a dungeon of 688 bytes naming `DUN_LOGIN_N.dg`, in every client that has it.

Loose folders, the same day:

| Folder | Start | Maps | Read | Refused | Failed |
|---|---|---|---|---|---|
| An Episode 8 client's `world`, 146 maps | `ep8` | 146 | 146 | 0 | 0 |
| A client's extracted `world`, 147 maps | `ep6` | 147 | 145 | 2 (the control byte, as above) | 0 |
| A private server's `world`, 132 maps | `ep6` | 132 | 127 | 5: bytes after the last list | 0 |
| The same folder | no episode | 132 | 0 | 127 read by both rules, 5 as above | 0 |

Without an episode named, a loose map that both rules read is refused and the refusal says to name one. The five
maps with bytes after their last list are refused by both rules; see `ROADMAP.md`, gap 1.

The specification's names for these starts, the same day's last build:

| Start | On | Result |
|---|---|---|
| `--inspect`, `--validate` | `18.wld` of Episode 6, extracted | what it holds (a field, 8,595 places); no trial; exit 0 |
| `--validate` | the first 5,000 bytes of that file | refused in the reader's words; exit 1 |
| `--roundtrip` | the same map; then all 103 of the Episode 6 client | the unchanged save alone: ok, 103 of 103; exit 0; 0.8 s |
| `--test-structural` | the same map; then the client | the 400 buildings alone: ok, 103 of 103; exit 0; 3.6 s |
| `--test-all` | the Episode 6 client | as `--map-check`: 103 maps, all three trials; exit 0; 5.4 s |
| `--inspect` with no path | | the usage line; exit 2 |

## 2026-12-18: the suites

| Run | Result |
|---|---|
| `cargo test --workspace`, no real data | 45 suites: 2,757 passed, 0 failed, 65 ignored (2,748 before this day's changes) |
| `cargo tauri build --no-bundle` (the release build) | made in 3 minutes 26 seconds; the program started and opened an Episode 6 client; its `--test-all` on the four clients gave the table above in 4 to 7 seconds each |
| The map reader's and writer's tests on the four real clients (`STUDIO_LEGACY_SAMPLES`), `cargo test -p studio-art world` | 93 passed, 0 failed |
| The program's own tests on the four real clients (run before the reviews' changes) | 1,026 passed, 3 failed |
| `npm run test:ui` | 1,236 passed, 0 failed |
| `cargo clippy --workspace --all-targets`, `cargo fmt --all --check`, `npm run typecheck`, `npm run build` | clean |

The three that failed compare the sample clients with counts written into the tests: Episode 6's index holds 40,122
entries where 40,121 are expected, its item list gives 50 rows where 47 are expected, and Episode 8 has no extracted
folder beside it. The sample client's files were last changed three days before the run; none of the three tests
touches a map.

A drag of each handle, the same build, the client map's 3D view (Game picture), ladder object 1 of map 18, with the
mouse pressed, moved in twelve steps and let go:

| Step | Position | Yaw | Edits |
|---|---|---|---|
| Before | 187.6, 23.5, 333.6 | -149.6° | No edits |
| The middle handle dragged 80 pixels right | 292.74, 23.5, 247.58 | -149.6° | 1 edit |
| A quarter of the ring dragged | the same | -62.2° | 2 edits |
| The top handle dragged 40 pixels up | 292.74, 126.46, 247.58 | -62.2° | 3 edits |
| Undo, three times | back through each, to 187.6, 23.5, 333.6 and -149.6° | | 2, 1, none |
| Redo, three times | forward through each, to 292.74, 126.46, 247.58 and -62.2° | | 1, 2, 3 |

After them the server map's ladder 1 read 292.7411, 126.46077, 247.57758: it followed the move and the lift.

The pictures: the field (map 18) draws its ground, textures and placed things in the Studio picture. The dungeon
(map 3) draws its placed models in both pictures, and its layout file `R1_Dun1_1F.dg` is not drawn in the Studio
picture; the notice there said no model was drawn and now says what is. In the Game picture, saved to a file by its
own "Save picture", the dungeon is drawn but from the opening camera the fog hides all but the nearest rooms.

## 2026-12-18: the reviews

Two rounds, each by a reviewer of the Rust and one of the page's code who had not seen the work before.

| Round | Rust | Page |
|---|---|---|
| 1 | 1 high: a save over a file that was there replaced it before the new file was checked. Put right: the new file is checked under another name first | no critical or high; 3 medium, put right |
| 2 | no critical or high; 2 medium, put right: the "save" trial said it ran the writer and did not, and could fail on a number that is not finite | no critical or high; 4 medium, put right (below) |

Round 2's four on the page, each with a test now: a move of both halves that the server refuses gives back what Redo
could make again; a Redo of both halves that the file refuses is not listed as a typed edit; an edit typed and taken
back after an Undo of both halves is made again first, and the older gesture does not come back under it; and the
Redo button is drawn again right after a step of both halves (run on the program: Undo, then Redo, in the Map view
and in the Edit view without leaving either, the button there each time).

Left as they are, all low: a save's label files are written after the map and are not opened again; "opened again"
reads through the system's file cache, not the disk's surface; one test only looks for the save's check in the
source text; the Redo buttons leave the page when nothing is left, which drops the keyboard's place.

## 2026-12-18: a place's position and yaw typed in its card (the program, run for real)

A debug build on the Episode 6 client, map 18 (a field of extent 1024), the 3D page, the Studio picture, with a
profile folder of its own. Nothing was saved.

| Step | What the page showed |
|---|---|
| A client NPC chosen | the card with X, Y, Z: 848.96, 3.64, 660.45; no yaw, as an NPC has no facing |
| X typed as 850, Enter | position 850, 3.64, 660.45; "1 edit of the client's map" |
| Z typed as `abc`, Enter | the field marked wrong, nothing kept; Escape put 660.45 back |
| Y typed as 5.5, the field left | position 850, 5.5, 660.45; "2 edits" |
| Undo, twice | 850, 3.64, 660.45, then 848.96, 3.64, 660.45 and "No edits" |
| A moving building chosen, yaw typed as 90, Enter | forward 0, 0, 1 became 1, 0, 0; its handle turned; "1 edit" |
| Undo | forward 0, 0, 1, yaw 0, "No edits" |

After a review the card was changed (a typed value is no longer dropped while an earlier one is being kept), and
the same build and map were run again:

| Step | What the page showed |
|---|---|
| Another client NPC chosen (row 42) | X, Y, Z: 853.09, 2, 803.14 |
| X typed as 860 and Y as 5, one straight after the other | 860, 5, 803.14; "2 edits of the client's map" |
| X typed as 860 again, Z as 803.14 again | still "2 edits" |
| Z typed as `abc` | the field marked wrong and says why; Enter kept nothing; Escape put 803.14 back |
| Z typed as 810, not entered, then another NPC clicked | "3 edits"; the other NPC unchanged; row 42 chosen again shows 860, 5, 810 |
| Undo, three times | "2 edits", "1 edit", "No edits"; 853.09, 2, 803.14 |

After a second review (a value the map refuses comes back to its field; a number too large for the file is marked),
once more: X typed as `1e39` was marked wrong and Enter kept nothing; X typed as 861.5 gave "1 edit" and Undo put
853.09 back.

Not run: a save of a typed value into a client, the same card on a dungeon map, and a typed value the map refuses
(none could be made to happen; the field's return of its text is read from the code only).

## 2026-12-18: the first milestone's list, on the program (run for real)

A debug build on the Episode 6 client with a profile folder of its own, driven through its own page and its own
Windows file dialogs. The client's `data.sah` (by SHA-256) and `data.saf` (by size and time) were the same after the
run as before it.

Undo and redo of a client edit, map 18, the 3D page, a client NPC (row 10):

| Step | What the page showed |
|---|---|
| X typed as 880, Y as 5 | "2 edits of the client's map"; no Redo button before any Undo |
| Undo (button) | "1 edit", Y back to 2; a Redo button appears |
| Redo (button) | "2 edits", Y 5; the Redo button goes |
| Undo twice, Redo twice | "No edits" and the first values; then 880 and 5 again, in that order |
| Undo, then Z typed as 660 | the new edit kept; the Redo button goes (what was taken back cannot be made again) |
| Ctrl+Z, Ctrl+Y, Ctrl+Z, Ctrl+Shift+Z on the picture | the last edit taken back and made again, twice |
| Ctrl+Y with nothing taken back | nothing changes |

A building moved, turned, copied and deleted, then saved and opened again (row 164, `f_r1_ministone_04.smod`, at
893.2, 6.98, 558.34, facing 0, 0, 1):

| Step | What the page showed |
|---|---|
| X typed as 895 | "1 edit"; 895, 6.98, 558.34 |
| Yaw typed as 90 | "2 edits"; forward 1, 0, 0 |
| Duplicate | "3 edits"; Buildings 197 became 198 |
| Delete | "4 edits"; Buildings 197 |
| Undo, Undo | 198, then 197 |
| Redo, Redo | 198, then 197; the Redo button goes after the second |
| Undo | "3 edits", 198 buildings: the move, the turn and the copy are kept |
| Client map, Edit, **Save as…**, a scratch file named in the Windows dialog | "world\\18.wld is saved as …\\18-edited.wld", and that the file was opened again and is the one saved |
| `--map-check` on the saved file, `ep6` | a field, 8,595 places, 198 buildings, the three trials as before, exit 0 |
| **Extracted folder**, a scratch folder holding the saved file as `world\\18.wld`, Episode 4, 5 or 6 | the folder opens with one map |
| That map opened, Edit view | "No edits"; Buildings 198; row 164 reads 895, 6.9752293, 558.34296, forward 1, 0, 0; the copy is row 197 at 897, 7.3949337, 558.34296, facing the same way |

Also on this run: map 3 of the client reads as "DUN dungeon" and its Map view draws; the client map's Edit, Map and
3D views each took back the copy with Undo (198 to 197 buildings) and made it again with Redo.

After two reviews the save was changed (the new file is read again and checked before it takes a file's place, so a
file already there is never replaced by one that failed), and the day's last build was run once more: a ladder
object stepped east, **Save as…** to a new scratch file gave "world\\18.wld is saved as …\\18-final.wld. Before it
took its place the new file was opened again: it holds the saved bytes, and reads as the file it is."; the file
passes `--map-check` (exit 0) and holds the object's new X (188.60466) and no longer the old one; the client's
files were again unchanged.

A gesture of both halves (a ladder's object on the client map with its ladder on the server map), the same build,
map 18, the client map's Map view; the server ladder's X is read from the server map's Table view:

| Step | Client map | Server ladder 1, X |
|---|---|---|
| Ladder object 1 chosen | at 187.6, 23.5, 333.6; "No edits" | 187.60466 |
| Arrow right (one step east) | "1 edit"; at 188.6 | 188.60466 |
| Undo | "No edits"; a Redo button appears | 187.60466 |
| Redo | "1 edit"; the Redo button goes | 188.60466 |
| Undo | "No edits" | 187.60466 |
| The same step, then Undo, Redo, Undo in the Edit view | the same three | 187.60466, 188.60466, 187.60466 |

This run found a fault that was there before the day's work: Undo of such a gesture took back the client's half
only and left the server's ladder moved (three such steps left it at 190.60466 with the client's object at 187.6).
The gesture was never found again in the tab's list, because each edit gets what its row held filled in after the
gesture is written down. It is put right in the one place both are compared, and the table above is the run after.

Not run: a drag of a move handle or the turn ring (the move and the turn above were typed); a save into the client's
change list; a dungeon's 3D picture; Redo in the terrain panel; the list of a map's placed things, which is on
another branch and is not in this build.

One thing went wrong in the run and is said here: the first try at the folder dialog pressed "Select Folder" with
the dialog's own starting folder, so the program opened the PC's Documents folder as a client folder. It read file
names and sizes there, wrote nothing to it (no file in its top two levels is newer than the run), and its tab was closed at once.
The episode question that follows a folder's choice does not name the folder, which is why it was not seen sooner.

## 2026-12-18: the list of everything placed on a map (the program, run for real)

A debug build on the Episode 8 client, the 3D page, the Studio picture, with a profile folder of its own, driven
over the webview's DevTools port. Nothing was edited or saved. Map 1 is the largest map of the four clients (a field,
66,201 places in its placement lists); map 81 is a dungeon (10,245).

Map 1, the field. The list holds 67,826 things: the client's 66,983 in 17 kinds and the server's 843 rows that have
a place, in 6 kinds.

| Step | What the page showed |
|---|---|
| "Placed on the map" pressed | the list beside the picture, "67,826 placed", Buildings first |
| `portal` typed | "7 of 67,826 placed": 6 buildings and 1 shape whose file holds the word |
| `HOUSE01` typed | "19 of 67,826 placed": the case does not count |
| The kind "NPCs (server)" chosen | "252 of 67,826 placed", the NPCs by their names |
| A text no name holds | "0 of 67,826 placed", "Nothing is left by this filter." |
| The row of building 9 clicked (the buildings' dots are switched off) | the client's card of Buildings, row 9, with X, Y, Z and yaw to type; the row marked |
| Its "Look at it" | the camera on the building, its handles in the middle of the picture |
| The row of client NPC 20 clicked twice | its card, the row marked, the camera on it |
| The card closed, the list scrolled to its top, the NPC clicked in the picture | its card again; the list went to its row (1,735,054 pixels down) and marked it |
| The row of server NPC 5 clicked | the panel "NPC 5", the client's card gone, the row marked |
| Its "Look at it" | the camera on the NPC, its mark gold |
| Another server NPC clicked in the picture | the panel "NPC 74"; the list went to its row and marked it |
| The kind changed while the chosen place is not of it | the list at its top |
| The whole list scrolled, 300 frames | a frame took 6.7 ms in the middle, 10.9 ms at the 95th of 100, 16.9 ms at most; never a frame without rows; 641 elements in the list at most, for 67,849 lines (before the review's changes: 9.2, 14 and 20.7 ms, 696 elements) |
| One letter typed over all 67,826 names | two frames drawn 31.5 ms after the key |
| The pointer moved over the picture, the list open and closed (on map 81) | the same frame times (1.7 ms in the middle) |
| Tab from the kind field, then Arrow down | the list has the focus; the row after the one chosen is chosen, and it is the row named to a screen reader |
| End, Home, Arrow down in the list | the last of the 67,849 lines chosen (server named area 67, its panel shown), then building 0 with its card, then building 1 |

Map 81, the dungeon. The list holds 10,505 things.

| Step | What the page showed |
|---|---|
| The map opened | the list open as it was left, "10,505 placed" |
| `door` typed | "0 of 10,505 placed" |
| The kind "Portals (client)" chosen | "9 of 10,505 placed", each portal with the map it leads to |
| `StreetObj` typed, the row of building 3 clicked | "31 of 10,505 placed"; the client's card of Buildings, row 3, with X, Y, Z and yaw; the row marked |
| The row clicked twice | the camera on the building, its handles in the middle |
| The row of client NPC 12 clicked twice, the card closed, the list at its top, the NPC clicked in the picture | its card again; the list went to its row and marked it |
| The row of server monster area 4 clicked, then its "Look at it" | the panel "Monster area 4", the row marked, the camera on the area |
| A row clicked, then Arrow down twice, Arrow up, End, Home, Arrow up | the list has the focus; rows 13, 14, 13, the last (34), the first (0), and 0 again, each with its card |
| Enter | the camera on the row chosen |
| "All like this" (35 chosen), then a row clicked | "1 chosen": the many are let go, as a click in the picture lets them go |

The steps on map 1 were run before a review; the review's changes (the many chosen let go, the list as one stop of
the Tab key with its keys, a new filter read from its top) were then run on map 81 as above, and on map 1 again: the
keys, the scroll, a server NPC's row clicked and looked at, and another NPC clicked in the picture with the list
following.

Two reviews of the change were made. The first found one fault of weight: a row chosen in the list left the many
chosen by Ctrl+click as they were, so the tools would have acted on them and not on the row shown. The second, of
the changed code, found none of weight. Its smaller points that were taken (the row named to a screen reader is one
that is drawn, "Look at it" leaves the focus in the list, the words for an empty list stand outside it, the many are
kept when a server row cannot be chosen yet) were made after it and run on map 1: an empty filter, a row clicked,
its "Look at it" (the focus stayed in the list), "All like this" (259 chosen) then a row clicked ("1 chosen"), and
a place clicked in the picture with the list following. They were not reviewed again.

The suites after this change:

| Run | Result |
|---|---|
| `npm run test:ui` | 1,240 passed, 0 failed (6 new: the list's kinds, filter, lines and key steps, and its wiring read from the page) |
| `npm run typecheck`, `npm run build` | clean |
| `cargo fmt --all --check`, `cargo clippy --workspace --all-targets` | clean (no Rust was changed) |

Not run: the list beside the Game picture (the picture is drawn behind the window and is not in a screenshot of the
page; that it keeps its place when the list opens is read from the code), a screen reader, a list on a map with no
`.svmap`, which opens on the `.wld` page and has no list, and `cargo test`.

## 2026-12-18: the workspace (the program, run for real)

Section 7 of the specification. The debug build of the studio with a scratch profile, an Episode 6 client, map 18
(8,875 placed things), the Studio picture unless a row says the Game picture. The client's folder was listed before
the first save and after the last: the same, file for file. What is met and what is not is in `ACCEPTANCE.md`.

| Done | Seen |
|---|---|
| Every item of File, Edit, View, Tools, World, Build, Window and Help listed and run | each ran, or was off with its reason in words |
| Ctrl+Shift+P, "walls", Enter | the Walls window opened, the focus back on the map; "undo" with nothing to undo: "No command that can be run now has these words." |
| Toolbar Save with one client edit; Ctrl+S with one server edit | `world\18.wld` and `18.svmap` saved into the change list, "All saved" |
| Snap off, Arrow right on a building at x 743.72; Snap on, Arrow right | 744.72; then 745; each undone |
| A star on two assets, the Favorites tab, one placed with a click on the ground, Undo | "2 of 545"; Objects 8,876 and the step named in History; 8,875 |
| History: "Before these edits" clicked, then the step | the place back at 187.6, then at 188.6 again |
| The pointer over the map | Coordinates follow it ("512.0, -1.6, 398.0") |
| A right click on empty ground; on an NPC, then Duplicate from its menu, Undo | every edit item off; the NPC chosen, NPCs 48 to 49, then 48 |
| The Game picture, the right dock made wider | the native picture exactly inside the viewport, following the dock; "FPS not reported" |
| The History tab dragged over the viewport's right part, Output onto the left dock's tabs, Favorites to the middle | docked right, docked left, floating; a click without a pull still chooses the tab |
| A dock's edge dragged; the layout saved as "Wide outliner", reset, used again; the page loaded again | sizes and places as left; the saved layout still offered |
| "712.5" typed in Details without Enter, then F11 and back | the text still there, saved when the field was left |
| "71x" typed, then Window, Details (to close it) | refused, the panel stays with "is not a number" |
| "713.25" typed, then "Float over the viewport" | saved first, then the panel floated; two Undos, "All saved" |
| The Validation tab; a click on a warning | "6 warnings"; "NPC type 7 id 927" chosen in Details |
| The layer "Buildings" switched from the outliner and from View | both ways, in both places |
| Edit, Settings…; "font" typed; "fontzzz"; Escape | one group of six; "No settings match…"; all six again |
| A building chosen: Materials and References | 37 textures, each "in the client"; "in 8 maps"; a tree: 3 textures, "7 rows", "in 5 maps" |
| "Choose all that are shown" for that tree, its layer hidden, then shown | 1 chosen; 7 chosen |
| Help, "Keys of the 3D map": Change on the Move tool, G | the row shows G; Tools menu "Move  G"; on the map W does nothing, G chooses Move |
| Change on the Rotate tool, G; then Escape; then Change, F11 | "G is the key of “The Move tool”…"; the old key kept; "F11 is the studio's key for…", no fullscreen |
| Change on Copy, Ctrl+Shift+K; "Back to W"; "Reset all" | the Edit menu shows it; W moves again; the store empty |
| View, "Two views"; an NPC looked at; a click on it in the edited view, a click in the view from above | the perspective beside "From above"; chosen by the first click, unchanged by the second |
| Arrow right with two views, Undo; "Four views"; a click on the NPC | 709.958 to 710.958 and back; "From above", "Front", "Side" drawn; the NPC chosen |
| The Game picture with the View menu open | "Two views" off: "The game's own picture has one view only…" |
| A monster area stepped and saved, the workspace with no window open | the red mark "Not walked since monster areas changed", gone after "I walked it" |

Two rounds of review were made of the whole, and a third of the fixes. The first found one fault of weight: a panel
taken off the page (F11, a close, a move, another tab) lost what was typed in it. Panels now stay on the page behind
their dock's other tabs, and a change that takes one away saves what is typed first, or is refused. The same review
pointed out that the window keeps the browser's own drag for dropped files, so a tab is now dragged by the pointer.
The second found one: with a dialog open, the keys still acted on the map behind it. Seen in the program first (the
keys dialog open, Arrow right: the chosen NPC went from 709.958 to 710.958), put right, and run again: Arrow right,
Delete and Ctrl+Z with the dialog open changed nothing; with it closed the arrow stepped again. Its smaller points
that were taken and run: a layout change made after a wait starts from the layout as it is then, a tab's drag ends
when the system takes it away or the window loses the keys, a floating window is put back inside its box, the
focus goes back to the map after a window closes and after F11, the dock's menu button closes its own menu, one
stored key that cannot be had costs that key and not the others, a box being drawn stays when the pointer crosses a
view that only shows.

The third, of those fixes, found the same missing check in the key handler of the older `.wld` 3D page; it is added
there by reading only, since no dialog was found that opens over that page while its map has the keys. Taken from
it as well and run: a gesture whose button is let go under a dialog is let go and not made, a layout change asked
for by an older picture of the page starts from the layout as it is, the docked validation list says "Checking
again…" and cannot be clicked until the new check answers. Three rounds is where the reviews stop; what the third
named and was left is under "Known and left".

One fault was found by the runs and not by a review. With a client place chosen and steps in both halves' histories,
one Ctrl+Z on the map took back the client's edit and a step of the server map as well: the table editor that shows
the page listens for the same key on the window. Seen in the program (a building stepped from 744.72 to 745.72,
Ctrl+Z: 744.72 again, and the saved server map "Not saved" with one step taken back). Ctrl+Z and Ctrl+Y on the map
are now the toolbar's Undo and Redo, one step of the half changed last, and the key stops there. Run again: the
building stepped, Ctrl+Z, Ctrl+Y, Ctrl+Z, with the server map "All saved" throughout; an NPC of the server map
stepped, Ctrl+Z, Ctrl+Y, Ctrl+Z, with the client's history unchanged throughout; a monster area drawn by a drag (84
to 85) and taken back by Ctrl+Z (84, "All saved"). This fault was older than the workspace.

| Run | Result |
|---|---|
| `npm run test:ui` | 1,287 passed, 0 failed (42 in eight new files: the layout's rules and store, the command search, the menus, the keys and their store, the views' boxes, the inspector's lists, favourites, the history's steps, the settings search, the picture's numbers) |
| `npm run typecheck`, `npm run build` | clean |

Not run: a drag of a tab by a real mouse (the pointer was driven through the debugging port); touch or pen; a
screen reader; the workspace with two maps open at once; a brush stroke that crosses a view that only shows; the
Rust suites (no Rust was changed for this). Known and left: with numbers lock off the number pad's arrows no
longer step a place; Shift held with Delete or with Ctrl+C no longer acts; monsters far from the edited camera are
missing in the other views; panels behind a tab keep working while hidden; the studio's dialogs do not take the
focus or hold the Tab key inside them, so Enter on a button behind one still presses it; with two maps open, each
keeps its own picture of the layout and the one changed last is the one kept; a floating window pushed inside its
box stays where it was pushed when the box grows again.

## 2026-12-18: the safe save of a client's map, both ways of saving

Every save of an old client's `.wld` now goes through the specification's save steps (section 6), for **Save as…**
to a file and for **Save** into the client's change list: `ACCEPTANCE.md`, "The safe save", has the steps one by one.
Before this work the change list's copy was not opened again, no `.orig` or `.bak` was kept, a held file was not
tried again, and a stopped save offered nothing.

### The failures of the specification's test case H, as Rust tests

Each asserts that the file holds the bytes it held and that nothing is left beside it.

| The failure | The test | Where |
|---|---|---|
| The target is held by another program | `a_file_another_program_holds_is_left_as_it_is_and_saved_once_it_is_let_go` (a real handle, two ways of holding); `a_save_as_over_a_file_another_program_holds_changes_nothing_and_says_so` | `extract.rs`; `map_edit_save_tests.rs` |
| The replacement fails | `a_replacement_that_fails_every_try_leaves_the_file_and_no_backup`; `a_file_that_fails_in_its_place_gives_the_place_back`; `a_save_into_the_change_list_that_stages_nothing_takes_its_backups_back` | `extract.rs`; `map_edit_save_tests.rs` |
| The staged data is not a map | `a_new_file_that_fails_its_check_takes_no_files_place_and_leaves_nothing`; `a_new_file_that_does_not_pass_never_reaches_the_backups`; `a_staged_copy_that_fails_its_check_stages_nothing_and_leaves_nothing`; `a_staged_copy_that_fails_read_through_the_list_leaves_the_list_as_it_was` (an earlier staged save of the map stays the list's) | `extract.rs`; `map_edit_save_tests.rs` |
| The save is interrupted, its temporary file there at the next start | `what_a_stopped_save_left_is_found_and_removed_and_the_file_is_whole`; `a_save_the_program_did_not_end_leaves_its_edits_and_the_next_start_offers_them` (both ways; not while a save runs) | `extract.rs`; `map_edit_save_tests.rs` |
| A retry that succeeds | `a_replacement_that_passes_on_a_later_try_saves_the_file` (the third try) | `extract.rs` |

Beside them: `a_kept_save_makes_the_orig_once_and_the_bak_each_time`, `a_kept_save_is_taken_back_with_its_backups`,
`a_failure_no_other_try_gets_past_is_said_at_once_and_as_it_is` (`extract.rs`);
`a_save_as_over_a_file_keeps_the_orig_once_and_the_bak_each_time`,
`a_save_into_the_change_list_keeps_the_orig_and_the_bak_in_the_work_folder` (`map_edit_save_tests.rs`);
`save_as_with_a_label_file_that_cannot_be_written_leaves_every_file_as_it_was` (`map_edit_labels_tests.rs`: each of
two label files held in turn, the map never touched); and on the page, the kept edits brought back as the tab's own
and never over a tab's edits (`tests/ui/legacyMapEdit.test.ts`).

The stopped save in the Rust tests is made by hand (the kept edits left on the disk, half a file under the temporary
name). A save stopped for real is in the program run below.

### The program, run for real

The debug build of the final code, a copy of it started with a profile of its own, on the Episode 6 sample client,
map 18 (`world\18.wld`), **Client map → Edit**, building row 0. Every file written was in a scratch folder or in
that profile. The real buttons and the Windows save dialog were used.

**Save as…**

| Step | What was done | What was there after |
|---|---|---|
| 1 | X 270.09695 → 271.5, Save as to a new file `18.wld` | `18.wld` (SHA-256 `9c33499a…`), nothing beside it |
| 2 | Y 16.769999 → 17.25, Save as over it (the replace question answered Yes) | `18.wld` `d481da6e…`; `18.wld.orig` and `18.wld.bak` both `9c33499a…`; the message names both, the `.orig` "(made now)" |
| | `data-studio.exe --test-all <the file> ep6` | 1 map, the add, move and save trials ok, 0 refused, exit code 0 |
| 3 | Z 237.12646 → 238.75, Save as over it again | `18.wld` `791542ec…`; `.orig` still `9c33499a…`; `.bak` `d481da6e…` (the save before) |
| | `--test-all` again | 0 refused |

**Save (into the change list)**

| Step | What was done | What was there after, in the profile's folder for the client |
|---|---|---|
| 4 | Save | `changes\0.copy` `791542ec…`; `map-backups\af5353ac-18.wld.orig` and `.bak` both `e35b49b3…` (the client's own file); `map-saves` empty; the message says the copy was opened again before the list named it and once more through the list, and names both backups |
| 5 | X 271.5 → 272.25, Save | `changes\1.copy` `83bc55f0…` (the first copy gone); `.orig` still `e35b49b3…`; `.bak` `791542ec…` (the save before); the message says the `.orig` was "made by an earlier save, and left as it is" |

**A Save as stopped for real**

| Step | What was done | What was there after |
|---|---|---|
| 6 | Y 17.25 → 18.5. Another handle held `18.wld` open, so the new file could not take its place; Save as over it; the program's process was ended when the save's temporary file was on the disk | `18.wld` whole and old (`791542ec…`); `18.wld.1MFhyP.saving` (1,187,147 bytes); `.orig` `9c33499a…`; `.bak` `791542ec…` (moved on to the file as it is, `QUESTIONS.md` question 3); in the profile, `map-saves\af5353ac-18.wld.json` with the one edit |
| 7 | The program started again, map 18, Edit | No error. The view says a save of `world\18.wld` did not end well, that the file "does not hold the saved map: that save put nothing in its place", that "the unfinished file the save left beside it was removed", and that the 1 edit was kept, with **Bring the edits back** and **Drop them**. The temporary file was gone |
| 8 | Bring the edits back | "1 edit, not saved"; row 0 shows 272.25, 18.5, 238.75; `map-saves` empty |
| 9 | Save as over the file | `18.wld` `bc365993…`; `.bak` `791542ec…`; `.orig` `9c33499a…`; `--test-all`: 0 refused |

The real client before and after the run: `data.sah` SHA-256 `253e0c9c2eda260cf649aec4fbf4e27f4de20b4ac049b12e5466176ae7fba867`
both times; `data.saf` 4,604,836,912 bytes, changed 2026-12-15 06:43:24, both times.

An earlier run of the same steps, on the build before the reviews, gave the same files and showed one fault: the
view asked twice at once what the stopped save had left, both removed the same temporary file, and the one that
came second showed an error. It was fixed (a file already gone is no failure) and did not show in the run above.

### The reviews

Two rounds, each by a fresh Rust reviewer and a fresh reviewer of silent failures, on the diff.

Round 1 found four faults of weight, all fixed with a test each:

- what a stopped save left could be asked while a save was running, and would have removed that save's temporary
  file (now nothing is said or removed while a save runs for the client);
- **Bring the edits back** looked at the tab's edits when drawn, not when it acted (now in turn, and a tab with
  edits of its own keeps them);
- a save into the change list whose last look through the list failed left the change staged (now the list is
  written as it was again, a staged save it would have replaced stays, and the backups are taken back);
- a Save as wrote its label files after the map, unchecked and with no way back (now first, each as the map is, and
  put back when a later file of the save fails).

Its smaller points taken with them: the new file is written and checked before the `.bak` moves on; a file that
could not be put right keeps the save's edits on the disk; kept edits that could not be removed are said in the
save's message; a temporary file is known by its exact shape; only a held file is tried again.

Round 2, on the new diff, found nothing critical or high from either reviewer. Five of its smaller points were taken
afterwards and were not reviewed again: the words of a file that is refused five times name a read-only file too;
the kept edits are offered also when the folder of the save cannot be looked through; backups stay when the list
could not be written back; the offer's words cover each way a save can leave its edits; the same edits take the
kept ones over only for the same target.

Left as they are, from round 2: a Save as stopped after its label files and before its map leaves new label files
beside the old map (each with its `.bak`), and the offer does not name them; a stopped save into the change list
leaves its temporary file in the studio's work folder; a failed save that cannot remove its kept edits only logs it
(the next save says so and the Edit view offers them); bringing kept edits back clears the tab's Redo.

### The suites, on the final code

| Run | Result |
|---|---|
| `cargo test --workspace --no-fail-fast` with the four real clients (`STUDIO_LEGACY_SAMPLES`, `STUDIO_REQUIRE_REAL_DATA=1`) | 45 suites: 2,768 passed, 6 failed, 65 ignored. The crate the checked write is in: 449 passed, 0 failed. The program's own tests: 1,039 passed, 3 failed |
| `cargo test -p data-studio --lib -- map_edit refresh_follow` | 60 passed, 0 failed |
| `cargo test -p studio-sah --lib archive::extract` | 11 passed, 0 failed |
| `cargo clippy --workspace --all-targets`, `cargo fmt --all --check` | clean |
| `npm run test:ui` | 1,287 passed, 0 failed |
| `npm run typecheck`, `npm run build` | clean |

The six that failed all compare the sample clients' own files with what is written into the tests, and none is in
code this work changed. Three are the program's, the same three as in "The suites" above (Episode 6's index count,
its item rows, no extracted folder beside Episode 8). Three are in the crates for models and tables, which were not
run on the real clients before: two stop at one mesh of the samples (`Character\Elf\3DC\elmr_constan_upper.3dc`),
one does not find a weapon list it expects in a sample. Whether those three failed before this day was not checked.

Three source-text assertions that named the old save call were moved to the new one
(`tests/ui/legacyGameView.test.ts`, `tests/ui/legacyMapEdit.test.ts`, `refresh_follow_tests.rs`).

Not run: a save into the change list stopped for real in the program (its offer is proven by the Rust test only,
since no file of that save can be held from outside to stop it at a known step); a failure of the look through the
list in the program (the Rust test makes it); the case where a file can be neither replaced nor put back (no test
makes a disk fail twice); a disk that is full in the program; "save the client" after these saves.

## 2026-12-19: the camera and the viewport (the program, run for real)

Section 8 of the specification. The debug build of the studio with a scratch profile, an Episode 6 client, map 18 (a
field, 8,875 placed things) and map 11 (a dungeon), the Studio picture unless a row says otherwise. Every edit was
undone or put back; the saves made were into the scratch profile's change list and into scratch folders, and the
copies there were compared by hash. What is met and what is not is in `ACCEPTANCE.md`.

| Done | Seen |
|---|---|
| View menu: Orthographic, then Top, Bottom, Front, Back, Left and Right view | each named in the status bar ("Top (orthographic)"), the looked-at point 512, -10.54, 575.21 the same for all six; the top, front and right pictures looked at |
| A click in the top view where an ambient sound is drawn | that sound chosen (its mark 2 pixels from the click) |
| The wheel in an orthographic view | the picture's half height 621.91, 396.54, 161.22 |
| Orthographic, then Perspective | the same picture |
| A client sound dragged by its ground handle in the top view, 100 by 50 pixels | 913.69, 918.89 to 915.92, 920: exact for the picture's size; Ctrl+Z put it back |
| A server NPC dragged in the top view | whole steps (50 pixels, 3 steps); undone |
| The turn ring in the top view and in perspective, the same drag | the NPC's angle 2.1781707 to 1.0834438 in both; undone |
| The middle button dragged 100 pixels | the map 6.69 steps with the pointer (orthographic); 2.41 steps in perspective |
| Alt with the left button on empty ground, and with an NPC chosen | the view turns; the NPC stays on its pixel and, in perspective, 33.92 steps away |
| Right button with W; with E; with Q; E alone | forward; up; down 4.3 steps in 0.6 s; the Rotate tool chosen, the camera still |
| The wheel with the right button held; Camera faster, slower, as at first | speed 1 to 1.95, the status bar "2×"; then back to "1×" |
| Walk on the ground, from a view straight down | eyes at 3.7 over ground at 2.0, looking ahead; W walks 8 steps a second; E does nothing; over a hill the ground 1.91, 3.42, 11.20 with the eyes 1.7 above each; "Walking" in the status bar |
| The Game picture chosen from a top view | back to "Perspective"; Orthographic and the six views off: "The game's own picture is a perspective one: choose the studio's picture for this view" |
| Four views with the edited one a top view; a click on an NPC in its quarter, a drag of 40 pixels | the NPC chosen; 736.31 to 742.45 (6.14 steps for a quarter 250 pixels high, half height 19.2); undone |
| Camera bookmarks: a view kept as "s8 top" in the top view, Walk, then the bookmark | the camera at 512, 1066.63, 575.21 looking down again, in perspective, not walking; taken out again |
| The small map clicked and dragged | the camera over 768.0, 771.6 for a click at 768, 768, and 256.0, 261.7 for a drag to 256, 256 (one pixel of the small map is 5.7 steps) |
| The ground grid; the axis widget's X end clicked; its Front end with the keyboard | lines over the hills; "Right (orthographic)"; "Front (orthographic)" with Enter, the focus kept on the button |
| Measure distance: three clicks in the top view 150 and 100 pixels apart | 325.04 and 216.69 steps over the map (exact for the picture's size); Backspace took the last point, Escape cleared, Copy put the text on the clipboard; nothing on the map changed |
| The measure window closed, a click on an NPC | the NPC chosen |
| A thing 10 steps wide in the front view, at 5, 50, 300 and 900 steps before and behind the looked-at point | 299.00 pixels each time (in perspective 66 and 11 at 50 and 300) |
| Alt and a drag of an NPC, 80 pixels | NPCs 48 to 49 and the client's 54 to 55; the copy is row 48 at 741.31, chosen; the first one unmoved; Ctrl+Z one step for both halves, Ctrl+Y, Ctrl+Z |
| Alt and a drag of a monster area, 130 pixels | areas 84 to 85, the copy 10 steps east, chosen; undone, redone, undone |
| Alt and a drag of a client building's ground dot | buildings 197 to 198, the copy row 197; undone, redone, undone |
| Alt and a drag of one of two chosen (an NPC and its client half) | one copy of each half |
| Each of those three given up with Escape before the button is let go | nothing changed, Undo off |
| Alt and a drag of an ambient sound | "No copy was made: These rows keep their count in the client's file: the studio does not add them"; nothing changed |
| Alt on a corner block; on the turn ring | the area resized (undone); the NPC turned (undone): no copy, no orbit |
| Ctrl+D on an NPC, then Delete | NPCs 49, the copy chosen; 48 again. The client's half of the copy stayed (see below) |
| F with five chosen, the camera elsewhere | the camera over their middle |
| Ctrl+S with the keys on the map, one NPC moved | "All saved"; moved back and saved, the map's copy the same bytes as at first |
| Ctrl+Shift+S on the map, nothing edited, a new folder | `18.svmap` and `18.wld` written; the world file's SHA-256 is the client's file's |
| The same after an NPC was moved 6 steps; after a client building was moved | the two server maps 2 bytes apart (the float 736.3095 to 742.3095); the two world files 2 bytes apart (789.09 to 791.57); the tab still "Not saved" |
| The same into a folder that has `18.svmap`; into one that has only an `18.wld` | "Not saved as a copy: … The file exists"; "… 18.wld is there already: nothing was written. Choose another folder", the old file as it was and no server map beside it |
| Ctrl+Shift+S with the keys in a field of the Details panel | the studio's Save all, not Save as |
| Map 11, a dungeon: the grid, the small map, Measure distance | a flat grid; "no ground picture" with the camera's wedge; "The studio reads no floor of this map (a dungeon): no point can be put on it" |

The folder dialog of Save as was answered through Windows' own window messages, the rest through the page.

### Faults found by the runs, and put right

- A hook below the page's early return made the page fail on a reload ("Rendered more hooks…"); the suites had passed.
- Seen from straight above, a client place's height handle lay on the place and took the drag. `gripAt` now gives the
  ground handle there (test in `tests/ui/legacyMove3D.test.ts`).
- The turn ring was about 120 times too slow in an orthographic view, and in an exact top view answered only to
  sideways movement. It has an orthographic camera of its own now.
- A copy of a server row went under the row it copied, and the map chose and showed the list's last row instead
  ("Audi Slimia" for a copy of "Mins Habita"). `RowsEdit::Add` adds after the last row (test
  `a_copy_goes_after_the_last_row_not_after_the_row_it_copies`); Duplicate had the same fault.
- After an undo took a copy out, the Details panel kept showing the row that was gone. It shows the overview.
- A bookmark gone to from an orthographic view or while walking showed another picture than the one kept.
- Still there: Delete on a duplicated NPC takes out the server's row and leaves the copy's client half
  (`ROADMAP.md`, gap 12).

### The reviews

Three rounds by fresh reviewers given the diff and the goal. Round 1 (TypeScript, React, silent failures): nothing
critical; one fault of weight, a Save as into a folder holding a world file of that name replaced it (with backups)
without a word; fixed, the copy is refused before anything is written, and edits of the client's map that no longer
apply stop it too. Round 2: the label files a Save as writes beside the map were not covered; fixed, with a test.
Round 3: the check before the copy did not make every refusal the save itself makes (key folders, client and
project folders, a map that does not read); fixed, and not reviewed again. Left as they are: Escape in the measure
window with no point left does nothing and does not close the window; the server's map and the world file of a Save
as are written one after the other, and a failure of the second is said in words with the first already written.

### The suites, on the final code

| Run | Result |
|---|---|
| `cargo test --workspace` (without the real-client variables) | 2,777 passed, 0 failed |
| `cargo clippy --workspace --all-targets`, `cargo fmt --all --check` | clean |
| `npm run test:ui` | 1,332 passed, 0 failed |
| `npm run typecheck`, `npm run build` | clean |

