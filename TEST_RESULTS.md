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


## 2026-12-19: moving, turning and choosing placed things (the program, run for real)

Section 9 of the specification. The debug build of the studio with a scratch profile, an Episode 6 client, map 18 (a
field, 8,875 placed things), on the server map's 3D page, the Studio picture unless a row says otherwise. Pointer
drags, clicks and keys were sent to the program's own window; every edit was undone, and the two saves were Save as
into scratch folders. What is met and what is not is in `ACCEPTANCE.md`.

The thing moved is mostly building row 2 (`F_V1_housest01.smod`, 789.09, 1.99, 866.22, yaw -128.8).

**Moving one place**

| Done | Seen |
|---|---|
| Move tool, the building chosen | three arrows, three plane squares and a gold middle at the place; they keep their size on the screen |
| A drag of the X arrow, of the Y arrow, of the Z arrow | X alone, Y alone, Z alone changed; one edit each; forward and up as they were |
| A drag of the XY, the YZ and the XZ square | the two named axes changed, the third not |
| A press inside the XZ square where the Y arrow passes 6 pixels away | the square took it (found in the run: the arrow took it before; now an arrow wins only within 3 pixels) |
| A drag of the middle | a free move in the plane facing the camera |
| Escape in the middle of a drag | nothing written, the place where it was |
| Alt with a drag of the middle | a copy at the drag's end (Buildings 197 to 198), the first one unmoved, the copy chosen; one undo took it out |
| "Local", then a drag of the arrow along the building's own forward | it moved along its stored forward (-0.779, 0, -0.627); the handles stand along its own right, up and forward |
| Snap on, grid 5, the X arrow; then the XZ square | X 805; then 820, 880 |
| Snap off, Ctrl held in a drag | X 920: whole steps of the grid |
| A grid typed as "abc" | the field marked, the grid unchanged; Escape put the old text back |
| Arrow right, arrow up, `]`, Page Up with Snap on (grid 5, angle 22.5) | X 795; Z 870; yaw -106.3; Y 5 |
| "On the ground", a drag of the middle over a hill | the place followed the ground under the pointer, its height over the floor kept |
| X, Y, Z typed in the card | each changed alone; "abc" refused |
| "By" 1, 2, 3 and Move | the place moved by exactly that; one edit |
| The same drags in an orthographic top view | X by 28.27 for 75 pixels; the XZ square both; the Y arrow, seen end on, is no handle there |

**Turning one place**

| Done | Seen |
|---|---|
| Rotate tool | three rings (about X, Y and Z) and the facing line |
| A drag of the ring about Y | the yaw alone changed (-128.8 to -88.76) |
| A drag of the ring about X, and of the ring about Z | pitch and roll changed; forward and up stayed 1 long and at a right angle (f·u -4e-9) |
| Escape in the middle of a ring drag | nothing written |
| "Local", a drag of the ring about the building's own forward | the roll alone changed (0 to 34.8), yaw and pitch as they were |
| Each angle preset (1, 5, 15, 30, 45, 90) chosen, Snap on, `]` | the yaw went on by 1, 5, 15, 30, 45 and 90 degrees |
| An angle typed, 22.5, and a ring drag with Snap on | a turn of 22.5 degrees |
| Yaw, Pitch and Roll typed in the card | each changed alone; "abc" refused |
| "Turn" 30 about y; 30 about x | yaw +30; a tilt about the level axis |
| Building row 2's Up Y set to 0 in the client map's table (up 0, 0, 0: no basis the game can make) | on the 3D page the row is as stored, nothing written; its card says the client can make no rotation of it and shows "Repair rotation" |
| "Repair rotation" | up 0, 1, 0, forward as it was; one edit; the warning gone; Ctrl+Z brought the stored 0, 0, 0 back, and the warning |
| The building turned with all three rings, then Save as to a scratch file; the turns undone, Save as to a second scratch file | the two files (1,187,147 bytes each) differ in 22 bytes, all inside that row's six rotation cells; position cells and every other row the same |
| The building turned 60 degrees about Y and 35 about X, looked at in the Studio picture and in the Game picture (the game's own loader reading the edited map) | the same leaning building in both |

**Many chosen**

| Done | Seen |
|---|---|
| A click, a Ctrl-click, a Ctrl-click on a chosen one, a Shift-click on a chosen one | one chosen; two; one (taken out); Shift only adds |
| A click on a building's wall 27 pixels from its mark; a click on open ground | that building chosen; nothing chosen |
| A box drawn over a building's roof with its mark outside the box | that building chosen (by its model's bounds on the screen) |
| A wide box; Shift with a second box | 13 chosen; 29 |
| "Lasso", a line drawn round two buildings | the line shown while drawn; the 4 things inside it chosen, the buildings beside it not |
| A model's name typed, "housest", By name; "F_V1_HOUSEST01" | 4 chosen; 1 (it becomes the row selected, with its card) |
| "All of a kind": NPCs (server), Buildings (client) | 48; 197 |
| One small stone chosen, "Choose all like this" | the 83 of that model |
| "Within" 60 steps of the chosen building | 9 |
| "Invert", twice | 410; the 9 again |
| "Hide" one building | its model and mark gone; a click where it stood chooses nothing; Buildings 196 in the kinds; "Show all (1)" |
| "Isolate" four buildings | only those four drawn (8,867 hidden); "Show all" brought everything back |
| "Lock" one building | a click, a Ctrl-click, a box and By name leave it out ("1 locked left out"); "Unlock all" |
| "Lock" an NPC, then its row clicked in the list of everything placed | not selected: "That is locked…"; both its halves count as locked ("Unlock all (2)") and are left out of "All of a kind" |
| Two buildings chosen, a drag of the group's X arrow | both moved by the same X; one undo put both back |
| The same drag with Delete, an arrow key and Ctrl+Z pressed while the button was down | the same result as with no key: 197 buildings, both moved once |
| Escape in the middle of a group drag | nothing written |
| Snap on (grid 5), the group's X arrow | both moved by 30 |
| Alt with a drag of the group's ground square | two copies (197 to 199); one undo took both out |
| Three chosen, Rotate, pivot "Shared", the ring about Y | each carried round the middle and turned by the same 40.38 degrees |
| Pivot "Each its own", the same ring | each turned in its place |
| "Set on the ground", a click, then the ring | the three carried round the point clicked (741.9, 831.3) |
| Along x: "Least"; "Middle"; "Spread" | all at X 730; all at 760.5; the middle one put half-way |
| "To ground" for three buildings lifted by 5 | each back on the ground, one undo step |
| "To slope" for a tower on a hillside; again | its up along the ground's normal (pitch 9.25, roll -7.48); "Nothing to change" |
| An NPC of the server's map chosen: "Turn" 90 about y, "Move" 2, 0, 3 | its angle +90 degrees, its place +2, +3; both undone |
| The same NPC and a building, "Turn" 30 about x | the building tilted; the NPC where it was, and the page says a server row is not lifted or tilted |
| A building hidden, another duplicated | the page says the rows' numbers changed and shows and unlocks everything |
| The Game picture, a drag of the X arrow and of the Z arrow | the handles are drawn over the game's picture and the place moves; after the Z move the game drew the building at its new place |

### Faults found by the runs, and put right

- A press on a plane square near an arrow took the arrow. Now the square has it unless the pointer is right on the arrow.
- Typed "Move" and "Turn" of many did nothing for a client place: its key was cut at a colon. The key is no longer cut.
- A box or a line could not begin on a model once models could be clicked. In the Select tool it can.
- A box that found one thing left the old card showing. One found thing is now the row selected.
- "Isolate" hid only kinds whose marks were shown; models of the others stayed. It hides every other place now.
- "To slope" on flat ground said nothing, and a second press wrote a change too small to see. It says "Nothing to
  change", and a change the file's numbers cannot hold is no edit.
- A tilt asked of a server row was dropped without a word. The page says which rows kept their place.
- The page stopped drawing once ("This screen failed to render") after its code was changed while it was open; a
  fresh start of the program drew it. Not seen in a fresh start.

### Seen and left as it is

- In the Game picture, building row 2 was not drawn from one camera position south of it, and not after a move 28
  steps east, though the studio's handles stood there; from above it was drawn. The Studio picture drew it every
  time (`ROADMAP.md`, gap 29).
- A group's handles show where the things will land by their gold rings; the models move when the button goes up.

### The reviews

Two rounds by fresh reviewers given the diff and the goal. Round 1 (two readers: the handles and tools; the models'
drawing and picking): nothing critical. Four faults of weight, all put right: a moved model's upload could be lost
when two changes came between two pictures; a locked thing could still be changed once it was the row selected by
another way than a click in the picture; a locked half moved with its other half; keys still wrote while a group
handle was held. Smaller ones put right: a tilt moved server rows sideways; the group's preview ignored the snap; the
slope was read from the topmost floor; a repair could leave a forward too short for the game; typed numbers had no
limit and a held Enter repeated. Round 2: Undo, Redo and Save as still ran during a group drag, and a locked half
could still be carried by the single-row drag of its other half; both put right (every key is stopped while the
handle is held; a lock locks both halves) and run in the program, not reviewed a third time.

Left as they are: a pivot set by hand stays until it is cleared or Escape is pressed, also when something else is
chosen; many chosen snap the step they take, not each its own place; a batch's bounding sphere is worked out again
at each change; the grass rows drawn change when a grass row is added across a multiple of 20,000; hidden and
locked things are known by row number and are let go when rows are added or taken out.

### The suites, on the final code

| Run | Result |
|---|---|
| `cargo test --workspace` (without the real-client variables) | 2,777 passed, 0 failed |
| `cargo clippy --workspace --all-targets`, `cargo fmt --all --check` | clean |
| `npm run test:ui` | 1,377 passed, 0 failed |
| `npm run typecheck`, `npm run build` | clean |

No Rust file changed in this part.

Not run: any of it in a dungeon (map 11), in the four-view layout, or with a screen reader; "Most" on things not
already in line; the surface move and the slope on anything but a field's ground; a held Enter in a typed field.

## 2026-12-19: the World Outliner and the Details panel (the program, run for real)

Section 10 of the specification. The debug build of the studio with a scratch profile and an Episode 6 client, on
the server map's 3D page: map 18 (a field, 8,875 placed things), map 48 (a field with one zone of the client's
`world\TacticsZone.zon`) and map 11 (a dungeon, 671 pieces). Clicks and keys were sent to the program's own window.
Every edit was undone; nothing was saved to the client. What is met and what is not is in `ACCEPTANCE.md`.

**The list (World Outliner)**

