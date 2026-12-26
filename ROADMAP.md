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

## Where it stands: implemented, partial, blocked, planned

As of 2026-12-20, after the specification's 24 sections were each gone through. `ACCEPTANCE.md` has the row for every
requirement and `TEST_RESULTS.md` the runs; this is the short form.

**Implemented** (built, and run in the program on real client files):

- Opening a client (`data.sah`, a folder), its maps listed; fields and dungeons told apart; `.wld` of Episodes 4 to 8
  read; an unedited save byte for byte; every edit proven to change only its own bytes; the safe save with `.orig`
  and `.bak`; unsaved edits kept against a crash.
- The workspace: menus, toolbar, docked panels, layouts, keys that can be changed, the World Outliner (run at
  100,000 placements), Details with typed numbers, the Content Browser with drag and drop and model import.
- Two pictures (Studio and Game), cameras, extra views, culling, a triangle tree for picks, progressive loading.
- Choosing, moving, turning, sizing, snapping, aligning, copying across maps, deleting with both halves, an NPC from
  the middle of its list with its server row.
- Terrain sculpting, slot and coverage painting, roads, paths, fences and walls along a line, foliage rules, stamps,
  the generator; dungeon builder and floors; water, fog, sky, sound and music zones.
- Monster areas, NPCs and their ways, portals, respawn areas, ladders, walls of the server's map, with previews.
- Effects and animations, at the game's rule for 60 or 30 frames a second.
- Undo and redo of both halves, over a save too; history, versions, snapshots, comparison, problem checks, notes,
  proposals from other tools.
- The headless starts (`--test-all`, `--benchmark`, `--screenshot`, …) and `world-editor.exe`.
- A user's guide (`docs/WORLD_EDITOR.md`) and installers built from a clean copy of the source.

**Partial** (the gaps below say what is missing): a river lays a bed and no water (85); places along a line are not
tilted to the slope (86); no ready-made stamps ship (87); the Game picture draws no fog, sky or motion and reads a map
whole (60, 73, 103); memory is counted and freed at a tab's close, with no limit in bytes and no level of detail
(103); restricted zones are shown, not edited on the 3D page (66); the extra views are look only; the minimap,
coordinates and distance need a field's ground; many small items in gaps 100 to 105.

**Blocked** (each needs something that is not in this repository):

- The meaning of the twelve bytes after the effects, the 28-byte records and the spawn groups of a `.wld`, and of a
  server record's two numbers and its later lists: the game's and the server's code (gaps 62 to 64, 100).
- Lightmaps and the minimap rebuilt after a ground edit: no evidence of how the game makes them.
- A map with bytes after its last list: read only until the game's code says what they are (gap 1).
- The game's own light, seasons, grass distance and walking speed: its exe has to be read for each
  (`QUESTIONS.md` 4, 14, 17).
- A saved map loaded in the game itself: no game was run by the builder; the owner's to do or to allow.
- Installers signed and tried on a clean machine; a release: the owner's (`QUESTIONS.md` 16, 17).
- The "native Rust interface" of the first milestone: not built, by the owner's answer 1.

**Planned**, in this order: gap 104's first item (an edit costs more the more edits the tab keeps); the Outliner's
counts with a comma and one saying of the NPC save's words (gap 106); `#[ignore]` for the real-data tests
(`QUESTIONS.md` 17); then the partial items above as the owner ranks them. For the Linux app: gaps 107 to 112 (the
Game picture, dragging files out, scripts, FBX import, "Open with", the Windows sign-in to SQL Server).

## What existed on 2026-12-18

The first list, kept as it was written ("read" there meant the code was read and nothing run; every line of it has
since been run, see above).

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

1. **A map with bytes after its last list: closed on 2026-12-19** as far as it can be without the game's code. It
   opens to look at, with the count of bytes and the reason on the page, and is never edited (`ACCEPTANCE.md`,
   section 5, "Item 38"). Left: what the original game does with such a tail is not known, so these maps (five of
   132 in one private server's loose folder) cannot be edited until a game exe is read for it.
2. **The World Outliner: built on 2026-12-19** (section 10 of the specification; what was run is in
   `ACCEPTANCE.md` and `TEST_RESULTS.md`). The list of everything placed on a map (`PlaceList.tsx`, its rules in
   `placeLines.ts`): fifteen categories and more, a search, a category and a state filter, four groupings, an eye on
   every row and heading, the same choosing as the picture (one, Ctrl, Shift), a double click that flies there, and
   the editor's own folders and labels kept in `outline.json` in the studio's folder of the map (`outline.ts`,
   `useOutline.ts`, `crates/studio-world/src/outline.rs`). Only the lines on screen are drawn.
   Not built or not run: a zone of the client's zone file and a dungeon's pieces are listed, shown and looked at
   but edited on their own pages; a heading is opened, closed and hidden with the mouse only (the keys reach the
   rows, and the two buttons that close or open every group); what is hidden is for the session only; no map of
   100,000 real placements was opened (gap 32); not tried with a screen reader.
3. **The Details panel: built on 2026-12-19** (section 10). One place: its type, row, name, path, index, whether
   the client has its file, its position and rotation as typed numbers, its materials and what else names its file.
   Many: shared values or "mixed", a number typed given to all, one Undo. A value goes back to the file's by its own
   arrow. Not built: the other values of a kind (a portal's destination, a sound zone's radius) are shown and are
   edited in the Client map view, not typed here and not for many at once; a reset is not offered after a row was
   added or taken out before the save (gap 14); a server row among many moves in whole steps.
4. **Picking: built on 2026-12-19** for the Studio picture: a click is tried against the placed models' triangles,
   found through a grid, and the select box and the lasso take both halves of a map by their bounds on the screen.
   Still open: thinned grass and a dungeon's layout model are not clickable; the Game picture keeps its own pick.
5. **Handles: built on 2026-12-19** (section 9 of the specification; what was run is in `ACCEPTANCE.md` and
   `TEST_RESULTS.md`): arrows, plane squares and a free middle, three rings, the world's or the place's own
   directions, a grid and an angle step, typed moves and turns, one set of handles for many with a shared, own or
   hand-set pivot. Still open: moving over other models' faces (only a field's ground is followed); none of it has
   been run in a dungeon or in the four-view layout; a group's models move when the button goes up, only their
   rings follow the drag.
