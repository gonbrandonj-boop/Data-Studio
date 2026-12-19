# Map editor roadmap

Where the studio's map editor stands against the goal of a full world editor for old clients, and what comes next.
Written 2026-12-18. "Run" means it was run on real client files and the result is in `TEST_RESULTS.md`; "read" means
the code was read and nothing was run for this list; "missing" means no code was found.

## How it is built (and why it stays that way)

- **A desktop program in Rust and React** (Tauri 2). Formats, edits and saves are Rust (`crates/`, `src-tauri`); the
  panels are React (`src/features/servermap`, `src/features/world`).
- **Two 3D pictures of one map.** Studio: three.js in the window, with the handles and overlays. Game: Direct3D 11 in a
  process of its own (`crates/studio-worldview`), composed behind the window (`crates/studio-view`).
- **A `.wld` is never written anew.** An edit changes only the bytes of what it changes, on a copy, and the copy is
  read again by the client's own rules before it is kept (`crates/studio-art/src/legacy/world_write.rs`). A file the
  client would refuse is refused with nothing changed. So an unedited map is its own bytes, and unknown bytes stay.
- **A save goes through the client's change list**, then into `data.saf` with the old index kept, or into a folder
  client all or none with backups (`src-tauri/src/legacy/save.rs`). A server `.svmap` keeps a `.bak`.
- **Every map action is a named command** with one undo step, the same list a tool outside the studio proposes from.

A second editor in wgpu, winit and egui beside this one would be a second reader, writer and picture of the same
files. The editor is extended where it is; a new dependency is added only when one is needed and agreed.

## What exists

| Area | State | Note |
|---|---|---|
| Open a client (`data.sah`, a folder, `data.spk` to read), list its maps | read | |
| Field and dungeon told apart by the file's signature | run | 421 maps of four clients; `Login2.wld` is a 688-byte dungeon naming `DUN_LOGIN_N.dg` |
| `.wld` read by Episodes 4 to 6's rule and Episode 8's | run | |
| A map unedited is byte for byte its file; a place moved and moved back too | run | |
| 400 buildings added, read back and taken out: the file as it was | run | every map that reads |
| `.svmap` read and written, floats kept by their bits | read | synthetic tests only |
| `.dg`, `.3do`, `.eft`, `.dds`, `.tga`, `data.sah` written without loss | read | real-data tests exist |
| Terrain: raise, lower, smooth, flatten, ramp; slot paint; roads, rivers, scatter | read | |
| Places: move, turn, add from the client's art, duplicate, delete, paste across maps | read | |
| Monster areas, NPCs and patrols, portals, respawns, walls | read | |
| Fog, sky names, music and sound zones | read | |
| History, versions, problems, notes, differences between versions, stamps | read | |
| Headless check of every map of a client or folder (`--map-check`) | run | new, see README |
| A client place's position and yaw typed as numbers in its card, each one undo step | run | new; a field map, not yet a dungeon |
| A list of everything placed on a map beside its 3D picture, by kind, filtered by name or file | run | new; a field of 66,201 places and a dungeon, see gap 2 |

## Gaps, in the order they will be taken

1. **A map with bytes after its last list is refused whole.** Five of 132 maps of one private server's loose folder
   end this way and cannot be opened at all. What the original game does with such a file is not known; until it is,
   the honest step is to open them to read only and say why. Needs evidence from a game exe first.