| Done | Seen |
|---|---|
| Map 18 opened, every group closed | "8,875 placed"; Buildings 197, Shapes 189, Objects 2, Trees 247, Grass 297, Animated objects 7,665, Effects 25, NPCs 102 (client 54, server 48), Monsters 84, Portals 4, Spawn zones 2, Named areas 8, Sound zones 51, Ladders 2 |
| Map 48 | the same, and Restricted zones 1 (zone 35 of the client's zone file, the whole map) |
| Map 11 (a dungeon) | Shapes 445, Dungeon geometry 671 (the pieces of `L_R1_DUN2_3F.dg`), Effects 200, Monsters 171, Portals 4, Sound zones 11 |
| "housest" typed in the search | "4 of 8,875 placed": the four houses, their group opened while the text is there |
| Category "NPCs" | "102 of 8,875 placed", the client's and the server's under one heading |
| State "hidden", "chosen", "labelled", "missing file" | each left only those things |
| Group "By kind", "By asset", "By folder", "By category" | the headings changed to each; by asset the first were `B1_death_crag08.SMOD` 2, `B1_Portal.SMOD` 1, `B1_SS_crag05.SMOD` 26 |
| "Close every group", then one heading opened | 14 headings alone, then that one's rows |
| The eye of building row 2 | the house gone from the picture, "1 hidden", the row dimmed; a click where it stood chose nothing; its eye again brought it back |
| The eye of the heading Trees | "247 hidden", 127,720 fewer triangles drawn; the eye again brought them back |
| A click on a row; Ctrl and a click on two more | the first selected with its card; then "3 chosen" in the list, in the tool row and in the Details panel |
| A click on a row, Shift and a click three rows down | the four rows chosen |
| A click on the house in the picture | its group opened in the list and its row marked |
| A double click on a row far from the camera | the camera flew to that place (row 4: looked at 730, 2, 866.97) |
| A double click on the zone (map 48) and on a piece (map 11) | the zone's outline in gold, looked at over its middle; the piece's box drawn in gold and looked at |
| 13,330 placed things (grass doubled four times, not saved) | "13,330 placed"; the list 347,230 pixels tall with 16 lines drawn |
| The same list component drawn in the program's window with 120,000 and with 150,000 made-up rows (`tests/harness/outlinerLoad.tsx`) | 32 to 44 lines drawn at any time; a search over all of them 48 ms; each grouping 10 to 25 ms; a filter 14 ms; hiding 110,400 at once 45 ms; a click 37 ms; a Shift range of 18,991 rows 38 ms |

**The Details panel**

| Done | Seen |
|---|---|
| Building row 2 chosen | Placement type Buildings, Row 2, Asset name `F_V1_housest01.smod`, Asset path `Entity\Building\F_V1_housest01.smod`, Asset index "3 (the list has 27 names)", Asset file "in the client", Forward, Up, the typed X, Y, Z, Yaw, Pitch, Roll, then Materials (its textures, each "in the client") and References |
| A music zone whose file the client does not have (map 18, two of them) | a warning sign on its row; "Asset file: NOT in the client", the three paths looked in, and a note that the row is kept as it is |
| X typed 791.5, yaw -100, pitch 12 | three edits; a small arrow by X and "Put the saved rotation back" appeared |
| The arrow by X; then "Put the saved rotation back" | X back to 789.09 alone; then forward -0.779, 0, -0.627 and up 0, 1, 0 as the file holds them; each one edit |
| Three buildings chosen | "3 things chosen", Placement type Buildings (client), Asset name "mixed: 3 different", X, Z and Yaw "mixed", Y 1.99, Pitch 0, Roll 0 |
| Y typed 5 for the three | each at height 5, "3 things: y set to 5"; the arrow by Y put all three back to 1.99; Undo took each step back whole |
| Two buildings and a server NPC chosen; yaw typed 45; X typed 760 | "mixed: 2 Buildings (client), 1 NPCs (server)"; the yaw turned the two buildings only; X moved all three (the NPC with its client half, in whole steps, so X stayed "mixed") |
| The server NPC "Mins Habita" chosen; X typed 739 | an arrow "Put X back to the saved value (736.3095)" by the field; pressed: X 736.3095 and "All saved" |
| The zone of map 48; a piece of map 11 | their values read only, with the file each is in and where it is edited |
| Forty moves of the pointer over the picture with a place chosen | the list drawn 0 more times and the card 0 more times (counted by the development build) |

**The editor's own folders and labels**

| Done | Seen |
|---|---|
| "New folder", "Village houses"; the house put in it from its card; four rows put in it from the list | the grouping went to "By folder": "Village houses 4", "Not in a folder 8,871" |
| A label typed in the card ("The mayor's house"); another with F2 in the list ("North gate") | the row reads "The mayor's house (F_V1_housest01.smod)"; the search finds it by the label |
| The studio's own folder for the map | `outline.json` there holds the folder, the four things by list, row, name and place, the grouping and the closed groups; no file of the client changed |
| The building row above the labelled house deleted (not saved) | the label followed its house to row 1, and the kept record said row 1; Undo put both back to row 2 |
| The labelled gate itself deleted (not saved) | "1 kept label or folder place is of a thing no longer on the map; it is kept in case it comes back", with "Forget it"; Undo brought the label back to its row |
| The program closed and started again | the folder, its four things, the label and the grouping as they were left |
| One of four trees of one file in a row labelled ("Old oak", row 2) and deleted (not saved) | the label did not go to the tree that took its row: "1 kept label or folder place is of a thing no longer on the map", the record's entry marked gone |
| The tree now on that row labelled too ("Third oak") | both entries kept in `outline.json`, one gone and one on row 2, with no refusal; Undo of the delete put "Old oak" on row 2, "Third oak" on row 3 and "Young oak" on row 4, each on its own tree |
| The chosen row scrolled far out of view, then F2 | the list came back to the row and its name field opened; with a letter typed and the list scrolled away again the field and its text were still there; Escape closed it |
| "New folder", then a click elsewhere with nothing typed | the field closed |

### Faults found by the runs, and put right

- A click on a building in the picture chose nothing unless the marks of its list were switched on (they are off
  at first). A model that is drawn is picked now, marks or no marks.
- Choosing something in the list made a control appear above the rows and pushed them down, so the second press of
  a double click landed on the next row. The control is always there once a folder exists.
- A search found things inside closed groups and showed only their headings. Every group is open while a text is
  typed.
- The card was drawn again whenever the page was (the thing under the pointer changing). What the page hands the
  card is now the same from one drawing to the next.
- The dungeon of map 11 could not be read at all: the map's file names it `World\Dungeon\…` and this client lists
  it as `world\dungeon\…`, and the studio wanted the same letters. The same file in another case of letters is that
  file now (the client reads either), in the dungeon builder too.
- "N things: yaw set to…" counted the server rows a turn does not touch. It counts the ones turned.
- The note under a missing file said the game "draws nothing"; for a sound it now says "nothing to draw or play".

### Seen and left as it is

- A server row among many chosen moves in whole steps (the rule of the handles), so a typed X or Z may not be
  reached exactly by it and the field then says "mixed". Its own field in its own card takes the exact number.
- After a value of a server row was put back and both steps were undone, the bar said "Not saved" though every
  value was the file's again; Redo twice said "All saved". The table's own rule for what counts as saved.
- Undo after an edit of many leaves one of them selected, not the many.
- Duplicating many at once gets slow fast: 297 rows 1 second, 1,188 rows 9 seconds, 2,376 rows 39 seconds
  (`ROADMAP.md`, gap 31).
- The page went to the Game picture by itself when its code changed while it was open. Not seen in a fresh start.

### The reviews

Two rounds by fresh reviewers given the diff and the goal. Round 1 (three readers: the panels' React code, the
pure rules and their tests, the Rust store): nothing critical. Four faults of weight, all put right:

- A label could go to another thing. With a labelled tree taken out, the next tree of the same file took its row
  and the label with it. A kept thing now stays on its own row by its name alone only while its list has as many
  rows as when it was kept; otherwise it is kept as gone and said. Run in the program (the table above).
- A thing gone from the map kept its old row number, which another kept thing could have by then; the studio then
  refused the whole record, and every later change to folders and labels was not kept. A gone thing is marked, and
  may say a row another has. Run in the program.
- Whether a row's file is missing was worked out from the whole list of names for every row drawn. It is worked
  out once for a document.
- F2 with the chosen row scrolled out of view opened no field and left the list's keys dead. The row is brought
  into view first, and the line being named stays drawn wherever the list is scrolled.

Smaller ones put right: a record's file that is there but cannot be looked at was taken for no record, and could
have been written over; two writes of the record could be on their way at once when the map was left during one,
and a write's finishing could make a later change of another map look kept; an empty new-folder field left by a
click stayed, with the list's keys dead; a label or a number typed and refused for one selection stayed in the
field for the next; counting what is chosen walked every thing of the map at each click; a thing whose name is
longer than the store takes, or a record past its limit, made every later keep fail (it is refused alone now, with
words); an effect row of a map that names no effect file was not counted as missing its file; a rule's scatter was
not counted as an edit that moves rows; a range of lines given a line that is no number could run without end.

Round 2 (one reader, the changes since round 1): nothing critical and nothing of weight; each of the nine changes
does what it is said to. One small thing put right: a kept thing whose row was renamed past the store's limit for a
name would have had the record refused; it is kept as gone, under its old name. One left: a write that failed is
tried once more on leaving the map, so its message may be said twice.

Left as they are: two things of one file on one spot cannot be told apart, so their labels may change places when
rows shift; the outline's file has no revision (`ROADMAP.md`, gap 36); a file edited by hand into something the
rules refuse is shown and then cannot be changed until it is put right; a heading is opened, closed and hidden with
the mouse only; with thousands chosen, each typed value reads every one of them again; grouped by asset on a map of
very many different files, finding a thing's line walks the groups; a value typed has no limit but being a number
the file can hold; of many, a thing with no yaw is left out of the shared yaw; the small arrow that puts a value
back is read with its field's name by a screen reader; `MapPage.tsx` is 1,088 lines.

### The suites, on the final code

| Run | Result |
|---|---|
| `cargo test --workspace` (without the real-client variables) | 2,793 passed, 0 failed |
| `cargo clippy --workspace --all-targets`, `cargo fmt --all --check` | clean |
| `npm run test:ui` | 1,404 passed, 0 failed |
| `npm run typecheck`, `npm run build` | clean |

Rust changed in this part: the outline's store and its two commands (new), and the dungeon file's name is compared
without regard to the case of its letters.

Not run: a map of 100,000 real placements; a model file missing from the client; a typed value for thousands at
once; "Forget them" pressed; the dungeon builder's kept edits followed by the list of pieces; any of it in the Game
picture, in the four-view layout or with a screen reader.

## 2026-12-19: the Content Browser (the program, run for real)

Section 11 of the specification. The debug build of the studio with a scratch profile and an Episode 6 client, on
the server map's 3D page: map 18 (a field, 8,875 placed things) and map 1 (a field, 67,875). Clicks, keys and drags
were sent to the program's own window; the file dialog of the import was stood in for by a file's path. The studio
was closed and started again for every "after a restart". Edits were undone or put back; what was saved went into
the scratch profile's change list, never into the client. What is met and what is not is in `ACCEPTANCE.md`.

**Looking through the client's art**

| Done | Seen |
|---|---|
| The Content Browser tab, category Buildings | "545 of 545; the first 200 are listed", then "Show more"; each line with its rows on this map and the maps that name it |
| The grid button, the list button | a grid of pictures (28 drawn for the buildings on screen), then one line for each; the choice was still there after the page was loaded again |
| The eleven categories, one after the other | buildings, shapes, trees, grass, two kinds of moving models, dungeon pieces, objects and ladders (13), effects (the 9 sequences of the map's effect file, by number and name), music (83), sounds (1,124) |
| Sounds: the folder `Music` under `Sound`, then `Sound` itself, then "Every folder" | "52 of 1,124", "1,072 of 1,124", "1,124 of 1,124" |
| "Guardtower01" typed | "1 of 545" |
| "On this map", "In at least N maps" | only what the map names; only what that many maps name |
| The figures button on Buildings | "545 in the client · 26 on this map, in 197 rows · 74 in no map of the client", and the eight most placed (`f_r1_ministone_05.SMOD` 83, `f_r1_ministone_04.SMOD` 62, …) |
| The star of `eagle.vani` | on the Favorites tab, under its category; there after the page was loaded again |
| Two buildings placed, then the Recent tab | both, the newest first; still there after three restarts |

**The side of an item**

| Done | Seen |
|---|---|
| A click on the guard tower | its preview beside the list: "15 parts, 3,188 triangles, it does not move"; a drag turned it (16,938 pixels of the picture changed), the wheel zoomed (18,210) |
| `eagle.vani`, then Play, then Pause | "1 part, 22 triangles, 64 frames"; the time went 0 → 1.518 → 2.706 s and stood still on Pause; the picture at frame 12 was another than at frame 0 |
| "Keep it in view" off, frame 12 | the eagle was out of the view (its frames carry its flight over the map); on, it stayed in the middle |
| A click on one of the model's textures | the picture grew from 64 to 256 pixels |
| "Choose its 3 rows" on a tree file | "3 chosen" in the tool row, "8,875 placed, 3 chosen" in the outliner |
| "Maps that name it" | "Named by 13 maps of the client: 2, 18, 19, 20, 50, 68, 69, 75, 81, 102, 105, 108, world\select_b.wld." |

**Replacing**

| Done | Seen |
|---|---|
| Three trees chosen, another tree's side, "Replace the 3 chosen rows with this" | "3 chosen rows now name …"; the counts went 3 → 0 and 2 → 5, the picture's triangles changed, "Not saved: 1 edit"; Undo put all three back |
| "Replace every [a tree file with 7 rows] with this", "Replace all 7" | 12 rows of the one, none of the other, in one step; Undo, "All saved" |
| Ctrl+Z straight after the button | the replace was undone (the keys go to the map) |
| Three trees given a file the map did not name, Save, the page loaded again | "All saved"; "3 rows on this map"; the Details panel's "Asset name" was the new file; the map's saved copy was 256 bytes longer (one name) |
| The same three given their own file back, Save | "All saved", the counts as at the start. Run again on the final build: 3 → swamp tree, Save, back, Save |

**The ghost**

| Done | Seen |
|---|---|
| The guard tower clicked in the list, the pointer over the ground | a see-through tower of 15 parts under the pointer, moving with it |
| A click on the ground | row 197 at 1009.35, 80.21, 986.45, where the ghost stood; the ghost gone |
| A house dragged from the list over the view (the drag's events sent to the window) | the ghost followed the drag (981, 68, 990 → 1001, 80, 977); let go, row 198 at 1000.66, 79.61, 976.56; the ghost gone |
| A music file clicked | a marker in place of a model |
| Escape | the ghost gone; both placements undone, "All saved" |
| The item clicked, let go with Escape and clicked again at once | one ghost in the picture, none after Escape |
| The same with the Game picture switched on | the ghost is drawn on top of the game's picture by the studio's own layer (the screenshots taken do not hold the game's own drawing, so how the two sit together was not judged) |

**The missing-dependency report**

| Done | Seen |
|---|---|
| The report button on map 18 | "2 missing dependencies on this map, in 2 rows": Music `Sound\Back\bgm_frt01.wav` and `bgm_frt02.wav`, one row each |
| "Choose 1" on a line | "1 chosen": the music zone that names it |
| "Copy the report" | the text on the clipboard: "Map 18: 2 missing dependencies. - Music: … (1 row) …" |
| The same on map 1 | six lines: five music files, and "Sounds: 3 rows name no file" |

**A model of your own**

| Done | Seen |
|---|---|
| The import button on Buildings, a small `.obj` crate picked | "s11_crate.smod (20 vertices, 12 triangles) is in the client's change list…"; a search of its name found it, "in no map" |
| A second one | shown at once: its name in the search field, its side open |
| It was placed on the ground | row 197, "Asset index 27 (the list has 28 names)", "Asset file NOT in the client"; the picture said "1 model is missing"; undone |

**The copy that is kept**

| Done | Seen |
|---|---|
| Three trees copied on map 18 | the studio's `clip.json`: "map 18", three rows by file name, each with its place from the middle of the copy and its forward and up |
| The studio closed and started, map 1 opened, Ctrl+V over the ground | "Pasting 3 things copied on map 18, … ago", the question, then "3 rows pasted from another map": rows 1094 to 1096, as far apart as on map 18, yaw 69.9, 117.2 and −148.3 as copied; "Asset index 20 (the list has 21 names)": the file's name was added to map 1's own list. One Undo: "All saved" |
| An NPC, a monster area and a portal copied on map 1; restart; pasted on map 18 | refused whole: "Nothing was pasted: … it would stand off the map …"; nothing changed |
| One NPC (both its halves) copied on map 18; restart; pasted on map 1 | "2 rows pasted from another map", NPCs 573 → 575; Undo "Undone, both halves", "All saved" |

### Faults found by the runs, and put right

- Ctrl+Z after a button of the dock went to the table's undo, which said "Undone" and undid nothing of the map.
  The dock hands the keys back to the map when it chooses rows or replaces.
- The Content Browser lost its category, its search and the item shown whenever the map was saved (the page reads
  the map again). They are kept for the page now.
- The play bar of a moving model was below the edge of the dock. The preview is on the left of the side, the facts
  and the buttons on the right.
- A flying model left the preview after a few frames. "Keep it in view" holds it; off shows the frames as stored.
- After an import the new model was not shown, the list having been built again first. Its name is put in the
  search and its side opened before the list is read again.
- A thing whose file was replaced lost its label in the outliner (its name was another). The same row at the same
  place keeps it.

### Seen and left as it is

- An imported model has no picture, preview or ghost, and the map's picture counts it as missing, until the change
  list is applied to the client (`ROADMAP.md`, gap 39).
- A name no row uses any more stays in the map's list (gap 42).
- The docks keep each tab's panel alive: Assets, Favorites, Recent and the Content Browser each have their own
  category and search.
- The test left the text of map 18's report on this PC's clipboard, and two crate models waiting in the scratch
  profile's change list.

### The review

One round by a fresh reviewer given the diff and the goal. Nothing critical and nothing of weight. One fault of
middle weight and four small ones, all put right:

- A ghost could be left in the picture for good: an item chosen while its model was still being read, another
  dragged, then the first chosen again, and both readings of the first were shown, the earlier one never taken
  out. Only the reading asked for last is shown; any other is freed. Run in the program (the table above).
- A kept copy was checked row by row but not for how many rows it has. More than 20,000 is not pasted.
- A list that holds one name in two spellings: the picture took rows of either number as that file, the writer
  only rows of the first, and would have refused. The writer reads a row by the name its number stands for, as
  the picture does (a Rust test with such a list).
- An item chosen before the picture was there got no ghost until chosen again.
- A drag whose item left the list while it was dragged left its ghost standing; the pointer moving free, or
  Escape, ends it.

Left as they are: two copies made one straight after the other could be kept in the other order if the two writes
passed each other (not seen); `useMapTools.ts` is 924 lines and `MapPage.tsx` 1,094.

### The suites, on the final code

| Run | Result |
|---|---|
| `cargo test --workspace` (without the real-client variables) | 2,802 passed, 0 failed |
| `cargo clippy --workspace --all-targets`, `cargo fmt --all --check` | clean |
| `npm run test:ui` | 1,424 passed, 0 failed |
| `npm run typecheck`, `npm run build` | clean |

Rust changed in this part: the replace of a file by name in a map (`world_write/replaced.rs`, the `replace` edit
of a client's map), the maps of a client that name a file (`legacy_art_maps`), and the kept copy (`clip.rs`, two
commands).

Not run: a texture missing from the client in the report (this client lacks none); a missing model; a `.glb`
import (an `.obj` was used); a replace of music, sounds, objects or effects in the program (rule and writer tests
only); a kept copy of more than a few rows; a drag with a real mouse held by a person; any of it in a dungeon, in
the four-view layout or with a screen reader.

## 2026-12-19: the terrain editor (the program, run for real)

Section 12 of the specification. The debug build of the studio with a scratch profile and an Episode 6 client, on
the server map's 3D page in the Studio picture: map 18 (a field of one tile), map 1 and map 19 (fields of two tiles
a side). Clicks, drags and keys were sent to the program's own window; the heights and the coverage were read from
the page before and after each. The save dialog of the bake was answered by typing a path into it. Every edit was
undone or put back; what was saved went into the scratch profile's change list, never into the client. What is met
and what is not is in `ACCEPTANCE.md`.

**Shaping the ground** (map 18, a drag over the same ground; size 16, strength 0.5, falloff 50%)

| Brush | Samples changed, lowest to highest change | After Undo |
|---|---|---|
| Raise | 487, 0 to +5.98 | none changed |
| Lower | 514, -6.10 to 0 | none |
| Smooth | 409, -0.78 to +0.58 | none |
| Flatten (to the height under the first click) | 493, -3.60 to +7.06 | none |
| Set height, 25 typed | 507, 0 to +18.14 | none |
| Plateau | 257, 0 to +6.74 (nothing lowered) | none |
| Terrace, step 2 | 463, -0.98 to +0.98 | none |
| Noise, feature 8, seed 1 | 451, -2.28 to +3.66 | none |
| Erode | 170, -0.60 to +0.42 | none |
| Ramp, from one point to another | 493, -1.84 to +5.22 | none |
| Slope | 451, -1.10 to +11.48 | none |
| Along a curve: four points, Finish, "a bed between the points' heights" | 787 in a band 62 by 26 samples, -5.86 to +6.56; nothing changed before Finish | none |

Each was one edit ("Not saved: 1 edit of the client's map").

**The brush** (one Raise click at the same spot)

| Brush | Samples changed, the box they lie in | At the full rise |
|---|---|---|
| Circle, size 16, strength 0.25, falloff 50% | 180, 15 by 15, rise 0.38 | 58 |
| the same, strength 1 | 191, 16 by 15, rise 1.50 | 59 |
| size 32 | 762, 31 by 31 | 238 |
| size 16, falloff 0 | 203, 16 by 16 | 203 |
| falloff 100% | 180, 15 by 15 | 2 |
| Square, falloff 0 | 256, 16 by 16 | 256 |
| Rectangle, length 2, falloff 0 | 512, 16 by 32 | 512 |
| the same turned 90 degrees | 512, 32 by 16 | 512 |
| Mask: a picture white on its left half, black on its right | 128, 8 by 16 | 128 |

| Done | Seen |
|---|---|
| The pointer over the ground | the brush's outline on the ground in its own shape (a square for the mask, in a picture); "x 706.7, z 587.6, height 18.03, slope 1.4°" |
| Set height chosen, Ctrl+click on the ground | the Height field read 18.03 |
| Measure: two clicks | "87.5 over the map, 93.1 along the ground, 87.5 straight; down 0.1 (0.1°); the ground between is from 6.5 to 19.8 high" |
| One click that raised 203 samples to height 120 | 250 of the ground's 263,169 normals changed; 17,478 vertices were sent to the graphics card, in 2 ranges |
| The same to height 200, above the map's highest point, then Undo | the ground's bounds: highest point 148.76, then 200, then 148.76 |

**The ground as the game blends it, and its palette** (map 18)

| Done | Seen |
|---|---|
| The map opened | the ground blended from its slots by their coverage textures and lit by the field's light texture; the palette's eight rows with picture, name, tile size and "coverage on 1 of 1 tile"; slots 6 and 8 "no texture"; "there is no ninth to add" |
| Slot 3, Paint, opacity 60% ("60% (153 of 255)"), size 24, falloff 50%: one click | the row through the middle read `26, 95, 153, 153, 153, 153, 153, 153, 153, 124, 53`; one edit; Undo gave 0 again |
| The same, then "Save to change list" | "world\\18.wld with the coverage textures its paint changed (`18_00_A2.dds`, `18_00_A3.dds`: only the alpha of the blocks painted, on each level) is saved in the change list" |
| The coverage read back from the change list, against the client's | colour changed in 0 texels of every picture; alpha in 104 texels of slot 3 and 43 of slot 4 (cleared above it), none in the other slots; the light texture in 0 bytes; the slot grid named slot 3 at 2 more samples (8,359 to 8,361) |
| The studio started fresh, the map opened | the same row of 153 |
| Erase at 100%; at 50% | the middle to 0; from 153 to 85 at the centre, saved: "The coverage textures the paint … changed (`18_00_A2.dds` …) are saved … The map file itself is as it was." |
| Smooth over a hard edge, Undo | the row evened out; as before |
| Ctrl+click on the ground | the slot drawn on top there became the chosen one |
| Slot 3 locked, a click | nothing painted, "All saved", "Slot 3 is locked: unlock it to paint it." |
| The eye of slot 1 | dark holes where only slot 1 is drawn (a picture) |
| "Show the slot's coverage" | the slot's alpha from dark blue to yellow, red where the patch does not draw it (a picture) |
| "Only on slopes" 20 to 90 degrees, slot 4 at 100%: a click at a flat spot with steeper ground around it | 18 texels changed, each on ground of 21.7° to 50.4°; the flat middle (1.4°) untouched; Undo |
| "Fill the map where they fit", then Undo | 35,517 texels of the slot with alpha (5,852 before), one edit; 5,852 again |
| "Only at heights" 16 to 17: a click; the fill | 8 texels, on ground 16.00 to 16.96 high; 911 texels, all between 16 and 17; both undone |
| Slot 6 (empty): "Add texture…", `A8_sand.DDS` picked from "125 of 125 textures of Terrain\\detail" (found by typing "sand") | "6. A8_sand.tga, every 4 units, coverage on 0 of 1 tile"; only "Slot grid" can be chosen, and the note says the client has no coverage texture for the slot, the studio makes none, and the game then draws the slot whole in every 32-unit patch |
| A click with slot 6, size 40 | "named by 1,251 samples of the slot grid"; whole dark patches in the picture (the slot has no coverage) |
| "Take out" on slot 6 | "Ground slot 6 was not taken out: … 1251 samples of the ground name slot 6: paint them with another slot first, then take it out"; nothing changed |
| That paint undone; slot 2's texture replaced by `A1_cliff01`; its tile size typed 16; slot 8 added (`B8_whitesand`) | the rows and the 3D ground followed at once; with eight textures only "Replace texture…" is offered |
| Saved, the studio's page started fresh, the file read | the eight slots as set: `A1_cliff01.tga` every 16, `A8_sand.tga` every 4, `B8_whitesand.tga` every 8 |
| Slot 2 put back, slots 6 and 8 taken out (no sample named them), saved | the palette as at the start |
| A slot-grid stroke, then Undo | "named by 19,790 samples", 19,993, 19,790 |

**Other fields, and the `.wld` page**

| Done | Seen |
|---|---|
| Every field of the client asked for its coverage | 23 fields have it, 11 of one tile and 12 of four; 6 of them in the four-bit form (maps 19, 20, 28, 29, 68, 69), the others interpolated |
| Map 1 (four tiles): slot 3 at 60% at x 1607, z 252, saved | 153 on the tile of row 0, column 1 and 0 at the same texel of tile 00; the save named `1_01_A2.dds`, `1_01_A3.dds`, `1_01_A4.dds` only |
| Map 19 (four-bit form): slot 2 at 60%, saved, read back | the row `17, 119, 153, 153, 153, 153, 136, 34`; alpha changed in 42 texels of `19_00_A1.dds`, colour in none, no other file |
| Map 19: "Bake to a picture…", 512 pixels, with the light; the dialog answered with a path | a PNG of 512 by 512 (683,639 bytes), the map from above as blended, looked at |
| Map 18: the same at 1024 pixels without the light | a PNG of 1024 by 1024 (3,265,569 bytes), looked at |
| Map 18's `.wld` page ("Client map", 3D), Terrain, Paint | the palette without coverage; the note "This page reads the map file alone, so only its slot grid can be painted here…"; a click: 8,612 to 9,865 samples; Undo: "No edits" |
| The same page: a Raise drag, Undo | the edit count left "No edits", and came back to it |

### Faults found by the runs, and put right

- **No terrain brush reached the ground on the `.wld` page**, and nothing placed from its Place panel either: both
  asked the view for a camera only the server map's view has (since the camera work of section 8). They take the
  page's own camera now; a test reads both lines.
- The palette showed the slots as the file was read, not with the tab's slot edits: a texture just added was not
  listed until saved. It follows the edits (`layersWith`, a test).
- The ground's variable named `patch` is a reserved word of the shader language: the blended ground did not draw
  until it was renamed.
- "named by N samples" was not counted again after an Undo.
- The Find list of buttons (`findButtons.txt`) lacked the palette's two new ones.

### Seen and left as it is

- A tab switched to came up in the Game picture, which is a white box in this test's pictures; Studio was pressed.
- Notes that gather under the 3D view make it lower: a click sent to a fixed point can then miss the ground. The
  runs closed the notes first.
- The studio makes no coverage texture, does not bake into the client, and holds the page during a whole-map fill
  (`ROADMAP.md`, gaps 44 to 49).

### The reviews

Two fresh reviewers given the diff and the goal, one for the Rust and one for the UI; then a second fresh reviewer
for the UI after its fixes. The Rust: nothing critical and nothing of weight. The UI: two faults of weight, both
put right, and the second reviewer found none left.

- A stroke painted in place stayed on screen when its edit was refused or it was cut off, if it was the tab's
  first: the coverage was read again only once an edit of it was kept. It is read again after any stroke or fill.
- A slot's pictures were kept by texture name alone, so another client's with the same names could reach this
  ground. They are kept by client too.
- Of middle weight, put right: a box of coverage past the last tile is refused rather than wrapping; a tile a
  stroke's box only crosses with texels left alone is no longer asked for its file; a texture name with a control
  character is refused; the bake refuses key material and a path that is not whole; smoothing reads across the
  edge of two tiles; a fill that changes nothing, a locked slot and its click each say why; a stroke ends only on
  its own button; a stroke cut off by a new tool is taken back at once; the slot grid is worked out once for the
  eight pictures; the panel's state is declared before its early return.

Left as they are: in the interpolated form a block repainted for one texel is fitted again, so its other texels can
read a step differently, and a smaller level that covers only those is not worked out again; the picture of a
four-bit file shows the alpha painted, not rounded to its 16 steps, until read back; a texture name outside plain
letters is looked up as UTF-8; a read of the coverage that passes a stroke just ended can show the ground without
it for a moment, until the next read.

### The suites, on the final code

| Run | Result |
|---|---|
| `cargo test --workspace` (without the real-client variables) | 2,847 passed, 0 failed |
| The coverage reader on the clients of four episodes (its variable set, earlier the same day) | passed |
| `cargo clippy --workspace --all-targets`, `cargo fmt --all --check` | clean |
| `npm run test:ui` | 1,453 passed, 0 failed |
| `npm run typecheck`, `npm run build` | clean |

Rust added in this part: the coverage texture's reader and painter (`coverage.rs`), a ground slot set and cleared
in a map (`world_write/layers.rs`), and the `cover` and `layer` edits of a client's map with their save, the
coverage and light a field is drawn with, the slots' pictures by name and the baked picture's save
(`map_edit_cover.rs`, `legacy_map_draw.rs`).

Not run: the game with a painted map; "save the client" into `data.saf`; a client of another episode in the
program; a stroke across the edge of two tiles and a refused first stroke (tests and reading only); a bake at
2,048 pixels; a mask of a real brush picture; a drag with a real mouse held by a person; a dungeon, which has no
ground.

## 2026-12-19: the dungeon floors (the program, run for real)

Section 13 of the specification. The debug build of the studio with a scratch profile and an Episode 6 client, on
the server map's 3D page in the Studio picture, with the "Dungeon floors" window (Tools → Dungeon floors): maps 38,
42, 48, 53, 59 and 60, all dungeons. The pointer, clicks and keys were sent to the program's own window; places and
heights were read from the page before and after each. The save dialogs were answered by typing a path. What was
saved went into the scratch profile's change list, never into the client. What is met and what is not is in
`ACCEPTANCE.md`.

**How a `.DG` winds, measured first** (a test, on all 234 layouts of the clients of four episodes)

| Measured | Result |
|---|---|
| Drawn triangles whose winding agrees with their stored normals | 7,264,048 for, 43,211 against (99.4%) |
| Collision that faces up: area lying on drawn floor, and on a drawn ceiling only | 12,666,554 and 911 |
| Collision that faces down: area lying on drawn ceiling, and on a drawn floor only | 2,606,178 and 15,023 |
| Files whose floors come from their collision, and from what is drawn | 224 and 10 |
| Storeys found; files with more than one | 655; 158 |
| Files that gain a storey when what is drawn in nodes with no collision is added ("both") | 41 |

A triangle faces `(b - a) × (c - a)`, drawn or collision. The client's own limit for a slope that can be walked
was not read from Game.exe; the specification's test (no steeper than 60 degrees) is the one used.

**The floors as read** (the window's first lines)

| Map, layout | Read | Storeys |
|---|---|---|
| 48, `F_Dun_Hell.dg` | 583 meshes and 44,973 triangles drawn; 6,437 collision triangles, 1,125 to stand on; 74 of 126 nodes have collision | 18.5, 24, 28, 32, 43, 50 |
| 42, `R1_Trade.dg` | 1,352 collision triangles, 204 to stand on; 3 of 3 nodes | 1.0, 11.5 (a roof over a hall) |
| 38, `B3_DUN1_1F.dg` | collision: 902 to stand on; what is drawn: 7,115; both: 982 | 12, 16.5 (drawn: 12, 16.5, 21, 27, 34.5) |
| 53, `GuildAnteroom_L.dg` | 237 to stand on; 11 of 11 nodes | 6, 12 |
| 59, `EV_wedding.dg` | 556 to stand on; 3 of 4 nodes | 0.5, 4.5, 10 |
| 60, `EV_worldcup2010.dg` | 338 collision triangles, 156 to stand on; 16 of 43 nodes. Both: 694 and 267 | 3.5 (both: 3.5, 19.5, 23.5, 28.5) |

**The pointer and the storeys**

| Done | Seen |
|---|---|
| Map 48, the pointer over a place with two floors | (690.0, 31.9, 768.0), the upper |
| Floor 2 chosen alone | the picture is cut to heights 23 to 27; the pointer at the lower floor's place reads (690.0, 24.8, 768.1); the same pixel with all floors, (690.0, 31.9, 763.2) |
| Map 42, all floors, the pointer over the building | the roof, 11.3 |
| Floor 1 alone | the hall inside is shown without its roof; the pointer reads 0.9 |
| A band typed, 0.5 to 3, "Show this band" | the picture is cut to it; typed the wrong way round, the button cannot be pressed |
| Map 42, NPC 15 clicked with its storey alone, with all floors, with Floor 2 alone | picked, picked, "Nothing selected" |
| Map 60, "Floors from" set to both, the pointer on the upper terrace | (2.0, 28.3, 138.0), and Floors 2 to 4 listed; with the collision alone, "no ground" and one storey |
| Map 38, a storey alone, then "Floors from" changed (after the review's fix) | every floor is shown again and the new source's storeys listed; no storey of the other source stays chosen |

**Stairs, ramps, a bridge, galleries**

| Done | Seen |
|---|---|
| Map 53, walk mode, W held up the ramp | feet at 8.33, 8.80, 9.38, 10.32, 11.25, 12.18, then the platform 11.81, then down to 8.33 |
| Map 59, the staircase (drawn as twelve treads from 5.6 to 8.4; a slope in the collision), walked up | feet at 4.84, 5.45, 6.54, 8.06, 9.68, then along the gallery at 10.25 |
| The same with the floors read from what is drawn | 4.83, 5.36, 6.33, 7.88, 9.43, then 10.26 |
| Map 59, the pointer on a side gallery and on the hall beside it | (6.0, 10.2, 46.0) and (20.0, 1.0, 45.6); the galleries are 10 wide and 40 long on both sides of the hall |
| Map 48, the rock span (6 wide, over 20 long, 4.1 over the cave floor): the pointer, then a model placed on it | (678.0, 35.8, 890.0); "On it: height 35.77, floor 4 \| Below: height 31.65 (4.12 down), floor 4" |
| "Put here" beside the floor below | the model stands at 31.65, and the span is listed "Above: 35.77 (4.12 up)"; two Undos left nothing to undo |

**Placing on a floor, and choosing the floor** (map 42)

| Done | Seen |
|---|---|
| A lamp chosen (row 14) | "Above: 11.34 (10.39 up), floor 2 \| On it: 0.95, floor 1" |
| "Put here" beside the roof | the lamp is at 11.34 |
| A move of 5 down typed | "Above 5.00 up \| Below 5.39 down" |
| "To ground" | at 0.95, "1 thing put on the ground" |
| A model placed from the Content Browser with Floor 1 alone, and with all floors | on the hall's floor, 0.95; on the roof, 11.34. Undo took each back |
| A new monster area drawn on the floor | its height is 0.9466; undone |
| The lamp put on the roof, then Save | the change list gained "Replace Data\world\42.wld (28428 bytes, saved from its editor)" and no `.dg`; the floors read before and after were the same; the map opened again shows the lamp on the roof |

**The camera, the ceilings, the collision, the small map**

| Done | Seen |
|---|---|
| "Go" beside a storey; "Camera up a floor", "Camera down a floor" | the camera goes to the storey and stays under the floor above it; each press steps one storey; at the ends, "There is no floor above the one the camera is at." and "…below…" |
| Map 38, "Hide the ceilings" on, off, on | 33,503 drawn triangles, 24,079, 33,503, 24,079 |
| Map 59, "Hide the ceilings" | the glass roof is gone; the hall and both galleries show |
| Map 42, "Collision picture": everything, then the floors only | 1,352 triangles, then 204, coloured by kind with the legend |
| Map 38, Floor 1 alone with the collision picture, and "Seen through what is drawn" | green floors, amber slopes, red walls; with the switch, seen through the drawn floor |
| Map 38, the small map of Floor 1 | drawn (17,664 painted pixels, 679 of them amber), a ring at the camera; a press on it moved the camera to (140.9, 386.6), the place pressed |
| "Save the small map…", a path typed into the save dialog | a 1024 by 1024 PNG of 75,919 bytes with the storey's plan |

### Faults found by the runs, and put right

- "Go" and the two camera buttons did not come to rest: the storey the camera was "at" was worked out from what it
  looked at, and a roof in the way changed it. The camera is sent to a storey and kept under the floor above; the
  window remembers the storey it sent the camera to while the camera has not been moved.
- The collision's picture could not be seen on a drawn floor at the same height (14.708 against 14.71). It is
  lifted 0.04 along each triangle's facing, and a switch shows it through what is drawn.
- "Hide the ceilings" left the sides of domes: it hid only what faces down within 60 degrees. It hides whatever
  leans over by more than 10 degrees.
- A server mark on another storey was picked while one storey was shown alone. Boxes and marks outside the heights
  shown are no longer met (a test).
- The count read "1 drawn triangles".

### Seen and left as it is

- Once the page stopped answering, after many map tabs had been opened and the page's code reloaded twice in
  development. It did not happen again and its cause was not found; the test copy was started again.
- With all floors shown, the pointer reaches a gallery's floor through the drawn glass roof of map 59, which has no
  collision. Hiding the ceilings or showing a storey alone shows what is pointed at.
- The span of map 48 and the floor under it are both "floor 4": storeys are bands of height of the whole dungeon.
- Map 38's drawn floors at 21, 27 and 34.5 have no collision: they are floors only with "what is drawn" chosen.

### The reviews

A fresh reviewer given the diff and the goal, then a second fresh reviewer after the fixes, who found nothing
critical or of weight left.

- Of weight, put right: with a storey shown alone, changing where the floors are read from made the window fail,
  as it named a storey the new floors might not have. Asking for another source shows every floor again, and a
  storey counts as chosen only while the floors as read still have it with the same heights (run, above).
- Of middle weight, put right: the shape without ceilings is the map's own to free with the rest; the storeys'
  count cannot overflow at a height a file makes up (the reader lets in no number past a million, a test); the
  grid's cells grow until there are at most 1,048,576 of them however long and thin a dungeon is (a test).

Left as it is: a dungeon with thousands of triangles that each span the whole of it would make a large grid; no
client's does.

### The suites, on the final code

| Run | Result |
|---|---|
| `cargo test --workspace --no-fail-fast` (without the real-client variables) | 45 suites: 2,833 passed, 0 failed, 65 ignored (13 more than before this part: its own) |
| The floors' tests with the clients of four episodes (the variable set) | 10 passed, the measurement above among them |
| The program's own tests with the real clients | 1,053 passed, 3 failed, 13 ignored: the three recorded on 2026-12-18, which compare the sample clients with counts written into older tests |
| `cargo clippy --workspace --all-targets`, `cargo fmt --all --check` | clean |
| `npm run test:ui` | 1,463 passed, 0 failed |
| `npm run typecheck`, `npm run build` | clean |

Rust added in this part: what each triangle of a layout is, the storeys and the small map (`dungeon_floor.rs`), and
the three commands that give them to the page and save the small map (`map_edit_dungeon_floor.rs`). Nothing in
either writes a `.dg`.

Not run: the game with a thing moved onto a floor; "save the client" into `data.saf`; a dungeon of another episode
in the program; the Game picture, which has no storey, ceiling or collision switch; a dungeon with a floor under
height 0; a drag with a real mouse held by a person.

## 2026-12-19: water and environment (the program, run for real)

Section 14 of the specification. The debug build of the studio with a scratch profile and an Episode 6 client, on
the server map's 3D page, with the "Water and environment" window (World → Water and environment): map 18 (a field
whose water layout, `B1_Water.wtr`, eleven other maps name too), maps 0 and 2 (fields), maps 42 and 60 (dungeons).
Values were typed and chosen in the program's own window and read from the page before and after each; the Game
picture was photographed from the program's window. What was saved went into the scratch profile's change list,
never into the client; the staged copies were read from the profile's folder. What is met and what is not is in
`ACCEPTANCE.md`.

**What the game does, read first** (Episode 6 `Game.exe`; the addresses are in `FORMAT_SPEC.md`, sections 17 and 21)

| Read | Result |
|---|---|
| A water layout | tile size (f32), colour (u32), interval (i32), frame count (i32), a 256-byte name for each frame; the game reads nothing after them |
| Where the water lies | one quad at height 0 (a constant: the file holds no height), from -2048 to three times the map's size on x and z |
| The tile size | three times the map's size is divided by it for the texture coordinate at the far corner |
| The colour and the interval | the colour is each corner's, as 0xAARRGGBB, blended by its alpha; a frame lasts half the interval, in milliseconds |
| Fog on the water | switched off |
| The map's three colours | the third is the fog's colour; the first two are read and no use of them was found |
| The map's two fog distances | read into a scratch buffer and never used: the fog's distances are the player's option, 150 to 200, 200 to 300 or 200 to 400 |
| The sky names | loaded from `data/sky/`: the first is the dome, the other two are sheets at heights 1000 and 1100 |
| Not read | the shader path for water; the dome's shape; how the sheets are blended and whether they follow the eye; any other episode's game |

Three of these were read a second time by hand from the disassembly: the constant height, the two fog distances
going into one scratch buffer, and the division by the tile size.

**The layouts of four clients** (tests, with the real clients)

| Measured | Result |
|---|---|
| Water layouts read, and copied with another tile size | 19; every copy differs from its original in the first four bytes alone |
| Frames in a layout | 27 (2 layouts), 30 (8), 32 (9); none holds a byte after its last frame |
| Fields that name a layout, and that name none | 134 and 10 |
| Layouts named by more than one map | 10, one of them by 23 maps |
| Episode 6: maps whose file holds sky names | all 32 fields; 11 of 64 dungeons |

**The water as drawn** (map 18)

| Done | Seen |
|---|---|
| The window opened | "B1_Water.wtr", tile size 64, colour #ffffff 85% opaque, interval 150, 32 frames with their pictures, "0, fixed by the game" for the height, and the 11 other maps that name the layout. The count over the client's maps took 57 ms |
| The water in the Studio picture | one sheet from -2048 to 3072 at height 0, the texture repeated 48 times, not fogged; the map's plain water plane is hidden while it is drawn |
| The frames | the sheet's texture changed 12.6 times a second (a frame is 75 ms); with "Play the water's frames" off, the first frame stays |
| "Show the water" off, then on | the sheet is gone, and back |
| The Game picture over the map's lowest ground (-10.5), with the water named and with "(no water)" chosen | a sheet over the low ground, and bare ground: 48,813 of 658,900 pixels differ; after Undo the picture is the first again, to the pixel |

**A tile size of the map's own: the eight steps** (map 18)

| Done | Seen |
|---|---|
| 32 typed for the tile size | "18_water.wtr is this map's own layout, made when the map is saved: a copy of B1_Water.wtr with the tile size 32. B1_Water.wtr itself is not changed, and the 11 other maps that name it keep it."; the texture repeats 96 times; one edit |
| Two more sizes typed, then Undo and Redo | still one copy to be made; each Undo and Redo steps one size |
| Save | the change list went from 15 rows to 16, as one change: "Replace Data\world\18.wld" and "Add Data\Entity\Water\18_water.wtr (8208 bytes)". The message names the copy and says the shared original is as it was, and that the map was read again through the list |
| The staged copy read from the profile | tile size 40.0 in its first four bytes; the SHA-256 of every byte after them equals the original's |
| `B1_Water.wtr` afterwards | 8,208 bytes, tile size 64, not in the change list, named by the 11 other maps |
| The page loaded again; the program closed and started again | the map names `18_water.wtr`, the window shows the size saved and the water is drawn with it |
| A folder put where the next staged copy would be written, then a second own layout saved | "world\18.wld was not saved. Its edits are still in this tab." with the system's words; the change list as it was (16 rows, the same ids), no copy left, the tab's 2 edits still there |
| The folder taken away, Save again | saved: 17 rows, the map replaced and `18_water2.wtr` added |
| Another size typed for the map's own layout, Save | "its tile size becomes 80 when the map is saved"; the layout is written again in its place, and the list keeps 17 rows |
| Save as… to a folder | `18.wld` (names `18_water2.wtr`), `18_water2.wtr` (tile size 70, the rest equal to the original by SHA-256) and `18.svmap` beside one another |
| 0 and -5 typed | "‑5 is not kept: a water texture covers 0.01 to 100000 steps."; no edit; the field shows the map's value again |
| "abc" typed, Enter (after the review's fix) | the field keeps "abc" and says "abc is not a number."; no edit |
| "12,5" typed, Escape; then "12,5", Enter | Escape puts 80 back, the window stays open, no edit; Enter makes one edit of 12.5 and the texture repeats 245.76 times; Undo puts 80 back |
| The Game picture with a size typed and not saved (8 for 80) | the water's texture is finer in the picture; undone, the picture is the first again. Nothing is left in the studio's temporary folder afterwards |

**Fog, sky and clouds** (map 18, then dungeons 42 and 60)

| Done | Seen |
|---|---|
| The fog's colour picked | 32, 19, 20 became 48, 80, 112: one edit |
| A drag through the picker (four colours in a row), then the picker left (after the review's fix) | no edit while dragging; one edit when it is left; Undo puts the colour back |
| The sky dome set to `Sky_A1.bmp`, the lower sheet to `clouds01_A1.tga`, the upper to none | one edit each; the dome and one sheet are drawn, at heights 1000 and 1100 for the sheets |
| The file's fog start and end typed, 180 and 420 | one edit each; the window says Episode 6's game does not use them |
| Save, then the program closed and started again | all five values are as saved |
| "Fog drawn": off, near, middle, far, the file's | no fog; 150 to 200; 200 to 300; 200 to 400; 180 to 420. The fog and the empty picture take the map's fog colour; the water is not fogged. Off puts the picture's own fog and colour back |
| "Draw the sky and clouds" off, then on | gone, and back |
| Every preview switch turned, the edit count watched | no edit from any |
| Dungeon 42 | "A dungeon's file names no water layout, and the game draws no water in one."; "This dungeon's file holds no sky names (they would follow its fog, and none is ever added to a file), so it names no sky.", and none to choose; the fog preview works (200 to 400, grey), and is taken back when turned off |
| Dungeon 60, whose file holds three empty sky names | a cloud sheet chosen is one edit, undone; no sky is drawn without a dome |

**The first run of the Game picture, and what it showed**

The first pictures of the Game picture on map 18 showed dry ground where the Studio picture had water. The map's
layout by then was its own, saved into the change list: the Game picture reads the client's files and did not
have it. The studio now writes the layout the map names beside the map file it hands to the Game picture, as the
save would write it or as the change list holds it, and the picture reads it from there before the client's. The
pictures in the tables above are from after that.

### The reviews

A fresh reviewer for the Rust and another for the page, each given the diff and the goal; then a third fresh reviewer
on the fixes, who found nothing critical or of weight.

- Of weight, put right: dragging through the colour picker made an edit, and a step of Undo, at every colour
  passed. The swatch now follows the drag and one edit is made when the picker is left (run, above).
- Of middle weight, put right in the Rust: a map or layout name with letters outside ASCII could stop the program
  where a name was cut; a layout the change list adds was written again in its place whatever its name (now only a
  layout that is the map's own by its name is ever written, and the window is told the same, a test); a layout
  named like a Windows device (`CON.wtr`) is refused; Save as… refuses a layout that would land on the map's own
  file; the pictures sent to the page for one layout are capped at 64 MiB; the Game picture falls back to the
  client's layout when the one handed to it does not read.
- Of middle weight, put right in the page: an answer with the layout's pictures cut short is refused in words;
  text that is no number is no longer dropped without a word, and Escape drops what was typed without closing the
  window (run, above); a colour that was refused does not stay in the swatch.
- Smaller, put right: the map's plain water plane comes back on every way out; the frames start again after the
  sheet is rebuilt; a sheet whose first texture is missing is not left drawn; the preview's fog in a dungeon starts
  in the picture's colour, not black.

Left as it is: the count of the maps that share a layout reads every map of the client at each opening (57 ms on
this client) and stops in words when one cannot be read (`ROADMAP.md`, gap 59); the frames' timer keeps ticking,
and returns at once, while the window is hidden.

Found by the suites and put right: the test that writes every map of four clients back byte for byte compared its
lists with the reader's and did not know the new fog colour list; it does now, and passes.

### The suites, on the final code

| Run | Result |
|---|---|
| `cargo test --workspace --no-fail-fast` (without the real-client variables) | 45 suites: 2,849 passed, 0 failed, 65 ignored |
| The water layouts, the maps' round trip and the coverage tests with the clients of four episodes (the variable set) | 91 passed, the measurements above among them |
| The Game picture's water on a real map (`real_water_where_the_ground_is_low`) | passed |
| The program's own tests with the real clients | 1,063 passed, 3 failed, 13 ignored: the three recorded on 2026-12-18, which compare the sample clients with counts written into older tests |
| `cargo clippy --workspace --all-targets`, `cargo fmt --all --check` | clean |
| `npm run test:ui` | 1,475 passed, 0 failed |
| `npm run typecheck`, `npm run build` | clean |

Not run: the game itself with a map and its own layout (the proof ends at the files and the two pictures); "save
the client" into `data.saf` with an added layout; a client of another episode in the program; a drag through the
colour picker by a person's hand (the page was sent the picker's own events); the layout's refusals on a real
damaged layout (tests only). An own layout made in these runs and named by no map any more (`18_water.wtr`) is
still in the scratch profile's change list (`ROADMAP.md`, gap 59).

## 2026-12-19: monsters, NPCs and the server's map file (the program, run for real)

Section 15 of the specification. The debug build of the studio with a scratch profile and an Episode 6 client, on
the server map's 3D page: map 18 (a field; 84 monster areas, 48 server NPCs and 54 client NPCs when opened) and map
48 (a dungeon with 115 monster areas, walls and one restricted zone). Things were pressed, dragged and typed in the
program's own window and read from the page before and after each; the pictures were photographed from the
program's window. What was saved went into the scratch profile's change list, never into the client; the staged
copy was read from the profile's folder. What is met and what is not is in `ACCEPTANCE.md`.

**What the game reads of a server map, read first** (Episode 6 `Game.exe`; the addresses are in `FORMAT_SPEC.md`,
section 21)

| Read | Result |
|---|---|
| The file | `Data/World/<map>.svmap`, opened when the map is loaded |
| Before the monster areas | the size is kept; the walls, a list of 20-byte records and a list of 12-byte records are stepped over |
| A monster area | six floats (two corners) and a count, then that many records of two 4-byte numbers; the first number of each is kept, the second stepped over; the two heights are read and not used |
| After the monster areas | nothing is read: the NPCs, portals, respawn areas and named areas are not the game's |
| What the kept numbers are for | no code was found that looks at them: their meaning is measured below, not read |

**The server maps of two clients** (a test with the real clients; the counts are the test's own print)

| Measured | Episode 6 client | Episode 8 client |
|---|---|---|
| Server maps, each read to its last byte and written back as its own bytes | 56 | 98 |
| Monster areas, and the records in them | 14,197 and 20,000 | 15,794 and 21,439 |
| NPCs, portals, respawn areas, ladders, named areas | 3,146, 204, 68, 57, 599 | 3,696, 282, 80, 61, 645 |
| Different monster numbers that are rows of the client's monster table | 1,620 of 1,622 | 1,591 of 1,593 |
| NPC type-and-ids that have a look in the client's tables | 1,463 of 1,511 | 1,599 of 1,653 |
| Areas exactly 2 high; the next most common heights | 11,828; 7.35 (1,446) | 12,998; 7.35 (1,441), 0 (133) |
| Areas whose second corner is not the greater | 0 | 7 |
| A spawn added to each map: the new area reads back as asked, and the rest is the file's own bytes | 56 of 56 | 98 of 98 |
| A file to save cut short, cut to nothing, made longer, or with a count changed: refused, nothing written | 56 of 56 | 98 of 98 |

**What is shown** (map 18, then map 48)

| Looked at | Result |
|---|---|
| The Layers list | three headings: "Client's map · 18.wld", "Server's map · 18.svmap", "The picture"; under the last, the switches "Spawn marks", "Monster models", "NPC models" and "Models: X of Y looks found in the client" |
| Spawn marks | a mark over each of the 84 areas with its name ("Maneating Wolf x3 +1 more"); the names are the same size near and far and in the view from above; 87 names after the edits below share 34 pictures |
| A click on a mark | chooses its area; Details shows the area's corners and its monsters |
| Monster models on, then off | on: wolves and boars stand as their models and have no dot (75 of 214 dots drawn); off: 214 dots |
| NPC models on, then off | on: the NPCs stand as their models; off: pins only |
| A named area, a portal, a respawn area | each drawn, chosen and read in Details |
| The outliner | its categories end in "(client)" or "(server)" |
| The Game picture | the areas, marks, names and dots lie over the game's own picture; no models there |
| Map 48 | the marks stand on the dungeon's floors; the server's walls are a red sheet over them; "Restricted zones" lists zone 35 of `world\TacticsZone.zon`, drawn as its outline (0 to 2048 each way) with a read-only card (Restricted 2, heights -100 to 500); Build → Heat lays 0.48 to 33.67 monsters per 10 x 10 steps over the floors, 0 of 115 areas unknown |

**The edits** (map 18; each with Undo and Redo, by the menu unless said)

| Done | Result |
|---|---|
| The pencil beside a monster | a picker of the client's monster table; Maneating Wolf became Maned Wild Boar (220); one Undo, one Redo |
| A count typed | 4 taken; "abc" kept the field open with "must be a whole number" and changed nothing |
| "X to" typed | 780; Undo and Redo |
| Add a monster, then Remove | Wild Boar (103) added and taken out; Undo and Redo of each |
| The panel's Duplicate | 84 areas became 85, the copy one width beside |
| Ctrl+D, then the Delete key | a copy made and deleted; Ctrl+Z and Ctrl+Y |
| A drag with the Move tool | z +33; Ctrl+Z and Ctrl+Y |
| A corner block with the Size tool | 806 to 816 and 567 to 575 |
| Ctrl+click on two spawns | "2 things chosen"; "Move by numbers" (5, 0, 3) moved both, one Undo for both; Delete took both (85 to 83), one Undo brought both back |
| The "Monster area" tool | a box drawn on the ground became a new area, 2 high as most of the map's, empty with nothing chosen and with the chosen area's monsters otherwise; a monster and a count given to it |
| An NPC: Ctrl+D, Delete, Undo, Undo, Redo, Redo, Undo, Undo | server and client NPCs 49/55, 48/54, 49/55, 48/54, 49/55, 48/54, then 48/54 and "All saved": both files at each step |

**Save and reopen**

| Done | Result |
|---|---|
| Save | the change list took `world\18.svmap` as one Replace: 136,912 bytes became 137,020 |
| The staged file against the one opened | the 131,108 bytes before the monster areas and the 2,320 after them are the same; 83 of the 84 areas it had are the same, area 10 differs as edited; the three new areas are as made (the last one's heights 0.86 and 2.86) |
| The program closed and started again | the map opened with 87 areas and the monsters and counts as saved |
| On the final build, after the reviews: the last area made one step wider, saved | the staged file differs from the one before in that area's one corner and nothing else (86 of 87 areas and both ends the same, byte for byte); made narrow again and saved, the file is the earlier one again, byte for byte |

**Found by the runs and put right**

- A monster's dot stood over its model and hid it: a monster drawn with its model has no dot now.
- The names were of unequal size across a wide picture: they are sized by depth in the view.
- A new area drawn on the ground was 0 high while the map's areas are 2 high: it takes the map's usual height.
- A copied NPC's Delete took the server's row only (`ROADMAP.md`, gap 12): the two files' NPCs are paired by the
  nearest of a type and id.
- After that, with the copy and the delete both undone, the copy's client row stayed until older steps were undone:
  steps of both files made one after another are now undone and redone whole (run, the last row of the edits).

### The reviews

A fresh reviewer for the Rust and another for the page, each given the diff and the goal; then a third fresh reviewer
on the fixes. None found anything critical or of weight.

- Of middle weight, put right in the Rust: a saved table file that could not be read again was left as written
  while the save said it failed; it is put back as it was, like one that reads back differently.
- Of middle weight, put right in the page: the most common height of a map's areas was counted by exact float, so
  2 and 1.9999905 were two heights (now counted to a thousandth); every name was drawn again as a new picture at
  each edit (the pictures are shared and kept while used); two server NPCs could both take one client NPC (a client
  row is one server NPC's only).
- Smaller, put right: a test read the wrong base for a damaged file; a respawn area could take the monsters'
  height; an area with a monster the client does not name had an empty name; the read-back's message said what was
  put back in words that were wrong for one caller.

Left as it is: a file put back after a failed read-back would also replace what another program wrote in that
instant (`ROADMAP.md`, gap 72); the list of steps done can grow past its limit of 100 by the steps redone.

### The suites, on the final code

| Run | Result |
|---|---|
| `cargo test --workspace --no-fail-fast` (without the real-client variables) | 45 suites: 2,854 passed, 0 failed, 65 ignored |
| The server maps of two real clients (`every_real_server_map_takes_a_new_spawn_and_refuses_a_damaged_file`) | passed, the measurements above its print |
| The program's own tests with the real clients | 1,066 passed, 3 failed, 13 ignored: the three recorded on 2026-12-18, which compare the sample clients with counts written into older tests |
| The tables' own tests with the real clients | 607 passed, 1 failed, 16 ignored. The one, `every_episode_6_weapon_list_becomes_it2_over_episode_8s_and_back`, is from the first commit and not of this section: it expects each Episode 6 item list to have one of the same name in the Episode 8 sample, and one has none. Not looked into further |
| `cargo clippy --workspace --all-targets`, `cargo fmt --all --check` | clean |
| `npm run test:ui` | 1,481 passed, 0 failed |
| `npm run typecheck`, `npm run build` | clean |

Not run: the game's server with a saved map (the proof ends at the file's bytes and the two pictures); "save the
client" with the edited server map; another episode's client in the program; a damaged file to save in the
program's window (`ROADMAP.md`, gap 71).

## 2026-12-19: effects and animation, the first half (the program, run for real)

Section 16 of the specification, half built: the effect half was run, the animation previews are not built yet
(`ROADMAP.md`, item 14). The debug build of the studio with a scratch profile and an Episode 6 client; things were
pressed and typed in the program's own window and read from the page before and after. Saves went into the scratch
profile's change list, never into the client. Not yet run for this section: `npm run test:ui` whole, `npm run
build`, `cargo fmt --check`, clippy, `cargo test --workspace`, and the review.

**Tests run**

| Test | Result |
|---|---|
| `cargo test -p studio-art --lib -- effects_real added_tests`, with the four real clients | 6 passed. Of every map that places effects, the first, a middle and the last effect row taken out: the file less those 40 bytes with its count one less, the rest read back in order. Episode 4: 77 of 80 maps place effects (10,660 rows; 229 taken out); Episode 5: 88 of 91 (11,785; 262); Episode 6: 100 of 103 (13,950; 298); Episode 8: 137 of 145 (18,910; 409). In every client no map names a missing effect file, no row names a sequence past its file's last, none is negative |
| `cargo test -p data-studio --lib -- rows_tests` | 12 passed: effects added and taken out from the middle, the first and the last give back the first file; a missing row is refused by its number; a remove made on one row is not applied to another |
| `cargo test -p studio-worldview --lib -- without_size_keys` | 1 passed: a picture of an emitter without size keys is 0.3 across; the constant's bytes are the game's `9A 99 99 3E` |
| `tests/ui/effectMath.test.ts` | 23 passed (with the 0.3 picture, 0.15 to each side) |
| `tests/ui/effectInspect.test.ts`, `effectBrowse.test.ts`, `placedEffect.test.ts`, `mapTools.test.ts` | 6, 4, 3 and 13 passed |
| `npx tsc --noEmit` | clean |

**The program**

| Did | Saw |
|---|---|
| The Effects page | listed with Tables, the client's folders and Maps; "1,057 of 2,514 effect files", kinds Effects 1,057, Meshes 1,452, Sets 5; "world" found 55 files |
| `9world_b5.eft` chosen | 24 emitters, 7 sequences, Read-only; Play ran 0.00 to 2.50 of 10.00 s and Pause held; "Alone" on one emitter: "1 of 24 play in the preview"; one unticked: "23 of 24" |
| An emitter without size keys (`elate.eft`, emitter 6, played alone) | its row says "0.3 (no keys)"; its size reads "0.3 world units across, for its whole life" with the game's addresses; each picture the preview drew measured 0.3 by 0.3 (diagonal 0.4243) |
| A texture of `elate.eft` | 64 x 64, "with clear parts"; looked at closely at 256 pixels; "Open" opened it in its own tab as a DXT3 texture |
| A `.3DE` and a `.Seff` chosen | the mesh drawn (1 mesh, 11 vertices, 9 triangles); the set's 162 groups and its textures listed, with no picture (a set is not played) |
| "Edit in its own tab", one emitter's rate from 30 to 45, Save, "Change it everywhere" | the staged copy is the client's 2,520 bytes with 2 bytes changed, both inside the one float; every other byte, unknown fields with them, the same |
| Map 18, effect row 3 chosen on the 3D map page | its card: "Sequence 2" of `Effect\world_r1.EFT`, a list of the file's 9 sequences, "Preview it here", "Open the effect file" |
| Sequence 6 picked in the card | the outliner says row 3 plays sequence 6, one unsaved edit; Undo put back 2 and "All saved"; Redo 6 again |
| "Preview it here", Play | the sequence played in the card (2.00 of 11.00 s after 2 s) |
| "Open the effect file" | `world_r1.EFT` opened in its own tab (30 records, 9 sequences) with its Edit button |
| Delete on effect row 3 (of 25) | 24 effects; the rows after it moved up; Undo 25 and "All saved", Redo 24 |
| Ctrl+D on effect row 0 | 25 effects; the new one plays sequence 2, 2 units off the first |
| Save to the change list, the staged `.wld` against the one before | the same size; the bytes before and after the effect list the same; row 3 gone, the rows after it moved up unchanged, the copy last |

## 2026-12-19: effects and animation, the second half (the program, run for real)

Section 16 of the specification, finished: the animation previews of the 3D map page, the review of the whole
section, and the suites on the final code. The debug build of the studio with a scratch profile and an Episode 6
client; things were pressed and typed in the program's own window, and read from the page and from the picture's
own numbers before and after. Nothing was saved into the client.

**Tests run (on the final code unless said)**

| Test | Result |
|---|---|
| `npm run test:ui` | 1,515 passed, 0 failed |
| `tests/ui/maniMotion.test.ts` | 10 passed: a motion's start, one step for each frame that reaches the file's milliseconds, a swing that turns back and waits, a spin and an orbit that begin again at 360, a move that goes there and back, the matrix against the game's own order of turns, a move of no length that gives no number |
| `tests/ui/mapMotion.test.ts` | 9 passed: vertex frames by the file's milliseconds; a fast screen's part-milliseconds owed to the next frame; the pose of a standing clip; the MANI list; a building drawn once its motion is read; a row's state kept; the buildings counted being the ones in the picture; the page's words; the clock's rules |
| `tests/ui/clientScene.test.ts`, `effectInspect.test.ts` | 4 and 7 passed (what is missing told by kind; "X of N play in the preview") |
| `npx tsc -b --noEmit`, `npm run build` | clean; built |
| `cargo fmt --all --check` | clean |
| `cargo clippy --workspace --all-targets` | no warnings |
| `cargo test -p data-studio --lib -- legacy_models legacy_stage` | 22 passed: every frame of a `.VANI` given at once, byte for byte what each frame's own reading gives; a file without a mesh and one of 5,000 frames refused; a clip's poses against the pose command |
| `cargo test --workspace --no-fail-fast`, with the four real clients | 2,853 passed, 6 failed, 65 ignored. The six are the six of "monsters, NPCs and the server's map file" above (the sample clients' own files against what the tests hold); none is in code of this section. This run was made before the review's fixes to the two commands; the line above ran those again. |

**The program: what moves on a map** (map 18 and map 1 of the Episode 6 client, the Studio picture)

| Did | Saw |
|---|---|
| Map 18 opened, "Play animations" on | the note: "Playing: 1 moving building, 13 vertex models", then with the creatures near, "16 standing clips" |
| The moving building watched (the crown of a tower, MANI row 0) | it turns: 45 new poses in 1.5 s, 33 to 34 ms apart, 3 degrees each, as its file's 33 ms and step say. Before the clock kept the parts of a millisecond it stepped every 48 ms; that was the fault found and mended |
| The vertex models watched | 13 files drawn in 20 meshes (one of them at 2,513 places); 13 meshes change with their file's frames (a flag of 16 frames at 66 ms, a banner of 61 at 33 ms, an eagle of 64, a water flower of 11 at 100 ms); the 7 that stay are the same in every frame of their file |
| The creatures watched | a look of six stands in its standing clip, a new pose every 67 ms |
| "Play animations" off | the building stands as its row places it, every vertex model on its first frame, every creature in its first pose; nothing changed in 2 s; the note: "Standing still: ..."; on again, it all moves |
| The page hidden | nothing changed while it was hidden; it went on after |
| Home and back to the map | the switch was as it was left |
| The Game picture chosen | the note: "Not played in the Game picture: 1 moving building, 13 vertex models"; nothing moves |
| The water with "Play animations" off | it goes on by its own switch (28 pictures in turn, 13 drawn a second) |
| The moving building pressed | Details: "MANI rows, Row 0, Building 26, Animation 0"; its row chosen in the list; the handles on it |
| Its X typed 895, then Undo | it stood at 895 and went on turning; back at 890.56 |
| Hide, Show all | not drawn; drawn and turning again |
| Delete on it | refused: "These rows keep their count in the client's file: the studio does not take them out" |
| Map 1 opened | "Playing: 4 moving buildings, 17 vertex models"; each of the 8 meshes of the 4 took 38 poses in 2 s |
| The first of them pressed | `L_H2_Windmill01_Wing.SMOD`, MANI row 0: a windmill's sails, turning |
| Another pressed | `L_H2_WaterMill_Wing.SMOD`, MANI row 2: a water mill's wheel, turning (43 new poses in 1.5 s) |
| One of the four hidden | the note: "Playing: 3 of 4 moving buildings (1 not drawn), ..."; shown again: "4 moving buildings" |
| A building with one copy duplicated five times (its matrices outgrow their buffer), then Undo five times | six drawn, the picture whole, no error of the graphics card; one again and "All saved" |
| The vertex viewer (Content Browser, a `.VANI`) | "1 part, 24 triangles, 11 frames"; Play ran 0.00 to 0.70 s and began again; one frame on is 0.10 s |
| The skeletal viewer (Tables, a monster's record) | a wolf drawn with 8 clips; its clip played 0.00, 0.59, 1.19 of 2.00 s |

**The program: effects, run again or for the first time**

| Did | Saw |
|---|---|
| The time slider of `9world_b5.eft` set to 4, 7.5 and 1 | "4.00 / 10.00 s", "7.50 / 10.00 s", "1.00 / 10.00 s"; beside it Play, one frame back, one frame on |
| Content Browser, Effects, "Choose its 7 rows" on sequence 2, sequence 6 chosen, "Replace the 7 chosen rows with this" | sequence 2 "not on this map", sequence 6 "7 on this map", one edit to save; Undo: 7 and none again, "All saved" |
| `elate.eft`, whose file says "Warnings 1" | the warning is emitter 0's: "rangeReversed", with its words on the pointer ("minimum above maximum (rate) ..."). A sequence's warnings are now written under its line too |

**The review** (three rounds, each by reviewers who were given the code and not the reasons)

- Round 1, four reviewers: nothing critical, two high. A `.VANI` without a mesh that says it has two thousand
  million frames kept the program reading for as long: such a file, one of more than 4,096 frames, and one whose
  frames times its size pass 256 MiB are refused before the work. A standing clip that did not read was dropped
  without a word: it is kept with its reason, counted and listed in the note.
- Round 2, two reviewers: nothing critical, one high. The count of moving buildings went by the motion's name, so a
  row that names no building, or is hidden, was called moving: the count is now what the picture holds, of all the
  map's MANI rows.
- Round 3, one reviewer: nothing critical or high. Its two middling notes were mended (a row still being read is
  called "being read", not "not drawn"; what is not a file is not called a missing model).
- Mended on the way: a file named twice in one step was read twice; four vertex models could each pass the cap on
  kept frames at once (they are read one at a time now); a model that plays is picked by its own first frame; a
  batch that moves while it is not drawn keeps one waiting range, not one a frame; a batch that grows frees its old
  buffer on the graphics card; a failed motion read is listed at once; a closed effect document is not shown again.
- Left, all small: `ROADMAP.md`, gap 84.

**Not run**

- The older `.wld` world page with a map that has MANI rows.
- A map whose vertex models pass 256 MiB of frames, and a standing clip that does not read: the words for both are
  tested, neither was met in the program.
- An effect row pasted into another map.

## 2026-12-19: foliage, splines, prefabs and the generator (the program, run for real)

Section 17 of the specification, slice by slice. The debug build of the studio with a scratch profile and an Episode 6
client; things were pressed, typed and dragged in the program's own window, and read from the page, from the
picture's own rows and from the staged copy.

### Foliage (the Terrain panel's Foliage tool, map 18)

| What was done | What the program did |
|---|---|
| A group of three tree models (`F_swamp_tree02.smod`, `F_swamp_tree03.smod`, `F_V1_burntree01.SMOD`) with the weights 3, 1 and 0 (the panel said 75%, 25%, 0%), density 40, spacing 3, seed 7; two brush strokes painted the area; Fill area | "rule 1: 33 by rule, 0 by hand, 3 models (...)": 25 of the first model, 8 of the second, none of the third; the picture drew them at once as the models themselves (33 rows in the rule's own layers), one edit |
| Run again with the same seed | the same 33 places, each the same model |
| Seed 8, Run again; seed 7, Run again | other places; then the first 33 again |
| "Height from" on, from the middle height of the first places (92.08) to 1000, Run again | 18 places, the lowest ground under one 92.12 (the area's ground goes from 44.38 to 102.66) |
| Heights 500 to 600 (no ground there), Run again | "The rule rule 1 was not run again: nothing of the area fits what was asked for (...)"; the rule kept its 18 places and the tab its 2 edits |
| "Slope up to" 2 degrees, heights off, Run again | 19 places; the steepest ground under one measured 2.5 degrees over two units (the area's ground goes up to 80 degrees) |
| Both limits off, Run again | the first 33 places again |
| "Keep clear of what stands there by" 2, the same area painted again with no rule chosen, Fill area | "rule 2: 8 by rule": each at least 2.61 beyond the circle of every model the picture draws there (rule 1's 33 trees, radius 8.0 to 11.3) |
| "Erases places", no rule chosen, one stroke of a 24-unit brush across both rules | rule 1 from 33 to 28, rule 2 from 8 to 7; one Undo put both back, Redo took both again |
| The same stroke with rule 1 chosen, over ground already erased | nothing changed, no edit |
| Undo until "All saved" (earlier in the run, 8 edits) | no rule, and no rule's model left in the picture |
| Save | "All saved"; the map read again has 282 rows in its Trees list (247 before), one at each of the 35 places; "8,913 placed" (8,878 before); the staged copy `world\18.wld` is 1,189,319 bytes, 1,400 more than the copy before it (35 rows of 40 bytes; both models were already named in the list) |

Found and corrected by these runs: a rule's places were not drawn until saved (only dots); weights of 3 to 1 gave 17 and
16 of 33 at seed 7 (a plain draw for each place: right over 300 seeds, 75.4% and 24.6%, far off for one), so each
model now holds its share to within one place whatever the seed; a rule run again with the same seed gave the same
spots with other models (it took the shares of its places for weights), so a rule keeps the weights it was run with;
a limit that fits nothing emptied the rule and took it off the panel, and now changes nothing; a rule undone stayed
chosen with no line to show it, so Fill area was off and the next strokes painted an area nothing used; one erase
stroke across two rules took two Undos.

Not run: the erase brush on the older `.wld` page; a group over two placement lists saved (the Rust test
`a_rule_of_several_models_puts_each_place_in_its_own_models_list` covers the file); a rule of more than 16 models
(the panel offers no seventeenth; the save's own refusal has no test).

### Lines, and models along them (the Terrain panel's Road tool, map 18)

| What was done | What the program did |
|---|---|
| Kind "River", "Curved" on, four points clicked on open ground, Finish | "river 1: 25 points, 16 wide" (width 16 and depth 4 set by the kind; the four points and the curve's own between them kept); the ground under it went from 46.36 to 42.34-42.36 at three spots on the curve, and stayed 46.36 at a spot 20 units beside it; one edit |
| Kind "Bridge" (level deck on), model `r1_breakbox01.smod` of the Shapes list, step 3, two points clicked across the river; the dots showed the places before; "Place along the line drawn" | "bridge 1: 21 by rule": 3.00 units apart (the last 0.84: the one at the end), every one turned the way the line runs (2.336 rad); ground and lift together are a straight line from 46.36 to 45.67 at every piece (0.000 off), the lifts up to 3.71 over the river bed; drawn at once as the models (21 rows in the rule's layer); one edit |
| No rule chosen, "river 1" chosen, kind "Fence", `V_F1_villagefence01.SMOD`, side "Left of it" by 10, step 4, "Place along river 1" | "fence 1: 23 by rule": every piece 10.00 from the curve, all on one side, 16 different turns as the curve bends, on the ground (lift 0) |
| Kind "Row of decorations" (step 12, both sides by 8, turned across: set by the kind), a second model `out_warehouse_box01.SMOD` added to the group, "Group in turn" on, "Place along river 1" | "row 1: 16 by rule", 8 on each side, 8.00 from the curve, the two models one after the other |
| "row 1" chosen, step 6, "Place row 1 again along river 1" | the same rule with 30 places, one edit; Undo: 16 again |
| Save (the river, the bridge, the fence and the row: 4 edits) | "All saved"; the map read again has 249 rows in its Shapes list (189 before), the 60 new ones all by the river; "8,973 placed" (8,913 before); the ground in the river still 42.36; the staged copy `world\18.wld` is 1,191,719 bytes, 2,400 more than the copy before it (60 rows of 40 bytes) |

Changed after this run, with a test and not run again in the program: a group in turn on both sides now gives the two
places of a step the same model (in the run above the left side was all of one model and the right all of the other).

Run afterwards, on a path of four points at an open place (560, 160): the kind "Wall" with `R1_XWoodWall02.SMOD`
gave "wall 1: 17 by rule", every place on the line (0.00 off it), 8 units apart on the straight stretches; then a
"Row of decorations" of two models with "Group in turn" on both sides gave 22 places, the two of each step the same
model and the model changing from one step to the next (00 11 00 11...). Undo took each back: All saved.

Not run: "Moved at random", "At random" turns and a weighted group along a line (tests only); a curved line of more
than 256 points' worth (tests only); the Road tool on the older `.wld` page.

### Prefabs (the Stamps panel, map 18)

| What was done | What the program did |
|---|---|
| "Groups on this map": buildings and shapes within 40, Find | 16 groups, the largest first: "Village? 121 rows (86 buildings, 35 shapes), 343 across, at 324, 423", "Camp? 60 rows (60 shapes), 90 across, at 798, 243" (the fence, bridge and row saved by the run above), "Village? 35 rows (24 buildings, 11 shapes), 206 across, at 877, 823" among them |
| Trees within 25, Find | 25 groups: "Forest cluster? 35 rows (35 trees), 126 across, at 982, 604" (the foliage saved by the run above) first |
| Choose on the group of 35 | "35 things chosen" on the map; "Village" written in the kind; the button "Save as stamp (35)" |
| Name "Test hamlet", Save as stamp | the stamp in the list with its picture, its name and "Village" under it |
| The stamp clicked | "Needs 10 files of the client (6 buildings, 4 shapes). All 10 of its files are in this client." |
| "Put down in the middle" over open ground | Buildings from 197 rows to 221 and Shapes from 249 to 260; every one of the 35 new rows stands -318.706, -208.480 from the row it copies (the same step for all); listed under "Linked copies here"; one Undo: 197 and 249 again, "All saved" |
| A second stamp of the kind "Defensive wall" saved through the studio's own command with three rows, two naming files the client has not got; clicked | "Needs 3 files of the client (1 buildings, 2 shapes). 2 of its 3 files are not in this client: nor_this_one_17.smod, not_in_this_client_17.smod. Put down, those rows draw nothing.", in the warning colour |
| "Show" | "Every kind (2)", "Village (1)", "Defensive wall (1)"; with Village chosen only "Test hamlet" is listed |
| Both stamps taken out with their bin | "No stamps yet" |

The words "1 buildings" of that run now read "1 building" (a test holds it; not run again in the program).

Not run: a stamp's kind changed by saving over it (the Rust test `a_stamp_says_what_it_is_and_keeps_saying_it_until_told_otherwise`
covers the file); a kind typed that is none of the seven; groups on a dungeon map.

### The generator (Tools > Generator; map 18, a field, and map 11, a dungeon)

Every plan below was looked at first ("Preview": the status bar stayed "All saved"), then kept with "Apply" and taken
back with Undo. The models are the ones "This map's own" chose: those the map already uses most.

| What was done | What the program did |
|---|---|
| The window on map 18 | "What to make": Forest, Mountain, Valley, Island, Village, City, Road, River, PvP arena, Monster camp, Dungeon decoration. Preview with no place chosen: "Choose its place on the map first." |
| "Choose its place", a click on the ground | "Its place" reads the spot clicked (250, 900; later 160, 800) |
| Forest, reach 60, density 60, seed 7, Preview | "forest 1: 33 places of 4 models", "52% of the ground it scatters over takes no place (52% is too steep, too high or too low)" (measured on the same ground: 1,462 of 2,821 samples steeper than 30 degrees, heights from 2.0 to 81.8); 33 trees drawn as models, all within the reach, the two nearest 12.26 apart |
| Throw away; Preview again; seed 8; seed 7 | no tree left and nothing changed; the same 33 places; other places; the first 33 again |
| The same forest in a crowded place (614.5, 611) | seed 8: "No trees could be placed"; with "Clear of things" off, 49 places: what stands there took the ground |
| Apply; Undo; Redo; Undo | "Not saved: 1 edit of the client's map", 33 drawn; "All saved", 0; 1 edit, 33; "All saved" |
| Mountain, height 50, reach 50 | "The ground is shaped over 102 by 102 units: raised by up to 47.9"; the middle from -3.10 to 42.53 in the preview; thrown away: every probe as before; applied: 42.54 (the file's height step), 1 edit; Undo: as before |
| Valley, depth 20 | "lowered by up to 16.8"; the middle from -3.10 to -19.48; applied the same; Undo: as before |
| Island, height 20 | "raised by up to 18.1, lowered by up to 10.0", "island 1 trees: 14 places of 4 models"; the middle 14.23, the bed round it -10.05; applied as 2 edits, one Undo takes both |
| PvP arena, rim 6, reach 40, floor slot 3 | "raised by up to 6.0, lowered by up to 4.8", "Its floor is painted with ground slot 3", "arena 1 walls: 20 places of 4 models"; the floor level at -3.10; 3 edits, one Undo |
| Village, reach 70, houses 26 apart | "village 1 street: 33 points, 8 wide, 0.2 deep", "village 1 houses: 10 places", "village 1 things: 6", "village 1 trees: 10", and what share of the ground took no place and why; applied as 4 edits with the same 10 houses; one Undo: none left |
| City, reach 110 | the ground levelled ("lowered by up to 38.9"), four streets of 9 points, "city 1 houses: 26 places", "city 1 things: 7", "22 places left out (6 on ground too steep..., 11 where something stands, 5 by a road or a river)"; probes inside it at -3.10 in the preview and the same after Apply (7 edits); one Undo: the ground as before, no house |
| Road with no end chosen | "A road needs the place it runs to: choose it on the map." |
| Road, its end clicked (589.4, 963.5), width 10, depth 1 | "road 1: 81 points, 10 wide, 1.0 deep", "It is 765 units long and climbs 54.7 degrees at its steepest" (the straight way is 459 long over ground from -3.1 to 44.6; the steepest stretch is the last one, up to the end chosen on a bank); 1 edit; Undo |
| River, "Its own way", as far as 120, depth 4 | "river 1: 35 points, 16 wide, 4.0 deep", "It is 129 units long, from ground at -3.1 to ground at -3.1"; 1 edit; Undo |
| Monster camp, reach 30, 10 apart, "Add a monster area over it" | "camp 1: 10 places of 4 models" (one in the middle, the others 18 from it), "camp 1 fence: 32 places" 30 from it, "2 places left out"; Apply: "Not saved: the server map and 2 edits of the client's map", Monster areas 87 to 88, the new area selected ("60 by 60 steps, 0 monsters"); Undo takes the area back, Undo again the camp: "All saved", 87 |
| Map 11, a dungeon: the window | only Monster camp and Dungeon decoration are offered |
| Dungeon decoration in a room, reach 45, density 40, 8 apart, by the walls | "This map's own" took the dungeon's shapes (L_R1_DUN2_3F_light_01.smod and five more); "dungeon 1: 25 places of 6 models", "24 places left out (1 on ground too steep..., 23 where something stands)"; all 25 on the floor and within 5 units of where it ends; Apply: "Not saved: 25 edits of the client's map", 445 things drawn to 470; one Undo: 445, "All saved" |
| The same with "By the walls only" off | 25 places, 15 of them by a wall |
| Arena again on map 18, Apply, Save | "All saved"; Shapes 249 to 277 (the 28 wall pieces, each 45 from the middle), "9,001 placed"; the floor's slot 3 and the rim kept; the change list holds world\18.wld |

Found and put right in this run: a city's streets ran as ramps across the levelled ground (a line of two points runs
straight from the ground under one to the ground under the other, and their ends stood on the slope round the city),
and the preview did not show it; the streets now lie on the levelled ground with a point every 16 units, and the
preview draws the ground as the Rust side lays every edit of the plan (the same call that draws a brush stroke), so
what is looked at is what Apply makes (the city's probes: the same before and after). A road was rounded with a curve
through a few of its points and so cut across ground the way found had gone round (57 degrees where the way found
never passed 27.9); it now keeps the way's own points and only cuts each corner by 4 units.

Not run: a saved map opened in the game; the generator on the .wld page (it is on the map's 3D page only); a river
that is given an end; a valley given a second place; a plan refused by the Rust side at Preview; the monster camp on
the dungeon map. The pictures of this run show little: the 3D view of the test window is 370 pixels high.

### The reviews of this section, and what they changed (run again in the program)

Three rounds, each by reviewers given the code and the goal only. Round 1 found two faults ranked high, both in the
generator's window; round 2 three more of the same root; round 3 one more of it. The root: Preview draws the plan's
ground into the heights every other tool reads as the map's. What was done about it, and seen in the program on
map 18 with a mountain planned at (560, 160):

| What | Result |
|---|---|
| The click that chooses the plan's place, with the terrain's Raise tool armed | The place was chosen; no stroke was made (no edit, the heights as before) |
| A stroke with Raise while the plan is looked at | Refused with "The generator's plan is drawn on the ground: apply it or throw it away first."; no edit; the plan still there |
| End (put on the ground) on a chosen place, and Undo, while the plan is looked at | Each refused with the same words; no edit. After Throw away, End made its edit |
| What the map says its ground is while the plan is drawn | Its own (31.56 at the middle, as before); the drawn ground is the plan's (50.24). The status bar's coordinates under the pointer say 31.6 |
| Throw away | Both the same again, to the last digit read |
| The window closed with the plan on; and closed while a Preview was on its way | The ground as before each time; nothing drawn afterwards |
| Preview, Apply | One edit; the ground the map says and the drawn one are the plan's; Undo: All saved, both as before |
| Finish pressed twice on a drawn path; "Place along" pressed twice | One line; one rule (9 wall pieces) |
| A rule's "Take away" (the Rust side now checks a rule with no places too) | Taken; nothing of it drawn; three Undos: All saved |

Also changed after the reviews, held by tests: an island's shore has no seam behind its middle; an arena's wall
pieces stand clear of what is on the map and one too small for its gates is refused; a road keeps its width clear,
is refused when it ends where it starts, and says how many things it could not go round; a river is a line of 256
points at most; a ground slot that is none is refused; a plan whose line would run off the field is refused; a
model of a rule that no place uses has its name checked; what is drawn for a line, a rule or a painted area is let
go only once its edit was kept; the groups found on a map are forgotten when its rows change.

What the last round found was changed after it and seen in the program as above, but not read by a further
reviewer: the map's own ground answered from a copy while a plan is drawn (`ClientMap.beneath`), and a plan's edit
on its way holding the window. Not run: a new monster area drawn over a plan (the drag made none on the client's
map tab used here; the tools of the server's half read the map's ground through the same answer); a refused Apply.

### The suites, on the final code of this section

| Run | Result |
|---|---|
| `cargo test --workspace` (without the real-client variables) | 45 suites: 2,861 passed, 0 failed, 65 ignored |
| `cargo clippy --workspace --all-targets`, `cargo fmt --all --check` | clean |
| `npm run test:ui` | 1,544 passed, 0 failed |
| `npm run typecheck`, `npm run build` | clean |

## 2026-12-19: advanced editor features (the program, run for real)

Section 18 of the master prompt. Each part below was run in the studio's test copy on the Episode 6 client, map 18
(a field) unless it says otherwise.

### The checks of the placed models (Build > Check the map for problems)

New rules for the client's seven placement lists and its objects (`crates/studio-world/src/placed.rs`): `placed-twice`
(the same model, the same point within 0.02, facing within a degree), `floating` and `underground` (a field only; the
row's own point against the game's ground under it; the distances are the studio's rulings and each problem says the
one it used: trees 6, grass 3, buildings, shapes and VAni 60 above and 30 under), `off-map` and `bad-rotation` (the
loader's own arithmetic, `placement_basis`). A hundred of one rule in one list are named, the rest counted in one line.

| Step | Seen |
|---|---|
| The window opened on map 18 as the client ships it | 11 warnings; four are new: VAni (type 0) rows 275, 2526, 3143 and 4905 "the same model in the same place as row" 272, 2524, 3141, 4902. None floats, lies under the ground or has a bad rotation |
| A click on the row of 275 | 1 chosen; Details shows "Client's place: VAni (type 0), row 275" at 283.29, 20.19, 631.59 |
| Y typed as 120.19 | 1 edit; the list rechecked by itself: the row of 275 now reads "its point is 99.7 above the ground under it (more than 60 is said)", and its twin line is gone |
| Y typed as -79.81 | "its point is 100.3 under the ground (more than 30 is said)" |
| Edit > Undo, twice | Y 20.19, "the same model in the same place as row 272" again, All saved |

Not run in the program: `bad-rotation` and `off-map` of a placed row (map 18 has none and no control of the page
makes one; `placed_models_are_checked_for_rotation_twins_and_the_ground` holds them), and the "N more" line (map 18
has four of a kind at most; the same test holds it at 150). The four twins were not looked at by eye as two models.

### The views: slope, drawing cost and collision (Build menu, map 18)

| Step | Seen |
|---|---|
| Build > Slope of the ground | The ground is coloured (yellow from 23 degrees, red from 45); "20.3% of the ground is 45° or steeper; the steepest is 88.4°"; a texel is 2 x 2 units (512 a side); ten steepest places listed, each a button that flies there |
| Build > Load, "Drawing cost", Count again | "The busiest 5% of the cells that hold any: 4,136 triangles or more in 32 x 32 steps"; "Counted: 565,608 triangles of the 8,720 placed rows drawn now, of 143 different files"; the busiest cell "29,776 triangles, 20 rows of 3 files at 784, 240" |
| Build > Collision of the placed models | "544 placed rows of 56 files have a collision mesh: 21,079 triangles the game collides with and never draws"; the scene holds 112 instanced meshes of it (lines and a faint fill a file) with 544 rows and 21,079 triangles; "61 files placed here hold no collision mesh: a character walks through their 212 rows", listed with their rows |
| Each collision mesh against the model drawn with the same matrix | All 56 files matched a drawn model; the collision's box lies in the model's (15% of its size allowed) for 50, and sticks out of it by 2 to 5 units for 6. Mirrored the other way in z the meshes fit worse for 11 files and better for none (overshoot 37.2 against 5.5 units in all), so the meshes stand as the models do |

The collision meshes come from a new read of the .SMOD's second half (`studio_art::legacy::collision`, command
`legacy_model_collision`); the reader validated them before and kept none. Not run: a dungeon map (both views say
where its own collision is drawn; read, not opened), a file that does not read (`collisionFacts` holds it), the
"Seen through the models" switch off, and the slope after a terrain edit under the open window.

### Find and replace, and the repair of missing files (Edit > Find and replace, map 18)

| Step | Seen |
|---|---|
| Find "breakbox" (part of the name) | "Found: 40 rows of 4 files": Shapes r1_breakbox01.smod 32 rows, 02 3, 04 3, 03 2, each with Choose |
| Find `*box0?.smod` (a pattern) | 58 rows of 6 files (the two warehouse boxes too) |
| Find `r1_breakbox0?.smod`, Replace with `r1_breakbox01.smod` | Listed before anything is written: 02, 04 and 03 "→ r1_breakbox01.smod", each "the client has it" with the file's picture; box 01 is not listed (it would keep its name); the button reads "Replace in 8 rows". Choose on a line: "3 chosen" |
| Replace in 8 rows | "Not saved: 3 edits"; the map now holds r1_breakbox01.smod 40 rows |
| Edit > Undo, once | All saved; 32, 3, 3 and 2 rows again: the three edits are one step |
| Find "r1_breakbox03", Replace with "r1_brakbox03" | "2 rows: the client has no such file"; the button reads "Replace in 0 rows" and is off; ticking "Also the 1 file the client does not have" makes it "Replace in 2 rows"; pressed: 1 edit |
| Repair missing files | "3 files the map names are not in the client: 4 rows draw nothing": Shapes r1_brakbox03.smod (2 rows) with r1_breakbox03.smod proposed first, "one letter apart", with its picture, and boxes 01, 02, 04 and "leave it as it is" to pick; Music bgm_frt01.wav and bgm_frt02.wav, as the client ships map 18, with "no file with a name near it" |
| Repair 2 rows | 2 edits; the list is down to the two music files; r1_breakbox03.smod has its 2 rows again |
| Edit > Undo, twice | 1 edit, then All saved |

The first run of the pattern replace showed that one Undo took back one file's edit only: `withOps` wrote the edits
unjoined, which the Content Browser's "Replace the chosen rows" had too when the rows named several files. It now
joins them (`library/replace.ts`), and the run above is the one after that. Not run: a replace while the generator's
plan is drawn (it goes through the same refused edit as the others), music and sound names replaced, a name over
255 characters, more than 200 files found.

### Differences: the models drawn, and any two world files (Build > Changes, map 18)

| Step | Seen |
|---|---|
| From the first kept copy of the client's map to the map now, Compare | "2 moved, 128 appeared, 2 went away, 0 changed"; "124 models are drawn where they stand or stood"; the scene holds 65 instanced meshes of the changed models, 551 part instances green (appeared) and 37 blue (moved); the picture shows the appeared trees green on the hill |
| From "A world file on disk (.wld)": Pick the file (the app's own Open dialog) names a later copy of map 18 saved to a file; to the first kept copy | "2 moved, 1 appeared, 124 went away"; the same models are drawn red where they stood; the words say only the client's half is compared and nothing is written to the file |
| A second client opened (Episode 5); From "Map 18 of the client EP5 · data.sah" to the map now | "2 moved, 129 appeared, 1 went away, 5 changed": NPC rows 48 to 53 appeared, sounds 30, 35, 37, 39 changed, the ground changed; 125 models drawn, one of them red |
| A file that is no world file picked (a server map's bytes named .wld) | Nothing drawn; the note "the client's map cannot be compared: Scene requires an original DUN or FLD world" |

Rows are now compared by the file each names, not by that file's number in one version's list of names, so another
client's copy of a map, or the same map with its names in another order, compares row for row
(`crates/studio-world/src/rows.rs`); the ground, which stands nowhere, reads "changed" where it read "appeared" and
"went away" (`moved.rs`). The first run drew the models seen through everything and a model near the camera washed the
whole picture green; they now stand in the picture as the placed models do and the dots are what is seen through.
Not run: more than 96 different files changed (the rest keep their dot, said in words), a file over 256 MB, a version
whose model files this client lacks, a dungeon.

### Folders as layers, a folder's members, and named snapshots (map 18)

| Step | Seen |
|---|---|
| World Outliner grouped "By my folders": the folder "Village houses" (4 things) | Its heading has "Choose everything in the folder", a lock and an eye, beside rename and take out |
| The folder's eye | The four rows read "hidden"; the picture draws 8,456 triangles fewer and the houses are gone from it (picture before and after); "Choose everything in the folder" chooses nothing; `outline.json` in the map's own folder holds `"hidden":true` for the folder, and nothing of the map's files changed (All saved) |
| The page loaded again | The folder is still hidden: its eye is on and the picture draws the same 1,158,091 triangles |
| The eye again, then "Choose everything in the folder" | The houses are drawn again; "4 chosen" |
| The folder's lock, with its four things chosen | They are let go ("Nothing chosen"); the rows read "locked"; "Choose everything" chooses nothing; a click on one of its rows says "That is locked: it is not chosen or changed until it is unlocked (Unlock all, or its folder's lock in the list)"; the file holds `"locked":true` |
| World > Versions: "Before the bridge" typed, Take | "The snapshot "Before the bridge" is kept."; first in the list, in gold, "Snapshot: Server map and Client's map"; chosen, both halves read "The same as now." and Bring back is offered |
| The same name in another case, Take | "There is already a snapshot named "before the BRIDGE". Nothing was kept"; the list is as long as before |
| World > History of the saves | The first line is "Snapshot: Before the bridge"; its Take back is off: "A snapshot is not a save: there is nothing to take back. Versions brings a snapshot back" |
| Versions: the snapshot chosen, "Not a snapshot" | It reads "Server map and Client's map saved" like any save's copy; the history file holds no name |

The test profile was left as it was found: the folder shown and unlocked, no snapshot. Not run: a snapshot past the
300 records (the unit test fills the history and the snapshot and its copies stay), the 100 snapshots' limit (unit
test), a snapshot brought back, a hidden folder of server rows, a folder hidden while the generator's plan is drawn.

### Recovery after a crash, and what the history keeps (map 18, the studio killed for real)

The studio's process was ended by force (no shutdown of its own) each time "killed" is said.

| Step | Seen |
|---|---|
| Map 18 opened with nothing kept | No offer over the picture; the map's own folder holds no `unsaved-*` file |
| Find and replace: 3 edits of the client's map; a moment later | `unsaved-client.json` in the map's folder: `"count":3`, the file the edits began on, and the three replaces as the tab holds them |
| The last server portal taken out (which takes its client's portal with it) | "Not saved: the server map and 4 edits of the client's map"; the folder holds `unsaved-client.json` (4), `unsaved-server.json` (when, and the copy's SHA-256) and `unsaved-server.svmap` (136,984 bytes) |
| Killed, started again, the client's Maps page | Map 18 carries "Unsaved edits kept" |
| Map 18 opened | "All saved", and over the picture, under the walked mark: "The client's map had 4 edits that were not saved when the studio stopped (kept ...)" and "The server map had edits that were not saved ... Bringing them back changes 1 row: Portals row 1: taken out.", each with Bring them back and Drop them (picture) |
| With the offer waiting: 3 edits of the tab's own, then Bring them back for the client's map | "This tab has edits of the client's map of its own: save them or undo them first. Nothing was brought back."; the file on the disk still holds the 4 kept edits, not the tab's 3 |
| The tab's own edits undone; Bring them back for each half | "4 edits of the client's map are back in this tab, not saved"; "The server map's edits are back: Save writes them."; "Not saved: the server map and 4 edits of the client's map"; 8,999 placed (9,001 before), one portal of each half left; the offer is gone |
| Killed a second time, map 18 opened | Both halves are offered again: brought back, they were this tab's unsaved edits and stayed kept |
| Drop them for the server map | Asked first ("They are removed from the disk and cannot be brought back. The map's files stay as they are."); after the yes the server's two files are gone and the map reads "All saved" |
| Bring them back for the client's map, then Edit > Undo until "All saved" | A moment later no `unsaved-*` file is left: edits all taken back are kept no longer |
| 3 edits again, the tab closed with "Discard and close" | `unsaved-client.json` was there before the close and is gone after it; the map opened again offers nothing |
| A kept file that does not read (written by hand), map 18 opened | "What was kept of the client's map's unsaved edits cannot be read, so it cannot be brought back: ... key must be a string at line 1 column 3", with Drop them only; dropped after its question |
| World > Versions | "Kept for this map: 28 saves and 0 snapshots, in 22 copies of 17.9 MiB on the disk. Past 300 saves the oldest go by themselves; a snapshot stays until it is made no snapshot." |
| "Keep only the last" 3, then 500 | The button is off: "A map keeps at least its last 5 saves"; "The map has 28 saves kept: none is older than the last 500" |
| 20, Remove the older | Asked: "The 8 older saves and the copies only they name are removed from the studio's own folder: those versions cannot be compared or brought back afterwards. Every snapshot stays, and the game's files are not touched."; after the yes: 20 saves in the list, "in 17 copies of 15.3 MiB"; on the disk 22 files (18,783,977 bytes) became 17 (15,998,947); the oldest save left still compares with the map now |

Not run in the program: a Save ending the keeping (the unit test saves the server map and finds nothing kept; the
client's half takes the same branch as its edits all undone, which was run); kept edits of a client's map that changed
since (the words are unit tested; the Edit view's "Apply them to the file as it is now" is an earlier section's); a
record of edits larger than 96 MiB; a studio closed by its own "Discard and close" with a map open (what was kept stays
and is offered at the next open); a trim of a history that holds snapshots (unit test). Edits made in a `.wld`'s own
tab, outside a map's tab, are not kept this way. The last moment of edits before a crash (about 1.5 seconds, more
after a slow write) is not on the disk yet.

### Dependencies: what the map's models need, and what names each (Build > Dependencies of the models, map 18)

| Step | Seen |
|---|---|
| The window opened | "8,719 rows of this map name 142 model files, which name 470 textures; 188 textures are named by more than one model. The client has every one of them."; the list "Models (142)" starts with R1_Grass_Ani02.VANI, "Moving models (type 0) · 2,513 rows · 1 texture" |
| That model chosen | The picture: on the left "This map: 2,513 rows" and eleven of the client's maps (world\0.wld ... world\105.wld) with "and 1 more", the model in the middle, its texture R1_Grass_Ani02.dds on the right, 13 lines joining them; under it "Entity\VAni\R1_Grass_Ani02.VANI 12 of the client's maps name it." |
| A click on the texture's box | The texture in the middle, "Named by these models": R1_Grass_Ani02.VANI (2,513 rows), a button that goes back to the model; under it Entity\Texture\R1_Grass_Ani02.dds |
| Textures, "Textures of several models" | bld__wood06W.dds 17 models, bld__wood07W.dds and F_V1_House_aa06.dds 11 each, fv1church21.dds 10 |
| "housest01" typed, the model chosen | F_V1_housest01.smod, Buildings, 1 row, 21 textures: "This map: 1 row" and 7 maps on the left, 12 textures on the right with "and 9 more" (picture) |
| A row made to name a file the client lacks (Find and replace, r1_breakbox03 to r1_brakbox03, asked for) | The window follows the edit: "Not in the client: 1 model file is not there."; "With something missing" lists r1_brakbox03.smod in red, "Shapes · 2 rows · not in the client"; chosen: "Entity\Shape\r1_brakbox03.smod: the client has no such file, so these rows draw nothing. 0 of the client's maps name it." |
| "Fly to one of its rows", then Edit > Undo | The camera went to a row; "All saved", and the window reads "The client has every one of them." again |

Not run in the program: a model whose texture the client lacks and a model file that does not read (map 18 has
neither; the unit test of the command runs both on a made client, and the page's words for them are unit tested); a
map with more model files than are asked about at once (48; map 18's 142 were read in three calls). The window shows
models and their textures only: an effect's textures, a model's animation files and the sounds are not followed.

### A rotation that is none, a place off the field, and where the placed models are densest (map 18)

| Step | Seen |
|---|---|
| The tab's "Client map" view, Edit, Buildings: Up Y of row 0 typed as 0 (its up is then 0, 0, 0) | The cell reads 0; one edit |
| X of row 1 typed as 5000 (the field is 1024 wide) | The cell reads 5000; "Not saved: 2 edits of the client's map" |
| Back on the 3D page, Build > Check the map for problems | 13 warnings (11 before). "Client's map Building 0: its forward and up make no rotation (one has no length, or they point the same way), so the game draws nothing of it"; "Client's map Building 1: it stands off the field" |
| A click on the line of Building 0 | 1 chosen |
| Edit > Undo, twice | "All saved" |
| Build > Load, "Placed models" | The ground is coloured cell by cell; "The busiest 5% of the cells that hold any: 82 or more in 32 x 32 steps."; the busiest cells listed ("193 at 592, 880", "159 at 400, 496", "145 at 304, 464"); a click on the first flew the camera from 789, 28 to 592, 80 over it |

### The reviews of this section, and what they changed (run again in the program)

Round 1: three reviewers, each given the code and the goal only (the Rust of the section, its TypeScript and React,
and the paths that keep data, read for failures nobody is told of). None ranked a fault critical. Ranked high, each
read in the code and found true, and what was done:

| Found | Done | Seen |
|---|---|---|
| A save left behind by "Keep only the last N saves", or by the 300-save limit, could be read against an older copy of a half than its own: a save that did not change a half is read from the save before it that did, and with that one gone the next older copy answered. Bring back and Take back would then have put back another map and said "back as it was". The limit could also remove the only copy of a half saved once | `thin` (`store.rs`): the first save left after one that went is given each half's copy as it was just before it, and that copy is kept; `sha_at` reads it, Take back asks `sha_before`; one rule for the trim and the limit | Tests: every save left reads the same copies after a trim as before it, twice over; a half saved once is still known after 301 saves of the other; a save is taken back to the copy whose record is gone. Program (map 18): 22 saves trimmed to 20: the oldest left (a save of the client's map alone) carries the server map and the client's map as they were before it, the 19 copies stay, and it compares with the map now ("1 moved, 127 appeared, 1 went away, 1 changed"); the newest save taken back from the History, and saved |
| The server map kept against a crash was written over its one copy before its record: a studio stopped between the two had a record and a copy that did not match, and neither the edits before nor the newer ones came back | The copy is `unsaved-server.<its SHA-256>.svmap`: the new one is written beside the old, then the record, then the old one goes. A record whose name of a copy is no SHA-256 is refused (it is read from a file) | Tests: a newer copy without its record leaves the kept one readable; a damaged copy is written again. Program: the file under its new name moments after a server edit; gone at once with Undo; back with Redo; the studio killed; both halves offered and brought back ("the server map and 4 edits of the client's map") |
| What a closing tab had kept and could not remove was passed over in silence, and offered at the next open as not saved | `forgetKept` answers why, and the close says it; so does a tab whose client changed | Read; no way to make the removal fail was found in the program's window |

Ranked lower and changed too: a snapshot that is refused (its name taken, none, or the hundredth) wrote the save's
record before it was refused, and now writes nothing (test); a kept record that reads as text and says nothing this
studio wrote counted as "none kept" and could be written over, and is now a problem said in the offer (test); the
write of a tab's edits waited for a pause in the editing, with no end to the wait, and now runs one wait after the
first change however long the editing goes on; after a Save or the last Undo the kept files went a wait later, and
now go at once (program: no `unsaved-*` file at the first look after "All saved"); a failed removal of kept edits
was said as a failed keeping; an answer to an offer arriving after its tab closed began keeping for a closed tab; a
failed close of a client in the studio's own part was not said; Build > Changes showed an answer under another
choice when the choice changed while it was read (program: the choice changed mid-read shows nothing until Compare
is pressed again), and said "Nothing is different" of a half one end had no copy of (now "was not compared", with
which end); the Dependencies window asked the client again at every edit of the map; a model whose list has no
folder was called "not in the client" though the client was never asked, and a texture whose name gives no file
likewise; the shapes read for the coloured models were read again and not freed when the files changed; after a
trim whose list could not be read again the old list stayed; the twins of the placed-model check cost the square of
the rows that share a model and a point (a grid now, 64 rows a cell).

Left as they are, and in `ROADMAP.md` (gaps 93, 95 and 98): the pairing of rows that have no place; a kept copy
trusted by its size when written again; the small things.

Round 2: two reviewers who had not seen the code before, given what changed and the rule each change is to keep (the
Rust, and the TypeScript and React). Neither found a fault ranked critical or high. The Rust reader traced removals
on both sides of a snapshot, a snapshot of one half, a record made no snapshot and then removed, repeated trims and
gaps in the numbering, and a kill at each point of the kept server copy's write and removal, and found the rules
kept. Ranked medium or low, and changed after it: "Pick the file" during a comparison left Compare off; the
Dependencies window still coloured and filtered as missing what was never looked for; after a trim whose list could
not be read the window said "No copy is kept yet"; an answer to an offer arriving after the tab's client changed
began keeping in the other client's folder; a failure of one half was told again whenever the other half's write
went well; a write that failed after its tab closed was still said; a twin exactly at the edge of a cell could be
missed (the cells are twice as wide now); a snapshot of a map with no half saved wrote the save's record before it
was refused. These last changes were not read by a third reviewer; the suites below ran on them.

Left as they are: two studios open on one profile at once are not kept apart by the one-writer rule (it is one
program's); a kept copy written and then not named, because the history could not be written, stays on the disk
until the next trim; a write or removal that failed is told and not tried again until the next edit; the kept
server copy's time is not written again when its bytes are the same.

### The suites, on the final code of this section

| Run | Result |
|---|---|
| `cargo test --workspace` (without the real-client variables) | 45 suites: 2,882 passed, 0 failed, 65 ignored |
| `cargo clippy --workspace --all-targets`, `cargo fmt --all --check` | clean |
| `npm run test:ui` | 1,572 passed, 0 failed |
| `npm run typecheck`, `npm run build` | clean |

One full run of `cargo test --workspace` earlier in this section stopped at one failing test whose name was not
caught (2,121 passed, 1 failed, before the review's changes). It did not happen again: four full runs since were
whole, and so were six runs each of the `data-studio` and `studio-world` suites alone. It is not explained.

## Sections 2 to 6: the file's own bytes, the formats and the picker (2026-12-19)

The owner asked for sections 1 to 6 to be whole before section 19. What was built is in `ACCEPTANCE.md`'s first
tables; what was run is here. The runs in the program used the test copy and a folder made for them: map 18 of the
Episode 6 sample (1,187,187 bytes) as `world\18.wld`, the same bytes as `world\18.old`, and the same with 7 bytes
added as `world\19.wld`.

### A map known by its first bytes, and one with bytes after its last list

- `world\18.old` is listed as "legacy-wld / known by its first bytes" and opens as a map on a double click, with
  Map, 3D, Environment and Edit. Its 54 NPCs are read with their facing and patrol points (23 have some).
- `world\19.wld` opens with Map, 3D and Environment and no Edit. Its note and the title of its Read-only badge
  say: "This map holds 7 bytes after its last list that the studio does not read, and what the game does with them
  is not known. It is shown as far as it reads and is not edited here…". The Edit view asked for by its command
  was refused: "world\19.wld is shown, not edited, and nothing was changed.", with the same reason.

### What an edit keeps, and a row's identity

On `world\18.wld`, in the Edit view's own commands: a building's X and Z set, the first two rows taken out, a
building added, an NPC added and an NPC's id set.

- Each value set came back with what it took the place of (`was`: "790.99365", "828.0717"; the NPC's id "82") and
  the SHA-256 of its row's whole bytes.
- The 198 rows became 197. Their identities read "2", "3", "4", "5", "6" … and "+4.0" for the added one; row 3,
  the file's own row 5, showed the file's values beside the edited ones, and the added row none.
- In the page: a typed X showed in the changed colour with the title `333.5 (the file holds "789.08844")`.
- Painting slot 10 was refused: "The game draws only a field's first 8 ground slots: slot 10 would leave a hole in
  the ground". Painting slot 8 of a field with 7 was refused as before.

### A save that proves each edit

Eight edits in one save: the move, the two removes, the add, the new NPC, the NPC's id, a raise of the ground with
the places on it following, and a road. Proving them and writing took 116 ms (the Edit view of the same edits 60
ms). The staged copy is 1,187,175 bytes, 12 fewer: two 40-byte rows out, one in, and a 28-byte NPC. Against the
file: 174 heights differ, no ground slot, and the last 817 bytes are the same. The `.orig` and `.bak` the save left
are the file's bytes. The map opened again reads 55 NPCs.

The tests of the proof (`map_proof_tests.rs`, `proof_tests.rs`): every kind of edit the tab keeps is proven
against the file before it; a right edit beside one changed byte elsewhere is refused; a value said to be another
is refused; roads and scatter rules are proven as they are laid.

### The picker's cells (the Game picture)

`cargo test -p studio-worldview`: 37 passed, 2 ignored (the two measurements). The cells give the linear search's
answer on 8,000 made-up rays and on 5,760 rays a view of each real map below (asserted in the measurement).

| Map (things) | View | Trying every thing | With the cells |
|---|---|---|---|
| made up, 9,000 | camera | 11.9 µs a pick | 2.0 µs |
| made up, 50,000 | camera | 70.1 µs | 9.8 µs |
| 0 (13,632) | across / down | 20.3 / 27.0 µs | 10.5 / 12.7 µs |
| 1 (65,899) | across / down | 169 / 101 µs | 71.5 / 7.9 µs |
| 2 (50,926) | across / down | 85.7 / 77.9 µs | 16.4 / 11.3 µs |
| 18 (8,594) | across / down | 16.6 / 14.8 µs | 9.0 / 5.9 µs |

One run each, development build, other builds running beside it. Making the cells takes 0.7 to 7.6 ms, once when
a map opens. What is left of a pick is the triangles of the models a ray meets.

### The writers of `.mani`, `.vani`, `.wtr` and `.smod` on the four real clients

`cargo test -p studio-art` with the sample clients:

| Format | Files | Result |
|---|---|---|
| `.mani` | 207 motions | each written back byte for byte, and changed in the changed field's bytes alone; none refused |
| `.vani` | 471 files, 919 meshes | each copied byte for byte and changed in its own bytes alone; longest texture name 31 |
| `.wtr` | 19 layouts (frames: 27, 30 or 32) | each read and copied with another tile size; none holds a byte after its last name |
| `.smod` | 9,276 files, 45,767 meshes | 5 refused by the reader and never copied (0, 2, 1, 2 by episode, as before); the others copied byte for byte, 9,270 with one vertex moved and a texture renamed and put back |

Every one of the 45,767 meshes holds its texture name with one NUL after it. The studio's own import wrote a new
model's name without the NUL; it writes it with one now (`model_import.rs`), and its test reads it back in that
form.

Two real tests fail as before this work (`mesh_write` and `convert` on one Elf `.3dc`, noted above). Three tests of
the studio fail with the samples because the Episode 6 sample was changed on 2026-12-15 (its `data.sah` holds one
more entry and three more `.itm` rows than the tests name): `real_tests::each_sample_opens…`,
`extract_real_tests::each_extracted_folder_of_the_samples_opens`,
`glb_replace::tests::the_sample_clients_rows_go_out_and_back`. None is of this work.

### The water layout's colour, frame time and frames (map 18's own layout)

In World > Water and environment, on the map's own layout `18_water2.wtr` (tile 80, colour `FF FF FF D8`, frame
time 150, 32 frames): the colour typed as `20 40 60 80`, the frame time 90, frame 2 named `B_caust05.dds`, and a
frame `B_caust00.dds` added. The panel said: "when the map is saved it is given the colour 0x80604020, the frame
time 90, 33 frames as listed, and nothing else in it is changed", and "a frame is shown 45.0 ms". A frame time of 0
was not taken. Four edits, saved ("All saved").

The staged layout is 8,464 bytes (16 and 33 names): tile `00 00 A0 42` as it was, colour `20 40 60 80`, the time
90, the count 33. Frame 2 reads `B_caust05.dds` and frame 33 `B_caust00.dds`; the frames not named keep their
bytes (`B_caust00.jpg`, `B_caust02.jpg` … as the client holds them: the game reads the last three as `dds`).
Against an older copy of the layout, the bytes that differ are the tile's (set in an earlier run), the colour's,
the time's, the count's and five of frame 2's name.

### The format profile

The client's Inspector, on the test folder: "Format profile Episodes 4 to 6", and opened: `data.sah` "The number
after SAH is 0, and the root folder has no name.", `.wld` "Twelve bytes follow the effects…", `.smod` "The
collision is a count, then that many meshes.", `.ani` "A character's clips are in its race's ANI folder."
`cargo test -p studio-art profile`: 3 passed (a dungeon whose twelve bytes hold a 1 reads by one profile and is
refused by the other).

### The asset index (section 4), on the real clients and on folders made for it (2026-12-20)

- **The index.** `legacy_assets` on the Episode 6 client: 40,122 files, 35,061 of them in the 21 folders the game
  reads from (world 214, dungeon 649, field 633, building 545, shape 1,456, tree 387, grass 278, `VAni` 133, `MAni`
  61, object 13, entity texture 4,122, water 155, terrain detail 125, effect 4,413, character 12,326, monster 6,489,
  NPC 1,812, sky 43, sound 1,072, music 52, sound back 83). 2,317 file names stand in more than one folder (the
  first: `cl.tga` at the root and in `Sky`). Check client > Check client shows the folders as a table before its
  check is started, each as the client spells it: `World\Dungeon` is `world\dungeon` there and `Sound\Back` is
  `Sound\back`.
- **In the background.** The Episode 5 client (24,628 files) opened in 27 ms; its index, asked 1.5 seconds later
  for the first time, answered in 4 ms.
- **Spellings, letter case, and a texture in the wrong folder.** A folder made with `WORLD\18.wld` (map 18),
  `terrain\DETAIL\r1_grass.DDS` and `Entity\Texture\R1_Rock.dds`: the index names `WORLD` and `terrain\DETAIL` as
  the world and terrain detail folders; the map's `R1_Grass.tga` is found; its report reads "Terrain:
  Terrain\Detail\R1_Rock.dds is not in the client (slot 1; a file of that name stands at
  Entity\Texture\R1_Rock.dds, where the game does not read a terrain texture)", with the four other textures the
  folder lacks, 5 missing in all.
- **The missing report.** Map 18 on the Episode 6 client: "Nothing this map names is missing from the client."
  The same map in a folder that holds only its world file: 6 terrain textures by slot, and the map still opens
  with every row (198, 189, 242, 298, 817 and 6,847 placements, 26 effects, 57 NPCs), not read-only.
- **Music and sounds.** Before: map 18's `bgm_frt01.wav` was looked for at three paths and found at none (it is
  `Sound\Music\bgm_frt01.wav`), so the report and "Hear the map" counted the map's music as missing. After: found
  at `Sound\Music`; `bg_mzone003.wav` at `Sound\Back`; the library offers 52 music files from `Sound\Music` and 83
  sounds from `Sound\Back`. Maps 0, 1, 2, 18 and 45: every music name in `Sound\Music`, every sound in
  `Sound\Back`. Episodes 4, 5, 6 and 8 each have both folders (37/47/52/52 and 82/83/83/86 files).
- **Dependencies.** Build > Dependencies of the models, map 18: "Beside its models this map names 40 files: 6
  terrain textures, its effect file with 15 textures and 1 mesh, 2 music files and 15 sound files. The client has
  every one of them." (`legacy_art_map_depends`: 14 ms.) In the folder with only its world file: "28 are not in the
  client. The effect file is not in the client, so what its rows draw with is not known." (Before the review this
  map was answered as one that names no effect file.)
- **Check client.** On the Episode 6 client in 3 seconds: 40,122 files, 34,330 fine, 8 groups flagged (none for a
  terrain texture), 4 groups not checked, and apart from both: "2317 file names stand in more than one folder of
  this client. Listed are the 253 with a file in a folder a map's files are read from", 552 files, the first
  `Data\Entity\Texture\A8_rock.dds` "Also at Data\Terrain\Detail\A8_rock.DDS".
- **Loading by parts.** The 3D view of map 18, sampled while it opened: "Loading the models: 0 of 142", then 6,
  14, 32, 56, 88, 116, 138, with the ground up from the first.
- `cargo test -p studio-sah assets` with the samples: 8 passed.

### The reviews of sections 2 to 6, and what they changed (run again in the program)

Three rounds, by reviewers who were given the code and the goal and not the reasoning.

- **Round 1** (four reviewers): no critical finding, four high. A value typed in the Edit table was lost when its
  row scrolled out of the page or another cell was opened (the typed row now stays in the page, and a cell opened
  hands the open one on first). The edits a stopped save kept were forgotten on the disk although the file did
  not take them. A save did not prove which rows it took out, nor what an added row or name held. A stroke or a
  road silently stopped at the ground's limits. All fixed; the proof now names the rows that go and the bytes of
  each row and name that comes.
- **Round 2** (three reviewers, on the fixes and on the asset index): no critical, four high. A map that names an
  effect file the client lacks was answered as one that names none. The list of names in more than one folder
  had no size limit. "Take out" on a file could be sent twice. A number refused in the Water window was replaced
  by the old one. All fixed. Fixed with them: the index and the library's counts are read again when the
  client's change list is written (they were read again only on a save or a close); an added portal, music zone
  or sound is proven byte for byte; a height half a step outside the range is refused; the edits a stopped save
  kept stay on the disk while one of them is only listed.
- **Round 3** (two reviewers, on those fixes): none critical or high. Changed after it without a fourth reading:
  the folder a client's change list is kept in is found once, not at every asking; Enter on a refused value
  keeps it in its field and a save with one in its field says so; a colour typed another way is not marked
  refused. What is left is `ROADMAP.md`, gaps 100 and 102.

Run again in the program after the fixes, on the test copy:

- The Edit view of map 18 in the test folder: "abc" typed as a building's X and Enter: the message "X of row 2:
  "abc" was not kept. Edit 1 was refused: "abc" is not a number", and the field is back with "abc" in it, marked
  as not kept, with the keyboard; Escape shows 300.25 again; no edit was kept.
- "Take out" clicked twice in one turn on a file: one edit.
- 444.25 typed as a row's X and left in its field, then Save all: "Saved 1 document", the field closed, the cell
  shows 444.25, "no edits", and the staged file read back holds 444.25 in that row.
- The Water window of map 18: tile size 0 and Enter stays "0", marked, with "0 was not kept: put it right, or
  press Escape."; leaving the field sends nothing; Escape shows 80 again.
- The save of 19 edits of every kind on map 18 (a value set, a row taken out, a file added three ways, an effect,
  a music zone and a sound added like a row, two boxes, an NPC and a portal added like a row and empty, a file
  replaced, the last tree file deleted, a stroke, a road, a scatter rule over two lists), with the stricter
  proof: none refused, proven and staged in 213 ms.

### The suites, on the final code of sections 2 to 6

- `cargo fmt --all --check`: clean. `cargo clippy --workspace --all-targets`: no warning.
- `cargo test --workspace`: 45 suites, 2,987 passed, 0 failed, 67 ignored (the real-data tests are not part of
  this run: they need the samples named on the command line).
- `npm run typecheck`: clean. `npm run test:ui`: 1,584 passed, 0 failed. `npm run build`: built.

## 2026-12-20: rendering and performance (the program, run for real)

Section 19 of the specification. Everything here was run on this PC (24 cores, an RTX 5090 Laptop GPU drawn through
Direct3D 11) in the test copy of the studio, on the real Episode 6 sample client, which was never written to: its
map 1 is the largest sample (67,875 placed things, 65,909 instances of models, 280 model files). "The page" is the
studio's own work for a picture and "the card" the graphics card's, by its own clock (the browser's
EXT_disjoint_timer_query_webgl2, which measures here). The page was the production build (`npm run build`)
unless a line says otherwise; the development build is slower and is only the "before".

### What was built

- What a view does not see is not drawn: the placed things stand in cells of 128 steps, a view asks the cells and
  then each instance, and a batch draws only the instances seen (`livePlaces.ts` `cull`, `clientScene.ts`). Name
  labels out of view are not drawn and cost no draw call.
- A tree of boxes over each model's triangles for picking (`pickBvh.ts`), built at a model's first pick.
- A dragged row moves one instance: no list, no batch and no panel is built again.
- The ground after a brush: only the samples of the box that changed are written and sent again.
- All grass is drawn (it was thinned to 20,000 rows), with a kept setting for how far it is drawn.
- Build > Performance: thirteen counters, "Measure this view", "Measure the whole map", Copy. A "Frame" cell in
  the status bar.
- The Game picture (the Direct3D tool): per-instance culling, a triangle tree for its picks, and its own counters
  sent to the page and shown in the same window and status bar.
- The writer's refusal of more than 100,000 placements says the numbers.

### The pictures, measured

"Measure this view" draws the view again and again for three seconds. Middle / 95 of 100 under, in milliseconds.

| Map 1, view | Pictures a second | The page | The card | Draw calls | Triangles | Instances in view |
|---|---|---|---|---|---|---|
| Before this section (development build), from above | 74 to 77 | not measured then | not measured then | 2,611 | | |
| As it is, from above (final build, just after the studio started) | 107 | 6.4 / 8.6 | 7.3 / 8.2 | 1,833 | 4,252,845 | 63,496 of 65,909 |
| As it is, from above (final build, later runs) | 146 to 154 | 5.9 / 8.3 | 5.9 / 7.6 | 1,833 | 4,252,845 | 63,496 of 65,909 |
| As it is, a middle view | 233 to 483 | 1.7 to 2.3 / 2.9 to 3.6 | 1.4 to 3.2 / 1.9 to 3.9 | 639 | 1,466,015 | 7,888 |
| As it is, a close view | 366 to 589 | 0.9 to 1.1 / 1.6 to 2.0 | 1.6 to 1.7 / 1.7 to 2.6 | 284 | 1,099,995 | 1,090 |
| As it is, from above, the picture filling the window (1682 x 893) | 154 | 5.7 / 8.2 | 5.8 / 6.3 | 1,833 | 4,252,845 | 63,496 |
| Filled to the limit (99,915 instances), from above | 96.6 | 6.8 / 10.6 | 8.1 / 9.2 | 1,833 | 17,874,606 | |
| Filled to the limit, a middle view | 203 | | | 721 | | |
| Filled to the limit, a close view | 318 | | | 331 | | |

- Every view holds 60 pictures a second (16.7 ms a picture) with room, at the format's limit too.
- The same view on the same build gave 107 pictures a second once, just after the studio had started, and 146 to
  154 in later runs; the page's time was the same (8.3 to 8.6 ms for 95 of 100) and the card's a little lower.
  Why the first run was slower was not found. The rows give both.
- The size of the picture hardly matters here: 1054 x 372 and 1682 x 893 measure alike.
- The rows at the limit were measured on the production build of earlier the same day, before the review's
  fixes; those fixes do not touch how a picture is drawn, and the limit was not measured again after them.
- The limit: map 1 was filled to 99,915 instances by proposals of 34,006 more placements in the test copy's tab
  (never saved into the sample client). A proposal that would pass 100,000 is refused: "The rule perf-100k-8: The
  map would hold 104763 placements in its lists together: the most a map takes is 100000", and nothing changed.
- A map with exactly 100,000 placements through the program's own commands, in a scratch client: the edit
  1,174 ms, the save 1,172 ms, opened again in 1,048 ms, one more row refused; it opens in the map page (91,652
  trees listed). That scratch folder has no model files, so its picture shows marks, not models.

### One row dragged at the limit

- With 99,915 instances drawn, a row dragged through 48 moves: every move was drawn, 10.3 ms from the move to
  its picture in the middle, 11.7 ms for 95 of 100, 12.5 ms the longest. The page's work for the picture 3.0 ms.
- Under the browser's profiler a move is 16 ms of work, 2.1 ms of it working out what the view sees and about
  2 ms React's. Before this section (development build) a move was 48.3 ms of work.

### A map opening

Map 1 from the click on Open (timed from the click, not by the harness's fixed waits):

- First picture after 86 ms; the ground (2,205,946 triangles) after 941 ms; all 280 model files read after
  6,990 ms, four at a time, each drawn as it came.
- 1,623 frames were drawn meanwhile: 18 took over 17 ms and one over 50 ms (the ground's own build, 223 ms).
  None took over 50 ms while the models came in.
- "Asset requests waiting" counts them: 244, 219 and 210 were read a second or two into three readings of the
  map, and 0 once it was read.

### Picking

- `tests/ui/pickBvh.test.ts` on this PC: one shape of 49,928 triangles, 10,000 rays: 5,135 ms trying every
  triangle, 18.0 ms through the tree (75 ms for the first pick, the tree's building included), 9,730 hits, the same
  hit and the same distance for every ray. A ray that goes between two sheets of 20,000 triangles each tries at
  most 64 triangles and meets none.
- 100,000 placed rows over 2,048 by 2,048: taken in 98 ms, 1,000 picks in 21 ms, one row moved and found again in
  7 ms.
- In the program a click's pick on map 1 says 0.1 ms ("Last pick").

### The ground

- A dab of a brush on map 1: "Last ground update" 0.2 to 0.5 ms (0.40 ms in the last run: one stroke of Raise,
  the heights' sum up by 897; Undo, and the sum was as before to the last digit, "All saved").
- A stroke's end draws again only the box that differs; it used to draw the whole ground again (35.8 to 39.4 ms).

### What a picture leaves behind

Counted with the browser's sampling heap profiler, collected objects included, map 1 from above, 435 pictures:

- 227 KB a picture in all. All but about 2 KB is made inside three.js's own renderer (its lists of what to draw,
  at 1,833 calls).
- Ours, what is left: the stage's loop 0.7 KB, working out what the view sees 0.7 KB (map 1 has four moving
  buildings, so it is worked out for every picture), one matrix for each moving building.
- Taken out in this section, each seen in the profiler before and gone after: the labels' sizing (about 20 KB a
  picture for 835 labels), the small map's camera mark (1.3 KB), pairs made to be taken apart in the stage's loop
  (it was 1.2 KB), the lists of the animation and of the view.

### Memory

- Map 1 holds 1,019 textures (326 MiB) and 2,092 shapes (52.4 MiB), counted from their own sizes.
- Leaving the map's tab for another map: the renderer's memory went from 817 MB to 581 MB.
- Reading map 1 again three times ("Load again"), counting the buffers made and freed on the graphics card: 7,419
  made and 7,419 freed each time. Before a review's finding was fixed 276 were left each time (the instances'
  matrices: one buffer for each model file).
- The World Outliner holds 14 rows in the page for 67,875 placed things.

### Measure the whole map

- Map 1: 64 places of 256 by 256 steps, each looked at from 355 steps away, 16 pictures each: 7.2 s. 2.3 ms at
  the quickest place, 4.4 ms at the middle one, 7.3 ms at the slowest ("No place takes longer than the 16.7 ms a
  picture has at 60 a second"). The slowest: 7.3 ms at 640, 896 (the page 6.2 ms, the card 7.3 ms, 1,086 draw
  calls, 1,744,783 triangles); then 7.0 ms at 384, 1,152 (642 calls); 6.7 ms at 640, 1,664 (985 calls).
- Stopped after four seconds: "26 of 64 places (stopped)", the places timed in full kept, and the camera back
  where it was to the last digit (1024, 1675.75, 188.75, turned 0.9 down).
- Copy: "What was measured is on the clipboard."; with the window not in front the browser refuses and the page
  says so: "Not copied: Failed to execute 'writeText' on 'Clipboard': Document is not focused."
- While the Game picture shows, both measurements are off (their buttons are disabled) and the window shows the
  game picture's own counts.
- An earlier run of this measurement in the same hours gave other numbers (15.6 s, 15.0 ms at the slowest): the
  page had not been loaded again after the build and still looked less steeply down. It is not counted.

### The Game picture

- Map 1, a close view: the tool's time 0.77 ms a picture, the card's 0.16 ms, 735 draw calls, 4,169 of 65,905
  instances in view, 878,915 triangles, 752 textures (232 MiB), mesh memory 65.6 MiB. From further off: 1.1 ms,
  0.4 ms, 1,723 calls, 21,968 instances. The status bar shows the tool's rate (28 a second), time and triangles.
- "Asset requests waiting" and "Last ground update" say "not reported" there; "Last pick" says a time after a pick.
- Its real-client test (`real_maps_are_measured_with_everything_drawn_and_with_what_is_in_view`, run with the
  samples named on the command line) draws every view with everything and with only what is in view: 0 pixels
  differ in each.

### Found on the way and fixed

- With a terrain tool on, the buttons that lie over the picture ("Load again", "From above") took no click: the
  tool swallowed every left click inside the picture's box. A press on a control there is now the control's
  (`terrain/useTerrain.ts` `onControl`). Run: with Raise on, a click on "Load again" read the map again and
  nothing was dabbed; a stroke on the ground still raised it.
- `the_index_is_made_once_for_the_client_and_again_when_its_change_list_moves` failed in one run of the whole
  Rust suite: three tests opened a client of the same bytes under the same number, and what is kept of a client
  is kept for the whole program by those two. Each test's client now has a size of its own; the four tests of
  that file passed six runs in a row.

### Reviews

Round 1, three readers who were given the code and the aim, not the reasons: React (none critical or high;
three of medium weight fixed: the whole-map measure now puts the camera back on every way out and gives up on a
stage that draws nothing, a measurement cut short or made of the Game picture is not reported, a rate that is
stale or of another start is not shown); Rust (none critical or high); the culling, picking and ground code (one
high: a ground patch out of view that already waited for a part of itself was sent only that part when all of it
was asked for, so it could come into view with old heights; fixed and tested. Medium, fixed: the pick tree tried
every triangle for a ray that met none; the instances' buffers on the card were left when a batch grew and when a
map was closed; the card's time kept an old value after a spoilt one). Round 2, a fresh reader on the fixes: none
critical or high; its one medium (a batch whose first part was never drawn could keep one buffer) fixed. What
was left is `ROADMAP.md`, gap 103.

### Checks on the final code

- `cargo fmt --all --check`: clean. `cargo clippy --workspace --all-targets`: no warning.
- `cargo test --workspace`: 45 suites, 3,009 passed, 0 failed, 70 ignored (the real-data tests are not part of
  this run). `cargo test -p studio-worldview`: 56 passed; the game view's 71 passed.
- `npm run typecheck`: clean. `npm run test:ui`: 1,604 passed, 0 failed. `npm run build`: built.
- After the Rust suites ran, only the page's code changed (the review's medium finding, the small map's mark,
  the stage's loop, the terrain tool's clicks): the UI suite, the typecheck and the build were run again on it.

## 2026-12-20: undo, redo and the history (the program, run for real)

Section 20 of the specification. Everything here was run on this PC in the test copy of the studio (the
production build of the page; the bundle loaded was checked against the build each time), on map 18 of the real
Episode 6 sample client, opened straight from its archive with no project. The client was never written to: a
"save" here is a save into the studio's change list, whose eighteen kept copies were hashed (SHA-256) before the
first run and compared after each run named below. "The tab" is the server map's tab, which holds both halves:
the client's `world\18.wld` as a list of edits, and the server's `18.svmap` as a table with its own steps.

### What was built

- Undo after a save. Each save of the client's map keeps what it did to the change list (the changes it took
  out, with their copies' bytes, and the ones it put in), in memory, under a size the user sets
  (`map_edit_steps.rs`, `changes/swap.rs`). With no edit of its own left, the tab's Undo steps back over its
  last save: the list holds again what it held before, every file of the save with it, and the save's edits
  are the tab's own again, not saved. Refused, with nothing changed, when that save is no longer held or the
  map is not as that save left it.
- Redo after a save: what Undo took back before a save can still be made again after it.
- The history memory: 256 MB unless set, 0 to 16,384, set in the History panel (and in Settings); 0 keeps no
  save; with less room the oldest saves go at once; no more than 1,000 saves whatever they hold.
- A History panel with three lists side by side: the client's map, the server's map, the list's folders and
  labels. Every step is named in words, a line marks what is saved, and a click on a step walks there.
- The server map's steps in words (`step_words.rs`, the command `table_steps`), and the next step's name on the
  Undo and Redo buttons.
- The list's folders and labels have Undo and Redo of their own (200 steps).
- A change of both halves is taken back and made again whole from every place Undo is asked: the toolbar, the
  keys, the table's own Undo, each list in History, the Terrain panel; also after a save.

### Every kind of edit, taken back and made again

Each was made, taken back with Undo and made again with Redo, with the button's title naming the step each time.
A value typed (X of a building, "Takes back: Row 3 of place0: x …"); a turn (yaw); three things put on the slope
as one step and taken back by one Undo; Duplicate (197 buildings, 198, 197, 198); Delete; a label given ("…
labelled "The inn""); a folder's eye ("Folder "Village houses" hidden"); a Raise stroke on the ground (the sum of
the heights 9169259.08, then 9169494.6, back, and again); a paint stroke; ground slot 6 given
`A1_Grass_Road.tga`; the water layout's frame time (120) and colour (`18_water2.wtr`); a rotation repaired (up
0,0,0 to 0,1,0); and on the server's side a field of a monster area ("Changed x0 of row 0 of monster_areas"), a
row duplicated ("Added row 87 to monster_areas, and 4 more with it"), a row deleted ("Removed row 70 of
monster_areas"), and a portal deleted with its client half (Portals 4, 2, 4, 2; "Undone, both halves: 2 things
deleted"). Escape in the middle of a stroke: nothing changed and the edits kept stayed 12.

### Undo and Redo over a save

- Three edits saved, then Undo: its title read "Steps back over the last save of the client's map, then takes
  back: …"; after it the change list was the one from before the save in everything but its next number, and
  all eighteen copies had their first hash. Redo made the edits again ("Not saved: 3 edits").
- Two saves, walked back in History ("Undo back to …, stepping back over a save", then "Undo every step"): the
  list was equal to the one before after each, and the panel's head went from "2 saves … 2.3 MB of 256 MB" to
  1 and to 0.
- A save of five files as one change (the server's map, the client's map, two coverage pictures, the water
  layout), then Undo: the client's four files were the copies from before the save. After every step of the
  server's map was undone too and the map saved, every copy had its first hash.
- 205 edits saved as one save (1.6 s), then Undo over it (0.08 s): "Not saved: 204 edits", the last one to
  make again, and the head back to 0 saves.
- The same in the tab's "Client map" view: on its Edit page an edit, Save, Undo ("Steps back over the last
  save …" then "Undo stepped back over the last save of world\18.wld: …"; X 745.25 back to 744.71875), Redo;
  saved again, and Undo and Redo on its 3D page. All eighteen copies had their first hash after it.
- Refused, the map changed since: the map was saved a second time by the studio's own commands, as another tab
  would. Undo said "world\18.wld changed since that save (by another tab, or in the change list), so Undo does
  not step back over it. Nothing was changed.", the tab kept its step, and the history memory held 2 saves.
  After the other save was stepped back, the same Undo worked.
- Refused, no longer held: with the panel hidden the memory was set to 0; Undo said "The studio no longer
  holds world\18.wld as it was before that save, so Undo stops here: …. Nothing was changed.", and then offered
  nothing more.
- A change of both halves behind a save that cannot be stepped back over (the other save as above), asked from
  the server's list: the first press changed nothing (Portals 2, both lists as they were) and said "… was not
  taken back and nothing changed. Undo again takes back its server half alone: its client half then stays as
  it was saved"; the second took the server's half ("… is taken back in the server's map only …", Portals 3).
  With the other save stepped back, the client's list took its half back (Portals 4); saved; every copy had
  its first hash.

### The history memory

Typed in the History panel's field: "abc" was refused with "Type a whole number of megabytes, 0 or more." and
"99999" with "The most is 16,384 MB.", both left in the field and marked; 256 gave "The history memory is 256
MB." and the head "holds 0 saves …: 0 MB of 256 MB"; a save then gave "1 save …: 1.1 MB of 256 MB". Set to 0:
"The history memory is off: no save of a map is kept for Undo.", the head said so, and at once Undo was off and
the client's list empty. A save at 0 ended "Undo will not step back over this save: the history memory is set
to 0 MB (in the History panel)."; at 1 MB "… what it replaced takes 1.1 MB, more than the history memory (1 MB,
set in the History panel)."; Undo was off after both. Back at 256 a save was kept again.

### At least 200 steps

205 values typed into one field, 0.14 s apart: all 205 became steps, in order (typed faster than they are
applied, they waited their turn). "Undo every step" took all 205 back in 79.9 s (X back to 744.72, "All
saved"), "Redo up to" the newest made all 205 again (84 s, with a test suite running beside it), and after the
save and the Undo above "Undo every step" took the 204 back. Every copy had its first hash at the end. The
server map's 500 steps and the list's 200 are held to by unit tests.

What an edit costs as the tab's edits grow, by the studio's own reading of the map: 17 ms with 1 edit kept,
46 ms with 10, 187 ms with 50, 405 ms with 100, 537 ms with 150, 675 ms with 205. One Undo or Redo by the
toolbar at 205: 0.67 to 0.81 s. This is `ROADMAP.md`, gap 104.

### Found on the way and fixed

- A change of both halves was taken back in its client half only when Undo had first stepped back over a save:
  the step read the page's older copy of the tab's edits, and the record of such changes was put back only on
  one of the two pages. Run after: "Undone, both halves: 2 things deleted" by the toolbar and from the
  server's list, and "Redone, both halves".
- History's walk in the server's list stopped early ("Undo changed nothing, so it stopped here"): the table's
  Undo answered before its step was done. The same in the client's list for Redo, where a walk of 205 steps
  stopped at the third. Both now answer at the step's end; the 205 steps were then walked both ways.
- The line "saved" in the server's list stayed where it was after a save.
- The Undo button named the server's step for a change of both halves.
- The panel's head went on saying "1 save … of 256 MB" after the size was set to 0, and Undo went on offering
  the step back: what the memory holds is now read again when its size is set, and at every save and step
  back, of any tab.
- The history memory could be set only in Settings, a page that opens only when the client was opened as a
  "project" (the owner works without one): the field is now in the History panel, and the words of a save that
  was not kept point there.

### Reviews

Round 1, three readers who were given the code and the aim, not the reasons. Rust: none critical or high. React:
none critical or high. Silent failures: two high, both in the step back over a save: an error could be answered
after the list had already been put back (the map read once more at the end), and the save's edits were not put
back in the tab if its edits had changed while the step back was asked for. Both fixed and tested: nothing
after the step back can answer as a refusal, and the edits of the save asked about always come back, before any
the tab took meanwhile (`putBack`). Of medium weight, fixed: a refused step back let the table's Undo take the
server's half of a change of both halves at once (now nothing changes at the first press, see above); a list
whose steps could not be read again in the middle of its walk left the other lists waiting for good; a size
being typed was replaced whenever any tab saved; the refusals of the list itself were not counted as a
conflict; a save that was not kept now says why (the reason was dropped), lets go of its map's older saves,
which nothing could reach, and keeps nothing where the settings cannot be read, saying so; a client's own save
lets go of the saves kept for it; a step of several values of one row named a nested entry a "row". What was
left is `ROADMAP.md`, gap 104.

Round 2, a fresh reader on the fixes: none critical, one high, made by round 1's own fix. A step back over a save
held the saves kept and then waited for the change list, while a save of the client holds the list and, since
that fix, then lets go of the saves kept for it: started together, each would have waited for the other for
good, and every later save and Undo of a map with them. Fixed at the root: the list is taken first everywhere
(`map_edit_steps.rs` `back`, `swap.rs` `back_held`), with a test that fails on the old order ("each would wait
for the other", run so) and passes on the new. Of medium weight, fixed: after the server's half was once taken
alone behind a refused save, the next change behind the same save went alone at its first press; now each is
asked about afresh. Small, fixed: an old "could not be read" stayed by the memory's field after a later reading
worked. After these the studio was built and started again and the runs of "Undo and Redo over a save" that
touch them were made again on the final code (the refused step back pressed twice, with the same words and
counts; the Edit page and the 3D page; a model's file replaced, taken back and made again): every copy had its
first hash.

Round 3, a fresh reader on the lock order alone, who traced every taker of the two locks: none critical or high,
and no path that takes them the other way round or takes one twice. Of medium weight, not changed (the code had
passed its checks; `ROADMAP.md`, gap 104): a step back over a save that is no longer held now asks for the
change list before it finds that out, so with a second studio holding that list at that moment it answers "held
right now by …, nothing was changed" where it would have said "no longer holds"; asked again it says so.

### Checks on the final code

- `cargo fmt --all --check`: clean. `cargo clippy --workspace --all-targets`: no warnings.
- `cargo test --workspace -j 6`: 45 suites, 3,024 passed, 0 failed, 70 ignored (15 more than section 19's:
  twelve of the saves kept and their lock order, three of the steps' words).
- `npm run typecheck`: clean. `npm run test:ui`: 1,619 passed, 0 failed. `npm run build`: built.
- The Rust suites were run after the last change to the Rust code, the UI suite, the typecheck and the build
  after the last change to the page's; the runs in the program named under round 2 were made on that build.

## 2026-12-20: the headless tests (the program, run for real)

Section 21 of the specification: a tool beside the editor that inspects, checks and times a client's files
without a window, and ends with a code a script can read. Everything below was run on this PC with a debug
build, through `world-editor.exe`, on the four sample clients (Episodes 4, 5, 6 and 8, each a `data.sah` with
its `data.saf`, opened for reading only) and on scratch copies. Which build: the single starts on Episode 4's
whole client (the first table, but for `--test-effects`, `--benchmark`, `--screenshot` and `--test-gizmos`)
and the times of `--test-all` were taken one after another on the build before the second review's changes,
which touched no trial of a map; on the build of the final code `--test-all` was run again on all four
clients, side by side (115 to 258 s), and gave the same exit codes and the same count in every cell, and every
other start below was run on that final build. The runs in the studio ("The program's own saves") were made in
a test copy of that earlier build too; the second review changed none of the code they run. The release build of the final code (`cargo tauri build
--no-bundle`) was started as well: `--test-gizmos` there, with the page the exe carries, gave the same 934
checks and exit 0 in 1 s, and `--test-all` on one map exit 0. The historical
figures the specification names (251 maps, 1,622 effect files, 9,732 changed effect values, 205 handle checks)
were not reproduced and are not claimed: the numbers here are the ones these runs gave.

### What was built

- `world-editor.exe`, a small console program beside `data-studio.exe`: it starts the studio with the same
  arguments, hands it the console, waits, and ends with its exit code (0 held, 1 a file refused or a trial
  failed, 2 wrong arguments or a place that is not there; 3, with the reason, when the studio stopped any other
  way). Every check is the studio's own code.
- The starts: `--inspect`, `--validate`, `--roundtrip`, `--test-structural`, `--test-edits`, `--test-terrain`,
  `--test-dungeon`, `--test-water`, `--test-svmap`, `--test-effects`, `--test-all`, `--test-gizmos`,
  `--benchmark`, `--screenshot`. A place is a client's `data.sah`, a folder, or one file. Each prints one JSON
  report: what every file holds, each trial's words ("ok…", "skipped: why", "failed: why"), and for the maps a
  count of each trial over all of them.
- Every map a trial changes is changed in memory, written to a scratch folder of the run, flushed and read again
  from the disk before it is checked; the scratch folder is removed at the end. No file of a client is written.
- A map, a server map or an effect the program stops on is refused in those words and the others still run. A
  start that asks for one trial and runs it on no map fails. A dungeon or water layout the client holds and the
  reader refuses fails its trial.
- Two saves of the program itself, owed from the owner's answers (`QUESTIONS.md`, question 3): a save into a
  client kept as a folder now opens every file it wrote again, before the file takes its place and in it, and
  takes every file back when one differs; a map put back from its kept versions now keeps what the change list
  held as the map's `.bak`, and the first the map ever held as its `.orig`.

### Every start, on one client (Episode 4: 80 maps)

| Start | Exit | Time | What it gave |
|---|---|---|---|
| `--inspect`, `--validate` | 0 | under 1 s each | 80 maps read by the client's rule; "no trial was asked for, and no file was written" |
| `--roundtrip` | 0 | 1 s | save: 80 ok |
| `--test-structural` | 0 | 1 s | add (400 buildings in, saved, read again, out, the file byte for byte): 80 ok |
| `--test-edits` | 0 | 19 s | edit: 69 ok, 11 skipped ("the map has no place"): "moved, turned, tilted, copied and removed; five edits undone and redone" |
| `--test-terrain` | 0 | 17 s | terrain: 29 ok (every field), 51 skipped ("a dungeon has no ground") |
| `--test-dungeon` | 0 | 2 s | dungeon: 51 ok (every dungeon), 29 skipped ("a field has no dungeon layout") |
| `--test-water` | 0 | 2 s | water: 27 ok, 53 skipped ("the map names no water layout") |
| `--test-effects` | 0 | 54 s | 440 effects, each written back the same; 6,994 emitters; 7,818 values changed and set back; none unread, none failed |
| `--test-all` | 0 | 87 s | all of the above in one report (table below) |
| `--benchmark` | 0 | 2 s | the table under "Times" |
| `--screenshot` map 1, map 10 | 0 | 2 s, 1 s | two pictures, below |
| `--test-gizmos` | 0 | 1 s | 934 checks, none failed |

On one loose map (`world\18.wld` of a scratch folder that holds the map and nothing else, a field, with `ep6`
after its path): `--roundtrip`, `--test-structural`, `--test-edits` and `--test-terrain` each ended with 0 and
their trial "ok"; `--test-dungeon` ended with 1, its trial skipped ("a field has no dungeon layout"), and
`--test-water` with 1 ("skipped: the client has no Entity\Water\B1_Water.wtr"), each with the note "The …
trial this start asks for ran on no map: each map says why it was skipped." Without `ep6` every one of them
ended with 1 and the map refused: "This client's episode is not known, and the file reads by both Episodes 4
to 6's rule and Episode 8's: the studio does not pick one. … Name its episode after the path: ep6 or ep8." A
map that is not there (`none.wld`, and `none.eft`, `none.svmap`) ends with 2 and "… cannot be read: The system
cannot find the file specified." A scratch map the reader refuses ("Unsupported trailing world environment
data") ends with 1 and those words.

### Every map, effect and server map of four clients (`--test-all`)

| | Episode 4 | Episode 5 | Episode 6 | Episode 8 |
|---|---|---|---|---|
| Maps (fields, dungeons) | 80 (29, 51) | 91 (33, 58) | 103 (34, 69) | 147 (48, 97, and 2 refused) |
| Placements read | 379,993 | 486,713 | 558,882 | 740,823 |
| Save unchanged (case A) | 80 ok | 91 ok | 103 ok | 145 ok |
| 400 buildings in and out (case B) | 80 ok | 91 ok | 103 ok | 145 ok |
| Move one place; and move, turn, tilt, copy, remove, undo, redo (case C) | 69 ok, 11 with no place | 81 ok, 10 | 89 ok, 14 | 123 ok, 22 |
| Terrain (case E) | 29 ok | 33 ok | 34 ok | 48 ok |
| Dungeon (case D) | 51 ok | 58 ok | 69 ok | 96 ok, 1 skipped |
| Water (case F) | 27 ok | 31 ok | 32 ok | 44 ok |
| Trials failed | 0 | 0 | 0 | 0 |
| Effects (written back the same; emitters; values changed and set back) | 440; 6,994; 7,818 | 535; 8,817; 9,492 | 1,057; 18,720; 18,420 | 969; 17,018; 16,878 |
| Server maps in the client (case G) | none there | none there | 56: save 56, edit 56, damaged 56 ok | 98: save 98, damaged 98, edit 93 ok and 5 skipped |
| Exit, time | 0, 87 s | 0, 110 s | 0, 167 s | 1, 177 s |

- Episode 8 ends with 1 for its two maps the client's own reader refuses, `146.wld` and `147.wld` ("name 1 of
  the music list holds a control byte, and the client reads no such name"), the same two as on 2026-12-18. No
  trial failed on any map of any client. Its one skipped dungeon names a layout the client does not hold; its
  five skipped server maps have "no area, portal, ladder or NPC to move".
- Terrain, on each field: a layer's texture replaced, the ground sculpted, the ground painted, coverage painted
  into the map's own coverage texture, a layer added where the field has fewer than eight (24 of 29, 25 of 33,
  25 of 34 and 29 of 48 fields; the others say "the field has all eight"), each step saved and read again, then
  undone and redone. Coverage was painted on 28, 32, 34 and 48 fields (one field of Episode 4 and one of
  Episode 5 have no coverage texture that is square and four texels wide or more, and say so).
- Dungeons: the layout's file written back byte for byte, and its storeys found. More than one storey in 33, 39,
  46 and 62 dungeons. `login.wld`: 3 storeys (at 3.0, 36.0, 44.0). `Login2.wld`: 1 storey at 16.5, found from
  its collision triangles. `login3.wld`: 6 storeys. `login01.wld` (Episodes 6 and 8): 5 storeys.
- Water, on each map that names a layout: the map given a layout of its own with another tile size, as a copy
  under its own name; the shared layout is not what the edit writes ("the shared World.wtr, which 16 other
  map(s) name, is not what the edit writes; undone and redone").
- Server maps: written back with nothing changed, byte for byte; the first row of an area, portal, ladder or
  NPC moved one unit and copied, each saved and opened again, then undone, redone and undone again down to the
  file; and the file cut by a byte, with a byte more and with a byte changed, refused each time.
- "Undone and redone" in the map trials is the tab's own way of doing it: the list of edits made one shorter
  and applied again, each time compared with what was saved at that step, down to the file itself. The page's
  Undo and Redo buttons were run in the section before this one.

The server's own maps (`--test-svmap` on a folder of 18 `.svmap` files kept from real server maps): exit 0 in
1 s; 18 read, none refused; save 18, edit 18, damaged 18 ok (one of them by its NPC list: "the first row of
npcs moved one unit and copied as row 2 of 87").

### The handles and the cameras (`--test-gizmos`, case I)

The start opens the program's own page in a window that is not shown; the page runs its checks of its own
functions and tells the program. 934 checks, none failed, in 1 s: perspective 107 (a point put on the screen
and the ray taken back through that pixel, in a view box that is not at the page's corner), orthographic 114
(the six views, each looking and turned the way its name says; a step east goes right and a step north goes
up), handles 516, selection 19 (by a rectangle, by a line, by a model's box), surface picking 178 (where the
pointer's ray meets a model and the ground, the nearest first). The same checks run under `npm run test:ui`,
which also holds each group's count.

The handles, under six cameras and two sets of axes: the size on the screen (112.24 pixels, in both kinds of
camera); the middle; each arrow taken and dragged (31 times), and taken 7 pixels beside its line and not 9
(62); each square taken (22) and dragged (26); each ring taken (23), dragged round (23), and seen on edge
dragged along its line (7); an arrow seen end on and a square seen on edge are no handles, and are again when
seen long or wide enough (6 each); an arrow that crosses a square is taken 2 pixels from its line and the
square 4 pixels from it (2); a ring is turned round when it faces the pointer's ray by 0.2 and along its line
at 0.1 (6 each). How often each kind is asked is itself checked.

The checks were tried against faults put into the page's code and taken out again; each made checks fail: the
end-on arrow rule and the square's area rule removed (12 failures); the on-edge ring's sign turned (15); the
ring's handedness turned (23); the 3-pixel rule inside a square set to 0 (2); the arrows' reach widened by 2
pixels (62); the switch to the on-edge rule moved to 0.05 and to 0.3 (12 each).

### Times (`--benchmark`, case J)

Milliseconds, the median of three, Episode 4, on the final build with nothing else running. Times differ from
run to run and from PC to PC: a run made while other work used the PC gave 85.7 to 105.5 ms for a move at
100,000 where this one gave 81. No time is a failure; the start fails on a wrong count, a move that changes
other bytes, a place over the limit that is not refused, or an emptied map that is not the file.

| Map | Places | Read | Lists | Move one | Add one | Remove one | Save | Fill | Empty |
|---|---|---|---|---|---|---|---|---|---|
| `world\1.wld`, as it is (the largest) | 65,899 | 5.6 | 6.0 | 67.0 | 80.4 | 73.1 | 15.3 | | |
| `world\52.wld`, as it is (the smallest field) | 65 | 0.2 | 0.2 | 3.0 | 2.9 | 2.4 | 6.8 | | |
| the same, filled | 10,000 | 0.9 | 1.0 | 11.4 | 13.5 | 12.5 | 7.5 | 3.7 | 2.2 |
| | 50,000 | 3.5 | 3.7 | 41.3 | 50.7 | 46.5 | 11.4 | 8.9 | 6.9 |
| | 100,000 | 6.8 | 7.3 | 81.0 | refused | 89.6 | 14.9 | 15.0 | 13.1 |

At 100,000 one more place is refused in words ("The map would hold 100001 placements in its lists together:
the most a map takes is 100000"), and emptied again the map is the file byte for byte. The other three
clients, each exit 0 in 2 to 3 s, at 100,000: read 6.9 to 7.1, move 81.3 to 81.6, remove 88.8 to 92.5, save
12.4 to 13.1, fill 15.0 to 15.5, empty 12.2 to 13.1. Episode 8's report names its two maps that were not read.

### Pictures (`--screenshot`)

Drawn by the Game picture's renderer (the client's own models, textures and ground), 1280 by 720, saved, read
again and counted for colours before the file takes its name. On the graphics card of this PC (an NVIDIA
GeForce RTX 5090 Laptop GPU); no model and no texture was left out in any of them.

| Client, map | Exit, time | Picture |
|---|---|---|
| Episode 4, map 1 (a field) | 0, 2 s | 2,024,401 bytes, 65,536 colours or more |
| Episode 4, map 10 (a dungeon) | 0, 1 s | 607,989 bytes, 26,088 colours: looked at, a stone hall and its neighbours seen from outside, against the sky |
| Episode 5, map 1 | 0, 1 s | 2,028,081 bytes, 65,536 or more |
| Episode 6, map 1 | 0, 2 s | 2,025,672 bytes, 65,536 or more |
| Episode 6, map 45 | 0, 1 s | 1,790,223 bytes, 65,536 or more |
| Episode 8, map 1 | 0, 2 s | 2,314,648 bytes, 65,536 or more: looked at, a village with houses, a statue, a wall, trees and fields |

A second picture asked under a name that is there already: exit 2, "is there already: nothing was written.
Choose another name".

### File safety (case H): under `cargo test`, not a start

Each needs a fault put in at one exact step (`QUESTIONS.md`, 16). The tests, all passing in the run below:

- A locked file: `a_file_another_program_has_open_for_a_moment_is_still_removed`, `one_studio_writes_at_a_time`,
  `a_folder_whose_lock_file_another_studio_holds_is_not_taken`.
- A replacement that fails: `a_new_version_that_cannot_be_kept_stays_and_nothing_is_removed`,
  `a_file_that_does_not_read_back_in_its_place_puts_every_file_back`, `a_failure_on_the_second_leaves_both`,
  `a_failure_on_the_first_leaves_both`, `a_forced_read_back_failure_leaves_saf_and_index_as_they_were`.
- Staging data that is no map: `a_new_version_that_does_not_read_back_before_it_is_placed_changes_nothing`,
  `a_kept_version_put_back_keeps_the_orig_and_the_bak_and_one_that_is_no_map_changes_nothing`.
- An interrupted save: `a_write_cut_off_between_the_renames_is_put_back_and_the_new_version_is_kept`,
  `a_write_of_two_files_that_ended_half_done_is_told`, `a_cut_off_deletion_is_put_back`,
  `two_cut_off_writes_of_one_file_are_both_kept`.
- A second try: `a_lock_file_another_studio_is_closing_is_waited_for`,
  `a_failure_no_other_try_gets_past_is_said_at_once_and_as_it_is` (and the first of the locked files above,
  which is removed at a later try).

### The program's own saves, run in the studio

In a test copy of the studio of this section's own (its own profile folder), on scratch clients, asked through
the page's own commands:

| What was done | What was seen |
|---|---|
| A folder client: map 18, one value changed, saved in the change list, then "save the client" | "Saved 1 change(s) into the folder: 1 file(s) written, 0 removed. The file written was opened again, before it took its place and in it, and holds the saved bytes. Every file it replaced or removed was kept first in …"; the list empty; the file on disk changed from SHA-256 `5aaaf23d7664…` to `c40c0aae4900…`, which is what the program reads back; no other file left in the folder |
| A named version kept (with a server map 18 opened beside it), a second edit saved the same way, then the kept version's client half put back | file `7b7247871ffe…` after the second save; "The client's map is back as it was, in the change list: save the client to write it. What the change list held of world\18.wld before is kept as …18.wld.bak; the first the map ever held is kept as …18.wld.orig (made by an earlier save, and left as it is)."; after "save the client" the file is `c40c0aae4900…` again; on disk the `.bak` is `7b7247871ffe…` and the `.orig` is `5aaaf23d7664…`, the first the map ever held |
| An archive client (a 2.15 GB scratch copy of one sample): map 18, one value changed, saved in the change list, then "save the client" | "Saved 1 change(s): 1187019 bytes appended to data.saf; the index from before is kept as data.sah.before-2026-12-20 11.24.00."; `data.saf` grew by exactly 1,187,019 bytes; the kept index has the SHA-256 of the index before (`3b6ed6ac24fa…`); the map reads as the saved one (`dca11c71ae02…` became `5f48e8a7f764…`); the list empty |
| The same client closed, the kept index copied over `data.sah` by hand, opened again | the map reads as before the save (`dca11c71ae02…`), with an empty change list |

The save into an archive reads back every file it moved before the new index takes the old one's place
(`sah/edit.rs`, and its test above); its words do not say so (`ROADMAP.md`, gap 105).

Not run in the program: the Outliner on a map of 100,000 placements (owed from the owner's answer to question
6), and a label file's save (it waits for a reader of label files).

### Reviews

Round 1, three readers (Rust, silent failures, TypeScript): none critical. One finding ranked high, that the
handles had grown from 0.12 to 0.18 of the distance in this section, was checked and is not so: the worktree
held 0.18 before the section (only a comment said otherwise, now corrected, and the size on the screen is
checked: 112.24 pixels). Of medium weight, all changed: checks of the handles that could not fail (an arrow end
on, a square on edge, the ring's handedness), the six views' directions unchecked, no check of a ring on edge,
a map file that is not there counted as a failed map where it is a wrong start, a client found from a relative
path, no count of the trials over all maps, a start of one trial passing where it ran on no map, a layout that
is not read passing as skipped, the water trial's words claiming more than it did, the benchmark silent about
maps it did not read, the picture's report silent about what the view tool left out, the page's report taken
without its groups' names, the launcher passing any exit code on, and a stop on one map ending the whole run.

Round 2, two fresh readers: none critical or high. Of medium weight, changed: a server map or an effect the
program stops on now is refused in words like a map (`guarded`); three rules of the handles the checks did not
hold (the 3 pixels inside a square, the arrows' reach, where a ring changes to its on-edge rule) are now asked,
and each was tried against the fault it is for. What was left is `ROADMAP.md`, gap 105.

### Checks on the final code

- `cargo fmt --all --check`: clean. `cargo clippy --workspace --all-targets`: no warnings.
- `cargo test --workspace -j 6`: 46 suites, 3,055 passed, 0 failed, 70 ignored (31 more than section 20's: the
  starts' reports and exit codes, the trials, the folder's read-back, the kept version put back, the launcher).
- `npm run typecheck`: clean. `npm run test:ui`: 1,621 passed, 0 failed. `npm run build`: built.
- All run after the last change to the code they check; the starts above were run on the debug build made
  after them.

## 2026-12-20: Sections 22 to 24, and the work owed from the owner's answers (the program, run for real)

Sections 22 (the seven phases), 23 (the development rules) and 24 (the first milestone), with three things owed
from the owner's answers of this day: an NPC taken out of the middle of its list, the choice of 60 or 30 frames
a second, and the World Outliner on a map of 100,000 placements. Everything below was run on this PC in a test
copy of the studio driven through the page's DevTools port: first a debug build reading the page's production
build (the bundle named in `dist/index.html`, checked after every reload), at the end the release build made
from a clean copy of the source. Edits were made only in scratch clients; a sample client was opened once, to
look (the frames choice), with nothing saved.

### An NPC taken out of the middle of its list

The owner's rule (`QUESTIONS.md` 13): an NPC leaves the middle of the client's list only in a save that changes
the server map's rows with it. Scratch client: a folder with Episode 6's `world\18.wld` and its `18.svmap` (54
client NPCs, 48 of the server).

- Client NPC row 1 (type 3, id 10) chosen in the World Outliner, Edit > Delete: "2 things deleted", "NPCs: 102"
  to "NPCs: 100", row 1 is now the NPC that was row 2; "Not saved: the server map and 1 edit of the client's
  map". Undo: 102, "Undone, both halves: 2 things deleted", "All saved". Redo: 100.
- Save: "All saved". The staged server map is 136,956 bytes (136,984 before) and the staged `.wld` 1,187,159
  (1,187,187 before): 28 fewer each. Compared byte by byte outside the program: each is the old file without
  one 28-byte row and with its count one lower (the `.wld`'s header counts NPCs and their patrol points
  together: 97 to 96; the `.svmap`'s 48 to 47), and nothing else differs. `--inspect` of the staged `.wld`: 53
  NPCs, failed 0; `--test-svmap` of the staged `.svmap`: save, edit and damaged all ok. The scratch client's own
  two files kept their SHA-256.
- No server half (client row 47, a type no server NPC has): "Only the last NPCs of the client's map can be
  taken out: the game finds them by their place in the list. An NPC that is not the last is taken out with its
  row of the server's map: this one has none there". Nothing changed.
- The Edit view's own Save with the delete of both halves not saved: "world\18.wld was not saved. The edits are
  still here. These edits take an NPC out together with its row of the server's map, and the server's map is
  not saved yet: save the tab (Ctrl+S), which saves the server's map first. Nothing was saved."
- The server's row put back alone (the Table view's Undo), then the tab's Save: "world\18.wld was not saved. Its
  edits are still in this tab. NPC 0 of the client's map (type 1, id 69) was taken out together with its row of
  the server's map, and the server's map still holds that NPC, as its row 0. An NPC leaves the middle of the
  client's list only with its server row, so the client's map was not saved. Undo until the NPC is back on both
  maps, or delete it on the server's map again; then save". The change list was not touched. Undo: "All saved".
- Again on the final code, after the reviews' changes: row 1 (type 8, id 82) deleted with its server half and
  saved (136,928 and 1,187,131 bytes, 28 fewer each again); row 0 deleted, the server's row put back alone, the
  save held with the same words; Undo.
- Not run in the program: "Save as…" held the same way (its folder dialog is Windows' own, which the driver
  cannot answer), and the refusal "the server's map is not saved yet: save again once it is" of the tab's Save
  (it needs the server map to be unsaved at the moment its own save has just ended). Both are held by tests of
  the rule and of the code's text.
- Seen and left (`ROADMAP.md`, gap 106): the held save's words are said twice; Undo's tip names the step two
  ways after a save.

### Animations as at 60 or 30 frames a second

The owner's answer 12. In Episode 6's game a moving building or a vertex model takes one step on a drawn frame,
once the frames' whole milliseconds (16 at 60 frames a second, 33 at 30) reach its file's, and what is over is
dropped. The Episode 6 sample's map 18, looked at only: "Playing: 1 moving building, 13 vertex models, 1
standing clip".

- Beside "Play animations" a list "Played" with "As the game at 60 frames a second" (first) and "As at 30
  frames a second"; View > "Animations as at 30 frames a second" switches the same choice, and the list follows.
- Measured: the vertex buffers the page sent to the graphics card, counted by size over 10.00 s at each choice,
  while the page itself drew about 566 frames a second. At 60: eleven sizes 24.0 a second, three 40.0, two
  17.2, one 20.0. At 30: the same sizes 30.0, 60.0, 15.0 and 30.0. Two sizes stayed at 30.0 a second at both
  (the standing clip, which goes by the time itself). Totals: 5,940 and 5,944 buffers at 60 (two runs), 7,500
  and 7,500 at 30.
- These are what the game's rule gives for motions of 66, 33 and 100 ms (a model sends two buffers a step): 12
  steps a second at 60 and 15 at 30; 20 and 30; 8.57 and 7.5. A rule that kept what is over would give 9.6 and
  9.9 for the 100 ms one. The models' own milliseconds were not read from their files in this run: the counts
  fit only those.

### The World Outliner at 100,000 placements

The owner's answer 6. Scratch client: Episode 6's map 18 filled to the format's limit of 100,000 placements
(section 19's file, 4,843,387 bytes, no model files) with a copy of its server map: "100,283 placed" (Trees
91,652, Animated objects 7,665, the rest under 300 each).

| Action | Time | What was seen |
|---|---|---|
| Open, to the count in the status line | 1.5 to 1.8 s (three runs) | "Objects 100,283" |
| Lines in the page | | 16 (15 to 29 while scrolling), for a list 2,608,008 pixels high |
| Search typed | 6 to 21 ms | "tree", "smod", "a3_", a text nothing has (0 lines), cleared |
| Category chosen | 4.5 to 6.8 ms | Trees, Animated objects, NPCs, Shapes, Grass, every category |
| Scroll, 3 s at 600 pixels a frame | median 6.6 ms, longest 13.8 ms | 443 frames, none with an empty list |
| One line chosen | 5.0 to 7.6 ms | "1 chosen" |
| Shift from the first tree to the last | 153 to 179 ms | "20000 chosen" |
| "All of a kind…", Monster areas | 10.3 ms | "87 things chosen: all of that kind" |
| "By name", "tree", the Trees layer shown | 814 ms | "91562 things chosen", then frames of 1.7 ms (longest 3.4) |
| State filter | 6.7 to 25.0 ms | Chosen: 87; File not in the client: 100,079 |
| Grouping | 11 to 31 ms | by kind, by file or name, by my folders, by category |

- Found by the run and put right: a Shift range stopped at 20,000 and said nothing. It now says: "A range
  chooses at most 20,000 things at once: the first 20,000 from the line clicked before are chosen. The
  toolbar's "By name" and the Edit menu's "Choose all like this" choose every place of a model that is shown,
  however many" (seen in the program on the final code; a test holds the limit, the count and the words).
- "By name" with the Trees layer off chose 0: it chooses what is shown, as its tip says.
- Seen and left: the toolbar's and the message's counts have no comma ("20000 chosen") where the list writes
  "91,562 chosen". Not measured: the map's own picture, since the scratch client has no model files.

### Section 22: the seven phases

Each of the 52 items was checked against the runs this paper records (`ACCEPTANCE.md`, "22. Development
phases": 47 found, 5 partly). Run or made for it: the Outliner above (items "Outliner" and "Large-map stress
testing"), the installers and the guide below. Partly: the document model (the edit list is the tab's), advanced
navigation (the camera passes through walls), portals and zones (restricted zones are shown, not edited on the
3D page), memory optimization (counted and freed at a tab's close; no limit, no level of detail), release
packaging (built, not installed or signed).

### Section 23: the rules, audited

Four readers went through the code and the papers for the rules no run settles; what they found was checked
before it was written here.

- Rule 2 (no made-up data): the page has no mock layer; a missing file is listed and never stood in for. Found
  and put right: a `.glb` or `.obj` imported without normals, colours or texture places was given up, white
  and the picture's corner in the client's file with no word of it; the import now says each, and that the
  collision is the drawn mesh (a test). The Game picture's sun, day, frost and snow are the studio's own in
  every light and were not said: the controls' tips now say so (seen in the release build). Recorded for the
  owner: a new sound or music zone's first size (`QUESTIONS.md` 17).
- Rule 4 (no removal of unresolved assets): every removal is a user's act; no clean-up exists. The scratch
  client has no model files at all, and its three saves kept every row.
- Rule 5 (originals never modified): before any run, the SHA-256 of each sample's `data.sah` and the size and
  time of each `data.saf` and `data.sah` were written down; after the whole suite on the samples and the
  release exe's `--test-all` on each, they are the same.
- Rule 7 (a test for every fixed fault): not met. Of about 172 faults this paper records as fixed, about 75
  have a test that would fail again (17 of those read, the rest matched by name), 39 are unsure and 58 have
  none (`ROADMAP.md`, gap 106).
- Rule 15 (original assets): the icons and fonts are named with their licences in `README.md`; where the
  Welcome page's knight and the brand pictures come from is not recorded (`QUESTIONS.md` 17).
- Rule 17 (fixtures labelled): a real-data test with no sample folder passes without reading anything;
  `README.md` and `BUILD.md` now say so.
- Rules 9 and 12: `ROADMAP.md` has "Where it stands: implemented, partial, blocked, planned"; `BUILD.md` was
  followed from a clean copy of the source (below), on a PC that already had the tools.

### The release build and the installers

Made on this PC from a clean copy of the source (2,064 files: what git tracks and the new files; no `target`,
`node_modules` or `dist`): `npm ci` 50 s, `cargo tauri build` 5 minutes 18 seconds.

| File | Bytes | SHA-256 |
|---|---|---|
| `data-studio.exe` | 68,033,536 | `a6d531b0558a9e7570b3aeadee9587f43a1c15f274152080b669546f54c45c2c` |
| `world-editor.exe` | 422,912 | `2724aa4e37940f9c42a3b3ef0df3d5fbda0f2fa9471344be0553973a04b97742` |
| `Data Studio_0.1.2_x64-setup.exe` (NSIS) | 17,324,508 | `8b98b5932e49c2e84ae70a6d24fc020de66c5c1345cd6c043ad4377ea69f455f` |
| `Data Studio_0.1.2_x64_en-US.msi` | 24,608,768 | `fa2c2879eb3b75e7084da1049a3a7f47ccd781cf072eb06d45dfadcfd711e521` |

- `world-editor.exe --test-all` of that build on the four samples, one after another while another test run
  used the PC (74 to 227 s each): Episodes 4, 5 and 6 exit 0, no trial failed (440, 535 and 1,057 effects;
  Episode 6's 56 server maps); Episode 8 exit 1 for its two maps the client itself refuses (146 and 147), no
  trial failed, 969 effects, 98 server maps. The same as section 21's debug build.
- The installers were not installed, not signed and not tried on another machine. They were built only to show
  that the source packages; nothing was handed out.

### Section 24: the first milestone, in the release build

The release exe started with a profile of its own; its page is the one the exe carries (the bundle's name is the
clean build's). The scratch client of the NPC runs, opened from Home.

- Map 18 opens in the 3D page: "Objects 8,874", 535,842 triangles, "All saved". `--inspect`: a field.
- The list searched: "house" gives "262 of 8,874 placed". The first found chosen: "1 chosen", Details names
  `F_V1_housest01.smod` at X 789.09, Y 1.99, Z 866.22, yaw −128.8.
- X typed 790.5: "Not saved: 1 edit of the client's map", Undo "Takes back: Row 2 of place0: x "790.5" (was
  "789.08844")". Yaw typed −120: one more edit, named by its two direction values.
- Duplicate: "1 thing added", 8,875. Delete: "1 thing deleted", 8,874. Undo: 8,875. Redo: 8,874. Undo again.
- "Move" by 2, 0, −3: X 792.5, Z 863.22. "Turn" by 15 degrees: yaw −105, "1 thing turned by 15 degrees about y".
- Save: "All saved". The staged copy is 1,187,171 bytes, 40 more than the save before (one building's row).
  `--inspect` of it with the release tool: a field, 199 buildings, 52 NPCs, failed 0. The scratch client's own
  `.wld` kept its SHA-256.
- The release exe stopped and started again: map 18 opens with "Buildings: 199", "Objects 8,875", "All saved";
  row 2 is at 792.5, 1.99, 863.22, yaw −105 and the copy is row 198 at 792.5, 1.99, 866.22, yaw −120.
- The Game picture drew beside it (524,288 triangles in its count), and its window's tips read as written.
- Not done in this run: a step or a turn by the keys (the driver's key presses did not reach the page's key
  commands; the keys were run in section 9), a drag of a handle (section 9), "Save as…" (section 6).

### Reviews

Round 1, three readers (Rust, TypeScript, silent failures) on the NPC rule, the frames choice and the range
limit: none critical or high. Of medium weight, changed: the client's half could be saved before the server's
map when the page's last drawn state was stale (the save now asks the store, and refuses an NPC removal while
the server's map is unsaved); "Save as…" and the Edit view's copy were not held (now held); a server NPC with
no place passed as gone (now holds the save); the Edit view's words with no server map open were untrue (now
its own). Left, with the reason in `QUESTIONS.md` 17 and `ROADMAP.md` gaps 100 and 106: the server's NPC is
known again by type, id and place.

Round 2, a fresh reader on the changed saves: none critical or high. It traced that the store already says the
server map is saved when the client's half is asked after a save, and that no other path writes the client's
map. Its low findings were wording (one changed).

The user's guide was checked line by line against the source by a second reader: 14 corrections, all made.

### Checks on the final code

- `cargo fmt --all --check`: clean. `cargo clippy --workspace --all-targets -j 6`: no warnings.
- `cargo test --workspace -j 6 --no-fail-fast`: 46 suites, 3,059 passed, 0 failed, 70 ignored (4 more than
  section 21's: three of the NPC rule, one of the import's notes). In an earlier run of the suite, while six
  readers were using the PC, one test of timing failed once (`studio-sah`, a file another program holds, five
  tries 150 ms apart); alone it passed three times of three, and it passed in the run counted here.
- The same suite with the sample clients named (`STUDIO_LEGACY_SAMPLES`, `STUDIO_REQUIRE_REAL_DATA=1`): 3,053
  passed, 6 failed, 70 ignored. The six are the real-data failures `STATE.md` has listed by name since before
  these sections (five of the models and clients, one of the tables); none is in code these sections changed.
  Why each fails was not looked into here.
- `npm run typecheck`: clean. `npm run test:ui`: 1,624 passed, 0 failed. `npm run build`: built; the release
  build carries the same bundle.

## 2026-12-20: after the owner's answers to the final report (the program, run for real)

Two of the owner's answers were built on the same day: Settings opens without a project, and the tests that read
the sample clients are marked ignored. Run in a test copy of the debug build reading the page's production build
(the bundle named in `dist/index.html`, checked), with no project open.

### Settings without a project

- The sidebar has a row "Settings" (not greyed, no reason on it). With "No project open" in the sidebar, a click
  opens a tab "Settings" headed "Settings", "The studio's own, kept on this PC", with the parts Table editor, Text
  editor, Undo after a save, Open from Windows, Keys and Game view. "Old client" is not there. No error is shown.
- The Auto-save switch there: off, on at a click, off at the next. "Undo after a save" shows 256.
- With a map open, Edit > "Settings…" opens the same tab (before: greyed, "Settings are kept with a project").
- Review (one reader of the page's code): none critical or high. Found and changed: a project opened or closed
  resets the tabs, and the Settings tab went with them; it is kept now. That one is held by a test of the code's
  text and was not run: no project was opened in this run.
- Not run: the page with a project open after the change (its "Old client" part is unchanged code).

### The tests that read the sample clients are ignored

- Counted first, by a run of the whole suite with the folder demanded and not named: 138 tests failed with
  "STUDIO_LEGACY_SAMPLES is not set" (the paper before this had guessed "about 70"). Six more in the Game
  picture's crate read the folder and returned without a word either way. All 144, in 85 files, are now
  `#[ignore = "needs STUDIO_LEGACY_SAMPLES, …"]`, and none returns quietly any more.
- Checked before marking: in the 44 files where only some tests read the samples, each marked test reaches the
  samples in its first statements, so no check of made-up data went out of the plain run with them.
- `cargo test --workspace -j 6 --no-fail-fast`, plain: 46 suites, 2,915 passed, 0 failed, 214 ignored (before:
  3,059 passed, 70 ignored; 144 moved from one to the other).
- The 144 asked for by name (`BUILD.md`, "Checks", the Git Bash line) with no folder named: 144 failed, 143 with
  "STUDIO_LEGACY_SAMPLES is not set" and one with "neither STUDIO_LEGACY_SAMPLES nor STUDIO_NOTORIOUS_DATA names
  a client that is there".
- The same with the sample clients named: 138 passed, 6 failed, in 12 minutes 6 seconds. The six are the same six
  as in every run with the samples since before section 22 (`STATE.md`). Before and after, each sample's
  `data.sah` has the same SHA-256 and each `data.saf` and `data.sah` the same size and time.
- `cargo test --workspace -- --ignored` as it was before the change (76 tests, no folder named): 62 passed, 14
  failed for folders of their own that were not named, 9 minutes 54 seconds, most of it one crate's long runs. So
  that start now brings those with it; the Git Bash line runs the 144 alone.
- `cargo fmt --all --check`: clean. `cargo clippy --workspace --all-targets -j 6`: no warnings. `npm run
  typecheck`: clean. `npm run test:ui`: 1,625 passed, 0 failed. `npm run build`: built.
- Left (`ROADMAP.md`, gap 106): tests that read other real folders still return at once without theirs.

### What the two installers hold (the owner: "include" `world-editor.exe`)

- Read from the installers built on this day from the clean copy, nothing installed: the MSI's own file list
  (its `File` table, opened read-only) has two files, `data-studio.exe` 68,033,536 bytes and `world-editor.exe`
  422,912 bytes, the sizes of the two built exes. The NSIS script the bundler wrote copies `world-editor.exe`
  into the install folder and deletes it on uninstall.
- So the papers' earlier sentence, that the installers do not carry it, was wrong: it was read from
  `tauri.conf.json`, which sets nothing for it, and not from the installers. Nothing was changed in the build.
- Not run: an install, and `world-editor.exe` started from an installed copy.

### The commits (the owner: "yes do it")

- Before them, in a scratch copy of the last commit: the format crates' changes alone, then with the commands',
  then with the headless starts', each checked by `cargo check --workspace --all-targets`. The results and the
  commits are in `STATE.md`.
