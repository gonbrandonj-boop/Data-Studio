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
