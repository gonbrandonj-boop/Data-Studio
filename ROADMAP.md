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
6. **Camera:** no true orthographic views, no four-view layout.
7. **Terrain painting writes the slot of each sample.** The coverage textures of a field
   (`world\Field\<map>\..._A<slot>.dds`) are not read or painted, so blends are not shown as the game shows them.
8. **Water:** a `.wtr` is read, not written; a private copy per map is not made.
9. **After a save the saved `.wld` is not opened again as a whole** and compared with the edit. Bytes are read back
   inside the archive write only.
10. **Numbers on the screen:** no frame time, draw calls, triangles or memory.
11. **Not started:** spline tools beyond roads and rivers, generated worlds, editor-only layers, docked and saved panel
    layouts, a screenshot start for the Studio picture, placement counts beyond the client's 100,000.

## Papers

- Building and testing: `README.md` (Build, Test).
- What was run and what it gave: `TEST_RESULTS.md`.
- File layouts: each reader's and writer's comments cite the game code they follow. One paper of all verified layouts
  is not written yet.