2. **Built: the list of a map's placed things** ("Placed on the map" on the 3D page,
   `src/features/servermap/PlaceList.tsx`, its rules in `placeLines.ts`). One row for each of the client's places and
   the server's rows, by kind, with its row and its name or file; a typed text and a kind filter it; a row clicked is
   chosen as a click in the picture chooses it, and the picture's choice is the row marked; "Look at it" on a row
   flies to it. The list is one stop of the Tab key: the arrows, Home and End choose a row, Enter looks at it. It is
   the page's own layers, selection and card, and it edits nothing. Only the rows on screen are drawn.
   Run: the rules' tests, and the program on a field of 66,201 places and on a dungeon (`TEST_RESULTS.md`).
   Read only: the Game picture keeping its place when the list opens beside it (it follows its box's size).
   Left out: kinds do not fold, a kind that is switched off is listed and chosen without being switched on, and
   several rows cannot be chosen at once (gaps 3 and 4). Not tried with a screen reader.
3. **Several places cannot be typed at once.** One place's card takes numbers; a selection of many has no shared
   fields, mixed values or relative steps yet.
4. **Picking in the Studio picture is by box**, by triangle only in the Game picture. Multi-select and the select box
   work for server rows only.
5. **Handles:** ground move, height grip and turn ring. No handle per axis or plane, no local or world switch.
6. **Camera: built on 2026-12-19** (section 8 of the specification; what was run is in `ACCEPTANCE.md` and
   `TEST_RESULTS.md`). The edited view of the Studio picture is perspective or orthographic, with top, bottom,
   front, back, left and right views, walking on the ground, orbit with Alt, a camera speed, a small map, a ground
   grid, an axis widget, a distance measure, Alt with a drag for a copy, and Save as for the map. Still open: the
   views beside the edited one are look-only; the Game picture has one view, in perspective; a dungeon has no floor
   the studio reads, so no point can be measured or shown under the pointer there and the small map has no picture
   of it (gap 28 of the list below, the dungeon's layout file); the small map and the grid are not drawn again after
   a ground edit until they are switched off and on.
7. **Terrain painting writes the slot of each sample.** The coverage textures of a field
   (`world\Field\<map>\..._A<slot>.dds`) are not read or painted, so blends are not shown as the game shows them.
8. **Water:** a `.wtr` is read, not written; a private copy per map is not made.
9. **Closed on 2026-12-18:** a save into the client's change list is opened again as a whole, before the list names
   its copy and once more through the list, and the list is put back as it was when that fails. Still open beside it:
   "save the client" (the list written into `data.saf`) keeps its own steps, which were not gone through.
10. **Numbers on the screen:** the status bar shows frames a second, triangles, the placed things and the pointer's
    place for the Studio picture (2026-12-18). Still none: frame time, draw calls, memory, and any of them for the
    Game picture.
11. **Not started:** spline tools beyond roads and rivers, generated worlds, editor-only layers, a screenshot start for the Studio picture, placement counts beyond the client's 100,000.
12. **A duplicated NPC's client half stays when its server row is deleted.** Found on 2026-12-19: Ctrl+D on an NPC
    adds both halves; Delete on the copy takes out the server's row only ("1 thing deleted"). Why is not known yet; a
    guess, not checked: the pairing of the two halves finds no pair while two NPCs of one type and id stand side by
    side. Undo takes each half back. To be looked at with the NPC work of section 15.

## What the requirement-by-requirement check added

The eleven gaps above were written from a first reading. `ACCEPTANCE.md` then took the owner's specification one
requirement at a time: of 664, the code holds 215, holds part of 237, and 196 were not found (16 could not be told by
reading). Its rows are the full list; these are the larger gaps it showed that are not named above, safest saving
first:

12. **Saving a `.wld`: closed on 2026-12-18** for both ways of saving (`ACCEPTANCE.md`, "The safe save"): `.orig`
    once, `.bak` each time, the new file opened again before and after it takes its place, a held file tried five
    times, the edits of a stopped save offered at the next start. Left: a map put back from its kept versions keeps
    no `.orig` or `.bak`; a tab's edits are on the disk only while a save runs, so a stop while editing loses them.
13. **A client edit's steps are not listed by name**, and there are fewer than the 200 the specification asks to
    be shown. (Redo exists since 2026-12-18, beside every Undo and on Ctrl+Y.)
14. **A row is known by its list and its index**, not by an identity of its own that outlives an insert or a delete.
15. **Dungeons:** no floor under a place (End does nothing there), no floor picking, no levels to show or hide, no
    ceiling hiding, no collision picture.
16. **Turning:** about the vertical only. No pitch or roll, no chosen step, no repair of a bad basis as an action.
17. **Selecting:** no range, lasso, radius or inverse; nothing chosen can be hidden, shown alone or locked; no pivots,
    no align or distribute.
18. **The asset list:** favourites were built on 2026-12-18. Still none: a grid of pictures, recent files or a larger preview; no list of the places that
    use a file, no replacing one file by another; what is copied between maps is lost when the program closes.
19. **Terrain:** no exact height, noise, erosion, terrace or plateau; round brush only, its falloff fixed; a layer
    cannot be added, replaced or removed.
20. **The interface:** the workspace was built on 2026-12-18 (menu bar, command search, docks, saved layouts, the
    map's keys set by the user, Ctrl+S saving on the map page; `ACCEPTANCE.md` has what was run). Still open:
    - a map with no `.svmap` opens on the `.wld` page, which has no workspace;
    - a floating panel stays inside the studio's window;
    - the history panel names the client map's steps and only counts the server map's;
    - no right-click menu on the outliner's rows or on the assets;
    - a server row shows no Materials;
    - the table editor's own keys cannot be set;
    - the settings page opens only with a project.
21. **Finding files:** the Game picture takes a file of the same name from anywhere in the client when the path is
    not found, which the specification forbids for terrain textures; names found twice are not reported.
22. **Effects and moving parts:** an effect placed on a map cannot be deleted; windmills and other moving buildings
    are read, not played.
23. **The command line:** no start for terrain, `.svmap` or effect tests, for a benchmark or for a picture.
24. **Problems:** nothing finds a floating or buried place, a bad rotation or the same model placed twice.
25. **Papers:** `BUILD.md` and `FORMAT_SPEC.md` are written (2026-12-18), and a release build was made and run. The
    installers have not been made and tried on a clean machine.

Found while running the first milestone's list on the program (2026-12-18), not yet done:

26. **The episode question does not name the folder** it asks about, so a folder opened by mistake is not seen
    until its tab shows.
27. **"Save as…" is in the client map's Edit view only**, not on the 3D page where the edits are made.
28. **A dungeon's 3D picture is poor:** its layout file (`.dg`) is not drawn in the Studio picture, and in the Game
    picture the fog hides all but the nearest rooms from the opening camera. Redo in the terrain panel has no run
    of its own yet.

## Papers

- Every requirement of the specification and whether the code holds it, and what is met by a run: `ACCEPTANCE.md`.
- Choices waiting for the owner: `QUESTIONS.md`.
- Building and testing: `README.md` (Build, Test).
- What was run and what it gave: `TEST_RESULTS.md`.
- File layouts: each reader's and writer's comments cite the game code they follow. One paper of all verified layouts
  is not written yet.