6. **Camera: built on 2026-12-19** (section 8 of the specification; what was run is in `ACCEPTANCE.md` and
   `TEST_RESULTS.md`). The edited view of the Studio picture is perspective or orthographic, with top, bottom,
   front, back, left and right views, walking on the ground, orbit with Alt, a camera speed, a small map, a ground
   grid, an axis widget, a distance measure, Alt with a drag for a copy, and Save as for the map. Still open: the
   views beside the edited one are look-only; the Game picture has one view, in perspective; a dungeon has no floor
   the studio reads, so no point can be measured or shown under the pointer there and the small map has no picture
   of it (gap 28 of the list below, the dungeon's layout file); the small map and the grid are not drawn again after
   a ground edit until they are switched off and on.
7. **Closed on 2026-12-19:** a field's coverage textures (`world\Field\<map>\<map>_<row><column>_A<slot>.dds`)
   are read, drawn as the game blends them and painted, in both of their forms; only the alpha of the blocks painted
   is written (`ACCEPTANCE.md`, "The terrain editor"). What is still open is in gaps 44 to 49.
8. **Water and environment: built on 2026-12-19** (section 14 of the specification; what was run is in
   `ACCEPTANCE.md` and `TEST_RESULTS.md`). The "Water and environment" window of the 3D map page: the map's water
   drawn as the game draws it, a tile size of the map's own (a private copy of the shared layout, saved with the
   map as one change), the fog's colour, the sky dome and the two cloud sheets, the file's fog distances, and a
   preview of water, sky, clouds and fog that is saved in no file. What the game does with each value was read from
   Episode 6's `Game.exe` (`FORMAT_SPEC.md`, sections 17 and 21). What is still open is in gaps 57 to 61.
9. **Closed on 2026-12-18:** a save into the client's change list is opened again as a whole, before the list names
   its copy and once more through the list, and the list is put back as it was when that fails. Still open beside it:
   "save the client" (the list written into `data.saf`) keeps its own steps, which were not gone through.
10. **Numbers on the screen: closed on 2026-12-20** with section 19. The status bar shows frames a second, the
    frame's time (the page's and the card's), triangles, the placed things and the pointer's place; Build >
    Performance has thirteen counters and two measurements; while the Game picture shows, both say the game
    tool's own numbers (`TEST_RESULTS.md`, "rendering and performance").
11. **Not started:** a screenshot start for the Studio picture (`--screenshot` draws the Game picture), placement counts beyond the client's 100,000. Built since this line was written: spline tools (gaps 85, 86), generated worlds (gaps 89 to 91), editor-only layers (gap 98).
12. **A duplicated NPC's client half stayed when its server row was deleted: closed on 2026-12-19** with section 15.
    The two halves were paired only when the map held one NPC of a type and id; now a server NPC's client row is the
    nearest one of its type and id, and a client row is one server NPC's only. Run: Ctrl+D on NPC 20 gave 49 and 55
    NPCs, Delete 48 and 54, and Undo and Redo took each step back and made it again with both halves.
13. **Monsters, NPCs and the server's map file: built on 2026-12-19** (section 15 of the specification; what was run
    is in `ACCEPTANCE.md` and `TEST_RESULTS.md`). On the server map's 3D page: a mark and a name over each monster
    area, the monsters and the NPCs drawn with their models or without (a switch each), the Layers list under the
    headings of the client's map, the server's map and the picture, a monster changed for another from the client's
    own table, a new area as high as most of its map's, and a save that lets a file through only when it reads and
    is, byte for byte, what the edited map writes. What the game reads of the file was read from Episode 6's
    `Game.exe` (`FORMAT_SPEC.md`, section 21). What is still open is in gaps 62 to 72.
14. **Effects and animation: built on 2026-12-19** (section 16 of the specification; what was run is in
    `ACCEPTANCE.md` and `TEST_RESULTS.md`, "effects and animation", both halves; the game's rules are in
    `FORMAT_SPEC.md`, section 7 and section 21: `.mani`, `.vani` and `.ani`, `.eft`). An Effects page beside Tables,
    the client's folders and Maps lists every `.eft`, `.3de` and `.Seff` of the client; the effect inspector shows
    the preview with an emitter left out or played alone, each emitter's values, the textures and who uses them, and
    what of the preview is the game's and what the studio's own; a placed effect has a card on the map page (its
    sequence changed by a list, a preview, its file opened), is copied, replaced and deleted from anywhere in its
    list; an emitter without size keys is 0.3 across in both pictures, as in the game. On the 3D map page a "Play
    animations" switch plays what moves: the buildings of the MANI rows by the game's own steps, the vertex models
    of lists 4 and 5 by their files' frames, and the standing clips of the monsters and NPCs near the camera; it
    stops while the page is hidden, and a note says what plays, what is not drawn, what did not read, and which of
    it follows the game's rule. What is still open is in gaps 73 to 84.
15. **Advanced world-building: built on 2026-12-19** (section 17 of the specification; what was run is in
    `ACCEPTANCE.md` and `TEST_RESULTS.md`, "foliage, splines, prefabs and the generator"). The Foliage tool's rule
    places a group of up to 16 models by their weights, off ground too steep or too high or low, clear of what
    stands there, by a seed that can be typed, and an Erase brush takes its places away. The Road tool lays roads,
    paths and rivers through clicked points, curved or straight, and places fences, walls, a bridge's deck or rows
    of decorations along a line; at Save the line is the file's ground and every place a row of its list. A stamp
    says what it is (a village, a camp...), lists the files it needs and which of them the open client lacks, and
    "Groups on this map" finds what stands together to save as one. Tools > Generator makes a forest, a mountain, a
    valley, an island, a village, a city, a road, a river, a PvP arena, a monster camp or a dungeon's decoration
    from the client's own models: looked at first (the ground drawn as the save would make it), then kept as one
    step that one Undo takes back. While a plan is looked at the tab takes no other edit, Undo included: every
    other tool reads the ground the plan is drawn on. What is still open is in gaps 85 to 91.

16. **Advanced editor features: built on 2026-12-19** (section 18 of the specification; what was run is in
    `ACCEPTANCE.md` and `TEST_RESULTS.md`, "advanced editor features"). Build > Check the map for problems lists
    twins, floating and buried models, rotations that are none and places off the field, each a click to its row.
    Build > Changes compares any two saved versions, a `.wld` from the disk or the same map of another client, and
    draws the models themselves in the colour of how they changed. Edit > Find and replace renames the files rows
    name, with a preview, and repairs names the client has no file for from the files whose name is near. Build >
    Dependencies of the models shows what each model needs and what names each texture. A folder of the outliner
    is a layer with an eye and a lock; World > Versions takes named snapshots, says what the history holds on the
    disk and removes the older saves on request. A tab's unsaved edits are written to the studio's own folder of
    the map as they are made, and offered when the map opens after the studio stopped. Build has the slope of the
    ground, the collision meshes of the placed models, and where rows and drawn triangles are densest. All of it
    is in the studio's folder of the map, none in the game's files. What is still open is in gaps 92 to 98.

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
14. **A row's identity: closed on 2026-12-19** for a tab's edits (`map_ids.rs`; `ACCEPTANCE.md`, section 6): a
    row is known by its place in the file the edits began on, an added one by its edit, and the Edit view shows
    what the file holds for each. Left: the identity is not kept in a file, so it does not outlive a save that
    changed a list's count (`QUESTIONS.md`, 13); the workspace's own lists still address rows by list and index.
15. **Dungeons: built on 2026-12-19** (section 13): the floor under a place and under the pointer, storeys shown
    alone, ceiling hiding, the collision's picture, a small map, and placing on a chosen floor, in the "Dungeon
    floors" window. Still open: gaps 50 to 56.
16. **Turning: built on 2026-12-19** (gap 5): yaw, pitch and roll, a chosen step, and "Repair rotation" for a row
    the game can make no rotation of. Still open: nothing lists the rows of a map that need the repair (gap 24).
17. **Selecting: built on 2026-12-19** (gap 5): Shift, lasso, by name, by kind, within a radius, inverse, hide,
    isolate, lock, pivots, align and spread. Still open: what is hidden or locked is kept for the session only and
    by row number, so it is let go when rows are added or taken out (gap 14); server rows under a group's handles
    keep to the ground, whole steps and a turn about the vertical, and an area is carried but not turned.
18. **The Content Browser: built on 2026-12-19** (section 11 of the specification; what was run is in
    `ACCEPTANCE.md` and `TEST_RESULTS.md`). The client's art by category in a grid of pictures or a list, with a
    search, folders, favourites and what was placed lately; a side for the item clicked with its preview (turned,
    zoomed, its stored frames played), its textures, the rows and maps that name it and the replacing of rows by it;
    a see-through ghost where a placement would go; a report of what the map names and the client lacks; a `.glb`
    or `.obj` of your own made into a model; and a copy that is kept when the studio closes. A replace and a paste
    go by file name, looked up in the list of the map written (`library/replace.ts`,
    `crates/studio-art/src/legacy/world_write/replaced.rs`, `crates/studio-world/src/clip.rs`).
    Not built or not run: gaps 37 to 43.
19. **Closed on 2026-12-19:** the terrain panel has the exact height, noise, erosion, terrace, plateau, slope
    and curve brushes, square, rectangle and mask shapes with a falloff, a measure tool, and a palette that adds,
    replaces and takes out a slot.
20. **The interface:** the workspace was built on 2026-12-18 (menu bar, command search, docks, saved layouts, the
    map's keys set by the user, Ctrl+S saving on the map page; `ACCEPTANCE.md` has what was run). Still open:
    - a map with no `.svmap` opens on the `.wld` page, which has no workspace;
    - a floating panel stays inside the studio's window;
    - the history panel names the client map's steps and only counts the server map's;
    - no right-click menu on the outliner's rows or on the assets;
    - a server row shows no Materials;
    - the table editor's own keys cannot be set;
    - (closed 2026-12-20: the settings page opens with or without a project, from the sidebar.)
21. **Finding files:** the Game picture takes a file of the same name from anywhere in the client when the path is
    not found, which the specification forbids for terrain textures; names found twice are not reported.
22. **Effects and moving parts:** an effect placed on a map cannot be deleted; windmills and other moving buildings
    are read, not played.
23. **The command line:** no start for terrain, `.svmap` or effect tests, for a benchmark or for a picture.
24. **Problems:** nothing finds a floating or buried place, a bad rotation or the same model placed twice.
25. **Papers:** `BUILD.md` and `FORMAT_SPEC.md` are written (2026-12-18), and a release build was made and run. The
    installers were made on 2026-12-20 from a clean copy of the source on the builder's PC (`BUILD.md`); they
    have not been installed, signed or tried on a clean machine.

Found while running the first milestone's list on the program (2026-12-18), not yet done:

26. **The episode question does not name the folder** it asks about, so a folder opened by mistake is not seen
    until its tab shows.
27. **"Save as…" is in the client map's Edit view only**, not on the 3D page where the edits are made.
28. **A dungeon in the Game picture is poor:** the fog hides all but the nearest rooms from the opening camera.
    (The Studio picture draws the layout file, `.dg`; seen on 2026-12-19.) Redo in the terrain panel has no run
    of its own yet.
29. **The Game picture left a building undrawn.** Found on 2026-12-19 on map 18: building row 2 was not drawn from
    a camera south of it, and not after a move 28 steps east, while the studio's handles stood at its place; from
    above, and after a move north, it was drawn. The Studio picture drew it every time. Not looked into: the
    game's own rule for what it draws from where.
30. **A scaled copy of a model** (section 9: "may create a scaled copy of a supported asset after confirmation")
    is not built; `QUESTIONS.md`, question 5.
31. **Duplicating many at once is slow.** Found on 2026-12-19: 297 grass rows doubled in 1 second, 1,188 in 9
    seconds, 2,376 in 39 seconds: the time grows with the square of the number, each new row being one edit applied
    to the whole list. Nothing is lost; the page waits.
32. **A map of 100,000 placements: closed on 2026-12-20** with section 19. The real sample's largest map (67,875
    placed things) filled to 99,915 drawn instances in the program holds 60 pictures a second from every view
    measured, a row is dragged there at 10.3 ms a move, and a map saved with exactly 100,000 (the format's limit)
    opens again in a second (`TEST_RESULTS.md`, "rendering and performance"). The World Outliner was run on a
    map of 100,000 placements on 2026-12-20 (`TEST_RESULTS.md`, "The World Outliner at 100,000 placements"): 16
    lines in the page, a search in 6 to 21 ms. Left: that scratch map has no model files beside it, so its own
    picture was not measured.
33. **The bar says "Not saved" after undoing past a put-back** of a server row's value, though every value is the
    file's again; Redo says "All saved". Found on 2026-12-19; the table's own count of changes.
34. **Undo after an edit of many leaves one of them selected**, not the many. Found on 2026-12-19.
35. **A model missing from the client was not met.** The Episode 6 client at hand lacks only two music files and
    five sounds, so the missing mark, filter and card were run on those; a missing `.smod` is covered by the rule
    tests alone.
36. **The outline of a map is one file with no revision.** Two windows of the studio on one map would each write
    their own folders and labels over the other's; the last one wins. The studio has one window today.
37. **Effects, music and sounds have no picture and no preview** in the Content Browser: an effect is not played
    and a sound is not heard there. Models only.
38. **Textures are not a category.** A model's own textures are shown under its preview; the client's textures
    cannot be walked by themselves.
39. **An imported model is not seen until the change list is applied to the client.** It is listed and can be
    placed, but has no picture, preview or ghost, and the map's picture marks it as missing. Imports are static
    models for buildings, shapes, trees and grass; importing the same name again replaces the waiting one.
40. **The report's texture lines were not seen in the program.** The Episode 6 client at hand lacks no texture of a
    model its maps name; those lines are covered by the rule tests alone. The same holds for a missing model
    (gap 35).
41. **"Find all references" names the other maps, not their rows.** On the open map the rows are chosen; for the
    rest of the client the maps that name the file are listed, and each has to be opened to see where.
42. **A name no row uses stays in a map's list after a replace.** The list only grows (256 bytes a name); nothing
    takes unused names out. The client reads such a list as it is.
43. **The ghost over the Game picture is drawn by the studio's layer on top**, so it is not hidden behind what the
    game draws in front of it; and the keys of an action started in a dock (Undo after "Replace") reach the map
    only because the dock hands the focus back to it.
44. **The studio makes no coverage texture.** A slot that has none on a tile (a slot just added, or one the client
    never had there) is painted through the map's slot grid only: whole 32-unit patches, no soft edge. Making the
    file needs a ruling on its colour blocks, which the game adds to the detail texture (`QUESTIONS.md` 8).
45. **A painted map was not looked at in the game.** The 3D ground follows Game.exe's draw as read; the two
    pictures were not held side by side, and where a patch's fringe slot is drawn only near the camera the studio
    draws it always.
46. **Baking makes a picture, not a texture of the client.** "Bake to a picture" saves the blended ground as a PNG
    beside the client; no detail or coverage texture is made from it.
47. **A whole-map fill and a 2048-pixel bake hold the page** for the seconds they take: they run in one piece.
48. **Other episodes in the program.** The coverage files of Episode 4, 5 and 8 clients were read by a test, not
    painted in the program; an Episode 8 field's layers were not edited.
49. **The `.wld` page reads no coverage.** It paints the slot grid and says so; the blended ground and the
    coverage brushes are on the map's own tab only. The old one-slot-a-sample picture there does not follow a
    slot's new texture until the page is loaded again.
50. **Inside a node that has collision, only the collision is floor.** A deck drawn there with no collision of
    its own (map 38's at 21, 27 and 34.5) is a floor only with "what is drawn" chosen, which leaves the collision
    out. "Both" adds what is drawn in the nodes with no collision at all; nothing mixes the two triangle by
    triangle.
51. **The game's own rule for a slope that can be walked was not read from Game.exe.** The specification's test (no
    steeper than 60 degrees) is used, and whether the game stands a player on collision alone was not followed
    either.
52. **The Game picture shows every floor.** A storey alone, hidden ceilings and the collision's picture are the
    Studio picture's.
53. **The small map is a picture of the floors**: no walls, doors or placed things, and it is saved as a PNG beside
    the client, not as the map the game shows for a dungeon (which file that is was not looked for).
54. **Nothing drawn stops the pointer or the camera in a dungeon.** The pointer reaches a floor through a drawn
    roof that has no collision (map 59's glass roof), server marks are drawn and picked through floors while all
    floors are shown, and the flying camera passes through walls.
55. **A storey is a band of heights of the whole dungeon**, not a room: a span 4 over a floor is in that floor's
    storey (map 48), and a cave that slopes is cut at heights. Nothing shows one room alone.
56. **Other episodes' dungeons in the program.** The 234 layouts of four clients were read and measured by a test;
    only an Episode 6 client's dungeons were opened in the program.
57. **Only Episode 6's game was read for water, fog and sky.** Where the water lies, how its texture repeats, what
    its colour and frame time do, that the map's two fog distances are read and never used, and which of its three
    colours fogs the map are Episode 6 `Game.exe`'s. The games of Episodes 4, 5 and 8 were not read (their layouts
    and maps were, by tests), nor was Episode 6's shader path for water (its `WATER` video option). No saved map was
    looked at in the game itself.
58. **A layout's colour, frame time and frames: closed on 2026-12-19.** They are edited in the Water window like the
    tile size, into the map's own copy (`TEST_RESULTS.md`, "The water layout's colour, frame time and frames").
    Left: a frame time of 0 or less and a frame name of all 256 bytes are refused, as what the game does with them
    is not known. The map's first two colours are shown and not edited: the game reads them and no use of them
    was found.
59. **An own layout that no map names any more stays.** A map given its own layout and then another, or put back to
    the shared one, leaves `<map>_water.wtr` in the change list (or the client) with nothing naming it; nothing
    removes it. A map that the change list adds (not one it replaces) is not counted among the maps that share a
    layout, and one map of the client that cannot be read stops the count, and with it every water edit, in words.
60. **The Game picture draws the water and nothing else of this section.** No sky dome, no cloud sheets, and none of
    the preview's switches (water, frames, fog); its fog is its own. It does read a map's own layout before it is
    saved: the studio hands it over beside the map.
61. **The sky and fog preview's shape is the editor's own.** The dome's shape, how the cloud sheets are blended,
    their staying over the camera and the empty picture taking the fog's colour were not read from the game; the
    hard-coded sky of four dungeons (maps 39, 40, 60, 81) was reported by one reading and not checked again. A
    dungeon whose file holds no sky names cannot be given any: none is ever added to a file.
62. **The server's program was not read.** What the game's client reads of a `.svmap` was read from Episode 6's
    `Game.exe`: the size, the walls, two lists it steps over and the monster areas, and nothing after them
    (`FORMAT_SPEC.md`, section 21). The NPCs, portals, respawn areas and named areas are the server's alone: their
    layout rests on all 154 server maps of two real clients reading to their last byte and writing back as their own
    bytes, and the names of their fields on the reader as it was found. The other episodes' games were not read.
63. **A spawn record's two numbers are a monster and a count by measure, not by a program.** The game keeps the first
    number of each record and no code of it was found that looks at it afterwards. Measured: 1,620 of the 1,622
    different numbers in an Episode 6 client's server maps, and 1,591 of 1,593 in an Episode 8 client's, are rows of
    that client's monster table.
64. **No respawn time, and an area's heights are of unknown use.** The file holds no respawn time, so the editor has
    none to show or edit; where the server keeps it was not looked for. The game reads an area's two heights and does
    not use them; what the server does with them is not known. A new area is as high as most of its map's (2 where the
    map has none), and a moved area's heights follow the ground.
65. **Monster and NPC models stand still, and only in the Studio picture.** A model is drawn in the first frame of its
    clip; the Game picture draws the areas, marks, names and dots, not the models. The file holds no place for a
    single monster: where the dots and models stand inside an area is the editor's own spread.
66. **A restricted zone is shown here, not edited.** The zones come from the client's `world\TacticsZone.zon`, one
    file for all maps; a zone is edited on that file's page. The server's map file holds no restricted, safe or
    fighting zone. Of the test client's maps one (48) has a zone.
67. **A monster area's name is hidden beyond 450 steps**, so that a whole map from above is not covered in words; the
    marks stay.
68. **The server map's steps have no names in the History tab.** The tab lists the client map's edits by name and says
    that the server map has steps to undo or redo, without listing them.
69. **A plain press on one of several chosen things lets the others go**, as a press chooses; many are moved by the
    handles or by numbers. Ctrl+D puts a copy two steps beside, the panel's Duplicate one width beside.
70. **A step of both files is taken back whole only while nothing else was edited since.** Steps made one right after
    another are undone and redone whole, one after another (closed on 2026-12-19). With an edit of either file made
    between or after them, Undo steps each file apart, as before: the server map's own steps first.
71. **A damaged file to save was not seen refused in the program's window.** The program's own writer does not make
    one, so the refusals were met by tests of the save itself, on a made-up map and on the 154 real ones.
72. **A file put back after a failed read-back is the one held just before that write.** When a saved table file does
    not read back as written it is put back; were another program to write the file in that instant, its bytes would
    be replaced too. Not seen; the file's own check for a change by someone else runs before each save.

73. **Nothing moves under the Game picture.** The studio's own renderer draws no moving building and stands every
    vertex model and creature on its first frame; the note says "Not played in the Game picture".
74. **How fast a moving building or a vertex model moves follows the page's frames**, as in the game it follows
    the game's (one step for each frame that reaches the file's milliseconds; `QUESTIONS.md`, section 12).
    **Closed on 2026-12-20:** the list "Played" beside Play animations chooses the game's rule at 60 or at 30
    frames a second, whatever the page draws (`anim/frames.ts` `GameFrames`; `TEST_RESULTS.md`, "Animations as at
    60 or 30 frames a second").
75. **Every copy of a vertex model shows the same frame.** One count is kept for a file, where the game keeps one
    for each copy, all started together.
76. **All who share a look stand in the same pose**, at 30 frames a second: no blend into the clip, no second clip
    now and then, and the byte that sets a creature's speed in the game is not known.
77. **A map keeps at most 256 MiB of vertex frames and 256 MiB of standing poses** (48 poses a look). A model or a
    look past that stands still and is listed. The frames' cap can be passed by one file (at most 96 MiB). Neither
    cap was met in the program.
78. **A vertex model that plays is picked by the shape of its first frame.**
79. **Effects on the map are marked by points, not played in the map's picture.** A placed effect plays in its card.
80. **No tool sets a chosen effect sequence down at a pressed point of the 3D map page.** A new effect is a copy of
    a row (Ctrl+D, Duplicate, or a paste) whose sequence is then chosen in its card; a map without any effect row
    gets its first by a paste from another map, which was not run.
81. **The older `.wld` world page was not run with moving buildings**, and plays nothing.
82. **A moving building keeps its state by its row's number.** The studio neither adds nor takes out MANI rows, so
    no row takes another's state today.
83. **An emitter's warning is shown as its short name, its words on the pointer.** A sequence's warnings are written
    out under its line.
84. **Small things the reviews left**: the standing clips not read are counted by their reasons, so two looks with
    one clip and one reason count once; frames already asked for when a map is closed are still read (four files at
    most); a clip is read before its size is checked against the cap (the answer itself is capped); the emitter rows
    of the inspector are not reached by the keyboard; a file's emitter names show in the client's code page,
    unconverted.
85. **A river and an island are ground only.** A river (drawn, or the generator's) is a bed cut and painted along
    its line, and an island is raised from ground lowered round it: no water is laid with either. The map's water
    is one level over the whole map, set with the Water tool.
86. **A place along a line or of a rule is not tilted to the slope.** It stands upright on the ground under it,
    turned along the line; a fence over steep ground steps, it does not lean.
87. **No ready-made prefab ships.** The public repository carries no game data, so there is no village or castle
    to put down before one was saved. The seven kinds, the kind filter and "Groups on this map" (which finds a
    client's own villages and tree clusters to save) are what there is.
88. **The generator is on the map's 3D page only**, not on the older `.wld` page, and the new parts of the Road
    and Foliage tools (models along a line, groups, the Erase brush) were not run on that page.
89. **Not run of the generator**: a saved map opened in the game; a river given an end; a valley given a second
    place; a plan the Rust side refuses at Preview; the monster camp on a dungeon map; a refused Apply (its code
    puts the ground back and lets the tab go; no way to make the edit fail was found in the program's window); a
    new area of the server's map drawn over a plan that is looked at (the map answers its own ground then, which
    was read in the program; the drag itself made no area on the tab used).
90. **What the generator does not promise.** A road's way is found on a grid 8 units apart and keeps its width
    clear of what stands there where it can go round; where it cannot, the plan says how many things stand on it.
    A city or a road that would run over the field's edge is refused, not clipped. The models chosen are kept
    from one map to the next until "This map's own" is pressed. A road's steepest climb is said in the plan's
    words; an end chosen on a bank stays steep.
91. **Small things the reviews left**: what the third round found (the server half's tools reading a plan's
    ground) was changed and run, but not read by a fourth reviewer; a ladder moved in the instant before a Preview,
    whose server half is then refused, cannot be taken back until the plan is thrown away; no test makes a rule's second list refuse after its first was written (the
    code puts the bytes back; the tests refuse before any write); a rule of more than 16 models was refused in
    tests only; a stamp's kind, like its name, may hold a control character; after a stamp is saved again its
    needs line shows the earlier answer until the new one arrives; the status bar counts a plan of seven edits as
    seven, though one Undo takes them; "1 building" in a stamp's needs was corrected and not looked at again in
    the window.

92. **The checks of placed models measure a field only.** Floating and buried need the ground under a row: a
    dungeon's rows are not measured against its floors. The distances said (60, 6 and 3 above, 30 under) are the
    studio's rulings, in each line. A rotation that is none and a place off the field were made by typing in the
    Client map view; no map as shipped has one.
93. **Differences.** At most 96 different model files are drawn in colour, the rest stay dots and are counted.
    Rows of a list that have no place (a respawn's boxes) are paired by their order when nothing else tells them
    apart: with one taken out and another changed in one step, the wrong one of the two may be called changed. A
    model file whose read failed is said like one the client does not have ("does not have or cannot open").
94. **Recovery after a crash, what it does not keep.** Edits made in a `.wld`'s own tab; what was edited in the
    last wait before the stop (1.5 seconds, up to 30 after a write that took long); a map whose 3D page was never
    shown in that run; a record of client edits over 96 MiB (said, and kept in the tab only). Kept client edits
    whose file changed since are offered with that said, and are for the Edit view to apply; not run. The
    studio's own "Discard and close" with a map open leaves the kept edits, which are offered at the next open.
95. **Backups.** The `.bak` and `.orig` a save leaves beside a file are not listed or pruned by Versions. A kept
    copy is checked by its size when it is written again and by its SHA-256 only when it is read: one damaged at
    the same size is found when it is brought back, not before. A trim with snapshots present was run in tests.
96. **The dependencies stop at animation files.** They follow a model to its textures, and a map to its terrain
    textures, its effect file with what its effect rows draw with, its music and its sounds (section 4,
    2026-12-20); not a model's animation files. A texture the client lacks and a model that does not read were not
    seen on a real map (tests hold them). The map's own `.wld` is among "the client's maps" that name a file.
97. **The performance heatmap as a measurement: closed on 2026-12-20.** Beside the count from the files, Build >
    Performance, "Measure the whole map" times real pictures at 64 places of the map (the page's and the card's
    time, draw calls and triangles of each) and draws the result over the ground (`ACCEPTANCE.md`, section 18).
    Left: it looks at each place from one height and one side only, and its 64 places are not finer on a big map.
98. **Small things the reviews left** (section 18): a thing hidden by hand and then by its folder is shown again
    when the folder is; taking a folder out shows and unlocks its things without saying so; the "does the client
    have this file" answers of Find and replace are kept while its window is open; a rename that changes only
    the case of a name is not listed, and a part cannot be replaced by nothing; the Maps page's "Unsaved edits
    kept" mark is read when the page opens; what `draftOf` brings back is checked for its shape, not each edit's
    fields; `legacy_model_collision` has no limit on all files together (4,096 files a call).
99. **Writers no panel reaches yet** (sections 3 and 6, 2026-12-19): a motion (`.mani`), a vertex model
    (`.vani`) and a read static model (`.smod`) are written again by tested writers, run on every such file of
    the four clients, and nothing in the program calls them yet. A motion's values belong in the moving
    building's Details; a model's texture name in the model's page.
100. **What the save's proof does not cover** (section 6): a map's rows cannot be reordered. An NPC is taken out
    of the middle of its list with its server row since 2026-12-20 (`QUESTIONS.md`, 13 and 17); the save's hold
    knows the server's NPC again by type, id and place, so one put back and moved more than half a step is not
    held, and the check and the save are two steps a server Undo could in theory fall between. The twelve bytes after the effects, the 28-byte records
    and the spawn groups are kept and proven unchanged, and still not decoded: their meaning needs the game's
    code. Rows and names an edit adds or takes out are proven exactly (which went, what each new one holds). A
    ground edit is proven less closely: a stroke owns the whole plane of heights, a paint stroke the whole plane
    of slots and a coverage edit its layers, so the proof says nothing else changed and not that each height is
    the stroke's; a rule's places are proven but for their heights. The proof reads the whole file for each edit,
    so a save of thousands of strokes takes that many readings. A values-only edit of a file whose parts cannot
    all be accounted for is taken by the tab and refused by the save, in words; no such file was found or made.
    A file index set past the end of an object's, a music zone's or a sound's names is taken by the tab and
    refused by the save.
101. **The picker's cells: closed on 2026-12-20** with section 19. Both pictures now keep a tree of boxes over each
    model's triangles (`pickBvh.ts`, `pick_tree.rs`): 49,928 triangles and 10,000 rays take 18 ms where trying
    each triangle took 5,135 ms, with the same hits.
102. **What the asset index and the reviews of sections 2 to 6 left** (2026-12-20; no critical or high finding is
    open). The index: names are compared without regard to case for ASCII letters only; a file a change list
    only adds is in the index once the client is saved; `data\X` and `X` count as two folders when one client has
    both; a closed client's index stays in memory until eight newer ones replace it; the summary sends every file
    of one name, however many folders hold it. The dependency list looks music, sounds and effect files up by
    their paths through the change list, not the index (slow only on a map with thousands of sound names), and a
    change list that does not read counts there as one that renames nothing. The missing report, the Dependencies
    window and the library's file lists are not asked again when the client's files change under them: they are
    when they are opened again. A map's music is offered from `Sound\Music` and its sounds from `Sound\Back`,
    and looked for there first, then in `Sound` and at the root: a namesake there counts as found.
    The Edit view: a click on Save or on another cell in the moment a typed value is on its way does nothing
    (the buttons are off until the answer); a value that was refused goes back into its field and takes the
    keyboard, and leaving it a second time lets it go; one put back over a name can sit on another name after an
    Undo made in the same moment. A text refused in the Water window is marked without words beside it, where a
    number has them, and a number refused there can be said twice. The client's places of a map just left stay
    until the next map's are read. Two code paths still decide the episode rule (the index's number at about
    fifteen places, and the profile).
103. **What section 19 (rendering and performance) left** (2026-12-20; no critical or high finding is open; the
    choices are `QUESTIONS.md` 14).
    Not built: level of detail (the formats hold none); hiding anything but grass by distance; a budget in bytes
    for what is sent to the graphics card a frame; putting textures or shapes away inside one open map.
    The Game picture: it reads its map whole before its first frame and its ground is one buffer, not patches;
    its tool has no count of asset requests and none of ground updates; its pick's time is not cleared when
    another map opens; for a few microseconds while another map opens one report of its counters can carry the
    new map's start; a model with no meshes is counted among the instances drawn; its card time depends on the
    driver answering (it says nothing when not); its `STUDIO_WORLD_VIEW_CULL` switch knows only "0"; one of its
    tests (`real_models_are_hit_at_the_same_distance_with_the_tree`) passes without a real client; on the scratch
    client with 100,000 placements and no model files its picture stayed white (seen once, not looked into).
    The Studio picture: three.js's own renderer makes about 225 KB of short-lived lists a picture at 1,833 draw
    calls, which is not ours to change short of drawing fewer batches; on a map with moving buildings what a view
    sees is worked out for every picture while they play (0.7 KB and about 2 ms at the limit), and each moving
    building makes one matrix a picture; with the picture split in three, what each view sees is worked out and
    sent again for every picture; the tree for a model's picks is built at its first pick and takes about 100
    bytes a triangle, with no limit over many big models; a label is not drawn at all where the browser gives no
    2D canvas; a terrain tool on a look-only view of a split picture is not looked into.
    The Performance window: it takes up to half a second to change to the Game picture's counts; a measurement
    that ends after the window is closed sets a value nobody reads; the same view measured 107 pictures a second
    just after the studio started and about 150 later, and why was not found; the numbers at the limit were not
    measured again after the review's fixes.
    Not from this section, seen in it: nine test files name a drive folder as their default place for real data
    (taken out since: they read `SHAIYA_CORPUS_DIR` only), to be looked at before the repository is pushed.
104. **What section 20 (undo, redo and the history) left** (2026-12-20; no critical or high finding is open; the
    choices are `QUESTIONS.md` 15).
    To be taken first, measured: **an edit of the client's map gets slower with every edit the tab keeps.** Each
    reading applies every kept edit again, and each is checked on a copy of the whole file as the client would
    read it (`map_edit.rs` `edit_with`, `world_write.rs` `edited`: about four readings and one copy of the 1.19 MB
    map an edit). On map 18: 17 ms with 1 edit kept, 46 ms with 10, 187 ms with 50, 405 ms with 100, 675 ms with
    205; one Undo or Redo by the toolbar at 205 took 0.67 to 0.81 s; "Undo every step" over 205 steps took 79.9 s
    (82 and 84 s again, with a test suite running beside it), a save of 205 edits 1.6 s. Nothing is lost by it:
    values typed faster than they are applied wait their turn and land in order. Two ways, not built: keep the
    map as the last reading left it, so a new edit applies only itself (the bytes of a prefix of the edits, by
    their own hash, in the path a save proves); and let History go to a step in one reading where no save and
    no change of both halves lies between.
    Not built: the copies Undo steps back to are kept in memory for the run, not on disk, so a restart starts at
    the files as they are; the server's half of a save is not stepped back by Undo (its own steps go on, and the
    next Save writes what is shown); the list's folders and labels keep their steps only while the map's page is
    shown; History draws every step as a line (207 lines at 205 steps; a tool that makes thousands is not tried)
    and works its lists out again at every picture; a step of the client's map that was saved is no longer marked
    "both halves" in its list, and Undo's title names its last edit; with more than 500 steps of the server map
    the count "to redo" under its list can be off; Redo is shown in the Edit page only when there is one to make.
    Not run: a save into the client itself (the test client is never written), so that such a save lets go of the
    saves kept for it (`save.rs`) is read, not seen; the Settings page's own field typed into (since 2026-12-20
    the page opens with no project and the field was seen there showing 256; it is the History panel's field
    with other words around it); a
    reading of the settings that fails (a save then keeps nothing and says why: read, not seen); a history
    memory of thousands of megabytes; two tabs of the same map at once in the program (the other writer was the
    studio's own commands, asked for as a second tab would).
    Small, seen: with the bottom dock dragged tall the list of placed things has no height at all; an offer of
    edits that were not saved, left unanswered, keeps new edits from being kept on disk (section 18's rule, easy
    to forget); a yaw of 90 typed gives a forward of 1.0000013; a step's words give the value as the file holds
    it ("746.0499877929688") beside the one typed ("746.04"); a step back that ends after its tab closed leaves
    the save's edits kept for that tab, to be found when it opens again; when the studio's kept-edits record and
    the step back disagree for a few microseconds an edit made exactly then could be counted in the wrong
    gesture (not seen); the reviews' other low findings (the keeper's lock is held while a step back writes; a
    save reads the copy it replaces even where the memory is 0; ids of saves start again at 1 with each run).
    From the last review, not changed: a step back over a save that is no longer held asks for the change list
    first (`map_edit_steps.rs` `back`), so it makes the list's folder if there is none, and with another studio
    holding that list it says "held right now by …" where "no longer holds" is the answer (asked again, it gives
    it): look at what is kept before the list is asked for, and again after. A step back that waits for a save
    of the client holds the client open, so that save can answer "The client is being read right now. Save again
    in a moment." (as before this section). The test of the lock order waits 0.3 s for the step back to reach
    the list: on a slow machine it could pass without having tried the order.

105. **What section 21 (the headless tests) left** (2026-12-20; no critical or high finding is open; the choices
    are `QUESTIONS.md` 16).
    Not built: a camera argument for `--screenshot` (it looks at the map's first place from above and behind); a
    `--test-safety` start (case H is tested under `cargo test`, where a fault can be put in at one step); an
    offer in the program to go back to the index a save of an archive kept (`data.sah.before-<time>`: done by
    hand, and run so). (`world-editor.exe` is in both installers as built: `BUILD.md`.) The words of a save into an archive do
    not say that the files it moved were read back before the new index took its place (`sah/edit.rs` does it;
    the folder's save says it).
    What the trials do not reach: the "save" trial writes the file's own bytes and reads them with the client's
    reader, since the studio's writer changes a copy of the file and never builds one anew (the writer is tried
    by the trials that change something); "undone and redone" in the map trials is the tab's own way, the list
    of edits made one shorter and applied again, not the page's Undo buttons (those were run in section 20);
    `--test-gizmos` checks the page's arithmetic on made-up scenes, not a drawn picture; an arrow that crosses a
    square on the screen is asked in two of twelve scenes; the checks set their cameras up with a copy of the
    stage's two numbers (how far back an orthographic camera stands, how far each sees).
    Small, from the reviews, not changed: two starts of `--test-gizmos` at once share one browser profile folder
    in the temporary folder (two at once were not tried); a scratch folder that cannot be
    removed at the end is a note, not a failure; `--hardware` with a frame of one colour does not fall back to
    the software renderer; `--screenshot <file> <png>` with a `world` folder right under a drive walks up to two
    million files before it says the place is no client; a scratch folder that cannot be made ends with 2; in
    the effects' trial a value that is no number, set back by the file's own bytes, is counted as changed and
    set back; a folder's save takes each file's SHA-256 three times (written, before its place, in its place);
    a file another program rewrites in the instant after the studio placed it would be taken back with the rest
    of a refused save (`folder_write.rs` `undo`); empty folders a refused save made stay; of two files of one
    name under a folder the first found is read (`source.rs` `find_named`); the page's self-test window loads
    the whole program's page first, so a fault in that would show as "did not report" after 60 seconds.
106. **What sections 22 to 24 and the owed work left** (2026-12-20; no critical or high finding open after two
    review rounds). Seen in the runs and not changed: the World Outliner's counts are written without a comma
    ("20000 chosen"); the words of a held NPC save are said twice (the tab's message and the page's); Undo's
    tip names a both-halves delete two ways; Delete's tip begins "Delete. Delete:". From the reviews: the NPC
    save's hold is tested by its rule (`serverStillHolds`) and by the text of the three saves, since the test
    runner cannot load the page's own modules, so a renamed field there would not fail a test; a "Save as…" held
    for an NPC says "was not saved" of a copy. From the audit of fixed faults against tests: of about 172 faults
    `TEST_RESULTS.md` records as fixed, about 75 have a test that would fail again, 39 are unsure and 58 have
    none; the largest groups without one are page behaviour (locks and keys during a drag, the generator's
    refusals while a plan is drawn, the outliner's list) and three in Rust (a dungeon folder spelt in another
    case, a ground edit read as "changed", a server map put back when it cannot be read again). The specification
    asks a test for every fixed fault: not met, and the first thing to take up after gap 104. Not done at all:
    the game itself run with a saved map; the installers signed, installed or tried on a second machine.
    Since the owner's answers of 2026-12-20 the 144 tests that read the sample clients are `#[ignore]`, and fail
    when asked for without the folder. Left: tests that read other real folders (`SHAIYA_CORPUS_DIR`,
    `STUDIO_FOLDER_CLIENT`, `STUDIO_EP6_DATA`, `STUDIO_EP8_FILES`,
    `STUDIO_SCRAMBLED_SAH` and the like) still return at once, as passed, when their folder is missing; inside
    the sample tests a client folder that is missing from the samples (`EP4` … `EP8`) is passed over the same
    way; and no start runs the sample tests alone but the Git Bash line in `BUILD.md`.

## The Linux app: what it still lacks

Since 2026-12-26 one source builds a native Linux app beside the Windows program (`BUILD.md`, "Build both programs on
Fedora"). These six work on Windows only and are to be fixed: today the Linux app refuses each. None is started. The
way named in each is a proposal from reading the code, not tried. One is closed when it works in the Linux app, has a
test that runs there, and the Windows program does what it did.

107. **The 3D Game picture.** `crates/studio-worldview` draws with Direct3D 11 (`win.rs`, `session.rs`,
    `world.hlsl`), and `crates/studio-view` lays the picture behind the window with Windows' own compositor; elsewhere
    both are stubs, and `commands/game_view.rs` says "the game view runs on Windows only". The largest of the six. It
    needs a second renderer (Vulkan or OpenGL, or wgpu, a new dependency the owner has to agree to), the shaders for
    it, and a way to show its frames in a WebKitGTK window, on Wayland and on X11. What reads the scene, culls and
    picks is already apart from Direct3D. The Studio picture (three.js) does not depend on it.
108. **Dragging files out to other programs**, and copying them to the clipboard to paste elsewhere.
    `crates/studio-drag` is Windows' OLE drag (`win.rs`); elsewhere `drag` and `copy` say "dragging files out needs
    Windows". Way: a GTK drag source and clipboard that offer `text/uri-list`, from the window's own thread.
109. **Scripts.** A script runs in a process jailed by an AppContainer and a job (`crates/studio-jail`, `win.rs`), and
    `stub.rs` refuses to start one elsewhere. Way: a jail of Linux' own behind the same functions (namespaces, seccomp
    or Landlock, with limits on memory and CPU time). A script is never to run without a jail to get this working:
    `crates/studio-script/tests/hostile.rs` has to hold there too.
110. **FBX import.** The reader of an `.fbx` runs in the same jail (`crates/studio-art/src/model/fbx_host.rs`), so it
    waits for gap 109 and should need little more.
111. **"Open with".** `legacy/outside.rs` `start` runs Windows' `OpenWith.exe`; on Linux it refuses, and only a document
    opens, in its kind's own program (`xdg-open`). Way: the desktop portal's `OpenURI` with `ask`, which shows the
    desktop's own list of programs. It must never start the file itself.
112. **Signing in to SQL Server with a Windows account.** `legacy/db/mssql.rs` takes a SQL Server user and password
    alone on Linux. Way: Kerberos, by the `integrated-auth-gssapi` feature of `tiberius`, for a PC with a ticket of
    the server's domain; it adds a system library to the build and to the PC. To be tried on a real domain.

In the order proposed: 111 and 108 (small), 109 with 110 behind it, 107, and 112 when someone needs it.

## Papers

- How to use the map editor: `docs/WORLD_EDITOR.md`.
- Building, the checks and the installers: `BUILD.md`.
- File layouts, each statement with the code it comes from: `FORMAT_SPEC.md`.

- Every requirement of the specification and whether the code holds it, and what is met by a run: `ACCEPTANCE.md`.
- Choices waiting for the owner: `QUESTIONS.md`.
- Building and testing: `README.md` (Build, Test).
- What was run and what it gave: `TEST_RESULTS.md`.
- Each reader's and writer's comments cite the game code they follow.
