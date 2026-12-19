# The world editor's requirements, one by one

The owner's specification for the world editor has 24 sections. This paper takes sections 2 to 21, 23 and 24 one
requirement at a time and says whether the code holds it. `ROADMAP.md` says what is built next; this paper is what
"finished" is measured against.

## What counts as met

The owner's measure, said on 2026-12-18: a requirement is met only when the program does what the specification
says and that was run and seen. Code that is there, or partly there, does not count. So the states below (FOUND,
PARTIAL, NOT FOUND, UNKNOWN) are reading notes that say where to work; none of them is "met". What is met is listed
here, each with its run in `TEST_RESULTS.md`, and nowhere else.

The first milestone's list (section 24), as run on 2026-12-18:

| The first milestone must demonstrate | Met? | The run, or what is missing |
|---|---|---|
| A professional native Rust editor interface | **No** | The interface is a web page inside a Rust program (Tauri), not a native Rust one. The specification also says to keep and extend a Rust project that exists; `QUESTIONS.md`, question 1, has the choice. |
| A functional 3D viewport | Yes | Map 18 of a real client drawn, flown and clicked in. |
| Selection of a Shaiya Data directory | Yes | A folder chosen in the Windows dialog opens as a client. |
| Opening a real WLD file when supplied | Yes | 421 maps of four clients read; a saved copy opened from a folder. |
| Field and dungeon detection | Yes | Map 18 reads as "FLD field", map 3 as "DUN dungeon"; 144 fields and 275 dungeons by `--map-check`. |
| Terrain rendering where supported | Yes | A field's ground is drawn with its textures. A dungeon has no ground: its placed models are drawn, its layout file is not (`ROADMAP.md`, gap 28). |
| A searchable object list | Yes | The list of everything placed is in this build (merge `2c628e7`) and is the workspace's World Outliner: map 18's 8,875 placed things filtered by category and by name, a row chosen and looked at. |
| Object selection | Yes | A client NPC and a building chosen by a click. |
| A working transform inspector | Yes | X, Y, Z and yaw typed in the card. |
| Moving and rotating a supported placement | Yes | A building moved and turned by typed values; a ladder object moved, turned and lifted by a drag of each handle, each undone and made again. |
| Duplicating and deleting a supported placement | Yes | A building copied (197 to 198) and one deleted (198 to 197). |
| Undo and redo | Yes | By button and by Ctrl+Z, Ctrl+Y and Ctrl+Shift+Z, for typed values, a copy and a delete; and for a ladder moved on both the client's and the server's map, both halves as one step. |
| Safe saving to a scratch copy | Yes | Save as… to a scratch file; the client's own files unchanged. |
| Reopening and verifying saved changes | Yes | The save opens its new file again and checks it before it takes a file's place; the file opened in the editor shows the move, the turn and the copy. |

Eleven of the fourteen are met, two in part, one not. Every other requirement of the specification counts as not met
until it has a run of its own here.

The safe save (section 6's save steps), as run on 2026-12-18 for both ways a client's map is saved: **Save as…** to
a file, and **Save** into the client's change list. "Tests" are the Rust tests named in `TEST_RESULTS.md`; "program"
is the run of the program on an Episode 6 client there.

| The save must | Save as… | Into the change list | The run |
|---|---|---|---|
| Check the edited map in memory before anything is written | Yes | Yes | Tests; program |
| Write a temporary file beside the target, and flush it | Yes | Yes | Tests; program (the file `18.wld.<random>.saving` seen on the disk) |
| Open the temporary file again: the saved bytes, and a map the readers take | Yes, before a backup is touched | Yes | Tests (a copy that fails is removed, nothing staged, no backup moved) |
| Keep the first file as `.orig`, once, never written over | Yes | Yes, in the studio's work folder for the client | Tests; program (three saves each way) |
| Keep the file before each save as `.bak` | Yes | Yes, there too | Tests; program |
| Put the new file in place in one step | Yes | Yes | Tests; program |
| Try again when the file is held or the step fails, then say so in words | Yes | Yes | Tests (a file really held by another handle; a step made to fail 2 times, then pass) |
| Open the file in its place again and check it | Yes | Yes, read back through the list | Tests |
| On a failure leave the file as it was, nothing beside it, the edits in the tab | Yes, the map and the label files written with it | Yes: the list is written as it was again, and a staged save it would have replaced stays | Tests (a file held, a label file held, a copy that fails through the list) |
| After a stop between steps: the old file or the new one, never half | Yes | Yes | Program (stopped for real during a Save as); tests |
| Offer the edits of that save at the next start | Yes | Yes, by test only | Program (Save as: offered, brought back, saved); tests (both) |

What these lines do not cover: "save the client" (the change list written into `data.saf` or a folder client) keeps
its own steps and was not part of this; a map put back from its kept versions is staged through the same checked
write but keeps no `.orig` or `.bak`; the edits of a tab are kept on the disk only while a save runs, so a program
that stops while a map is being edited, not saved, loses them; a label file written with a map is read again and
compared, with its own `.orig` and `.bak`, but no reader of label files opens it; a Save as stopped after its label
files and before its map leaves the new label files (each with its `.bak`) beside the old map, and the offer does
not name them; a save into the change list that is stopped leaves its temporary file in the studio's work folder,
where nothing removes it. The choices made on the way are in `QUESTIONS.md`, question 3.

The workspace (section 7), as run on 2026-12-18 on the program with an Episode 6 client, map 18 (the runs are in
`TEST_RESULTS.md`). It is on the server map's 3D page. A map that has no `.svmap` opens on the `.wld` page, which has
no workspace: that holds for every "Yes" below.

| The workspace must provide | Met? | The run, or what is missing |
|---|---|---|
| Dark graphite theme, restrained blue accents | Yes | Seen in both themes; the workspace's accent is blue, the rest of the studio keeps its gold. |
| The viewport dominating the workspace | Yes | Docks around it, resized; alone on the page with F11. |
| Menu bar: File, Edit, View, Tools, World, Build, Window, Help, Search | Yes | Every item listed and run, each one that cannot run now saying why. |
| Toolbar: Save, Undo, Redo, Select, Move, Rotate, Snap, view modes | Yes | Save into the change list, Undo and Redo of both halves, Snap (743.72 stepped to 745), 3D / Table / Client map and Studio / Game. |
| World Outliner on the left: search, layers, categories | Yes | 8,875 rows by category and name; a layer switched from it and from the View menu. |
| Details on the right: Transform, Properties, Materials, References | In part | All four for a place of the client's map (37 textures of a building, each found in the client; "in 8 maps"). A server row has no Materials. |
| Bottom dock: Content Browser, Assets, Favorites, History, Output | Yes | Each opened; an asset starred, found under Favorites, placed from there and undone. |
| Status bar: FPS, Objects, Triangles, Coordinates, Save status | In part | All five in the Studio picture. The Game picture reports no frame or triangle numbers and the bar says so. |
| Dockable and resizable panels | Yes | A tab dragged to another dock, onto another dock's tabs and over the viewport; an edge dragged and stepped by keys. |
| Floating windows | In part | A panel or a tool floats over the viewport and is dragged there. It is not a window of its own outside the studio's. |
| Saved workspace layouts, reset layout | Yes | Saved by name, used again, kept across a reload, reset. |
| Fullscreen viewport | Yes | F11 and the Window menu; what was typed in a panel is still there after. |
| Multiple viewport configurations | In part | One, two or four views in the Studio picture (perspective, from above, front, side). Only the perspective view is edited; the Game picture has one view. |
| Context menus | In part | A right click on the map chooses what is under it and opens its menu (Duplicate run from it and undone). None on the outliner's rows or the assets. |
| Command palette | Yes | Ctrl+Shift+P, "walls" typed, Enter: the Walls window opened. |
| Searchable settings | Yes | "font" left one group of six. The settings page needs a project; the Edit menu opens it or says so. |
| Configurable keyboard shortcuts | Yes | The Move tool given G and used on the map, a taken key and a studio key refused by name, Escape keeping the old key, one key and all put back. The studio's own keys (Ctrl+S, F11 and others) cannot be changed. |
| Tooltips, progress indicators, output console | Yes | Titles on every control read in the runs; the Output tab with the session's lines. |
| Recent projects | Yes | The client opened again from Home's recent list; kept as a project there. |
| Asset favorites | Yes | See the bottom dock. |
| Clear error messages | In part | Every refusal met in the runs was in words. No run went through the errors one by one. |
| Undo history panel | In part | The client map's steps are listed by name and walked to by a click. The server map's steps are counted, not named. |
| Validation panel | Yes | Six warnings for map 18; a click went to the row. |
| No rounded cards, oversized controls or dashboards | Not judged | A matter of taste the owner decides. The screenshots of the runs were looked at and not kept. |

The camera and the viewport (section 8), as run on 2026-12-19 on the program with an Episode 6 client, map 18 (a
field) and map 11 (a dungeon); the runs are in `TEST_RESULTS.md`. All of it is the Studio picture on the server map's
3D page. The Game picture draws in perspective only and has one view: its menu items for the other views are off and
say so.

| The viewport must provide | Met? | The run, or what is missing |
|---|---|---|
| Perspective camera | Yes | The edited view; a switch back from an orthographic view keeps the picture. |
| Orthographic camera | Yes | View menu; the status bar names it. A thing 10 steps wide is 299 pixels wide at 5, 50, 300 and 900 steps from the camera. |
| Top, Bottom, Front, Back, Left, Right views | Yes | Each chosen from the View menu and named in the status bar, the looked-at point kept; the pictures of the top, front and right views looked at. |
| Four-viewport layout | In part | Four views of the Studio picture; the edited one may be orthographic, and a place was picked and moved in its quarter (40 pixels, 6.14 steps, exact). The three others are look-only. |
| Free-flight camera | Yes | Right button with W, A, S, D, and E and Q for up and down. |
| Orbit camera | Yes | Alt with the left button: about what is chosen, else the looked-at point; the chosen NPC stayed on its pixel, in perspective and orthographic. |
| Walk mode | Yes | Eyes 1.7 steps over the ground, 8 steps a second, the ground followed over a hill, looking ahead at the start. The two numbers are the builder's (`QUESTIONS.md`, question 4). |
| Camera bookmarks | Yes | A view kept by name, gone to from another view, taken out. A bookmark keeps a place and a direction and is shown in perspective. |
| Camera speed adjustment | Yes | The wheel with the right button held (1 to 1.95), and three menu items; the status bar shows it. |
| Focus selected object | Yes | F and "Look at what is chosen"; an orthographic view keeps its direction. |
| Frame selected group | Yes | F with five chosen put the camera over their middle. |
| Minimap navigation | In part | A field: the relief with the camera's wedge; a click and a drag move the camera. A dungeon has no picture ("no ground picture"), only the wedge. Not redrawn after the ground is edited. |
| Coordinate display | In part | The status bar follows the pointer over a field's ground. A dungeon gives no point. |
| Distance measurement | In part | A field: points by click, straight and over-the-map distances (150 pixels in a top view, 325.04 steps, exact), last point removed, cleared, copied. A dungeon: the tool says no point can be put (the studio reads no floor of a dungeon). |
| Grid overlay | Yes | Over a field it follows the ground; in a dungeon it is flat at height 0. Lines every 10 and 100 steps (the builder's choice). |
| Axis orientation widget | Yes | Turns with the view; an end clicked, or chosen with the keyboard, gives that view. |
| Right mouse + W A S D, + Q and E | Yes | Q took the camera down 4.3 steps and E back up, the tool unchanged. |
| Mouse wheel = zoom or camera speed | Yes | Zoom in an orthographic view, speed with the right button held. An orthographic zoom is about the view's middle, not the pointer. |
| Middle mouse = pan | Yes | Perspective and orthographic (100 pixels, 6.69 steps, the map following the pointer). |
| Alt + left mouse = orbit | Yes | See Orbit camera. Over a chosen thing's body Alt copies it (below); on empty ground, a corner block or the ring it never copies. |
| F, Q, W, E | Yes | Focus; Select, Move and Rotate chosen in the tool row. |
| Ctrl+D = duplicate | Yes | NPCs 48 to 49 with the client's half; the copy is the last row and is the one chosen. |
| Alt + gizmo drag = duplicate and move | In part | A monster area, a server NPC with its client half, a client building, and one of several chosen: a copy at the drag's end, the first one unmoved, one undo step, Escape writes nothing. Refused in words for effects, ambient sounds, moving buildings, zones and named boxes (the studio does not add those rows), and not in the 2D map view. |
| Delete = delete selection | Yes | The copy deleted. Found in the run: deleting a duplicated NPC's server row leaves the client half of the copy (`ROADMAP.md`, gap 12). |
| Ctrl+Z, Ctrl+Y | Yes | After each of the runs above. |
| Ctrl+S = save | Yes | With the keys on the map: the server map saved into the change list. |
| Ctrl+Shift+S = save as | Yes | With the keys on the map: the server's map and the client's world file as new files in a chosen folder, byte for byte the client's when nothing is edited, two bytes apart after one move; a folder that has a file of either name is refused and nothing is written. With the keys elsewhere it stays the studio's Save all (question 4). |
| Escape = cancel the current operation | Yes | A move, an Alt copy and a measured path given up, nothing written. |
| Keyboard conflicts resolved by the mode | Yes | E alone chooses Rotate, with the right button held it flies up; Ctrl+Shift+S on the map and in a field (above); the measure window takes Escape and Backspace while it has the keys. |
| The same camera matrices for drawing, picking, outlines and gizmos | Yes | A click in a top view chose the thing drawn there (2 pixels off its mark); moves by handle exact to the pixel size; the turn ring turns a thing by the same angle in both projections; corner blocks keep their size. |
| Orthographic object size independent of distance | Yes | See Orthographic camera. |

Twenty-six of the thirty-one lines are met and five in part. Not run: any of it with a screen reader, the grid and
the small map after a ground edit, the measure tool together with the terrain or wall tools.

## How to read it

- **FOUND**: code that does this is there, at the place named. It does not say the code was run.
- **PARTIAL**: something of it is there; the row says what is and what is not.
- **NOT FOUND**: it was looked for, with the words named, and nothing was found.
- **UNKNOWN**: it could not be told by reading.

How it was made, on 2026-12-18, at commit `78b1e40`: five readers each took a part of the specification and read the
code for it. Nothing was run for this paper. What was run is in `TEST_RESULTS.md`, and only those rows are proven:
every map of four clients read, a place moved and moved back, 400 buildings added and taken out, and a place's
position and yaw typed in its card.

Checked again by hand after the readers: a client-only edit has Undo and no Redo (section 20); a dungeon gives no
floor under a place on the server map's page (section 13); the Game picture's loader takes a file of the same name
from anywhere in the client when the path is not found (section 4). The other rows are the readers' and may be wrong
by a line number or a missed file. A row is put right when its feature is worked on.

"Studio" is the three.js picture and "Game" the Direct3D 11 one. Many features exist for the server half of a map
(`.svmap` rows) and not for the client half (`.wld` places), or on the `.wld` page and not the server map's page: the
rows say which.

## The count

| Section | Found | Partly | Not found | Unknown |
|---|---|---|---|---|
| 2. Rust technology and architecture | 6 | 19 | 7 | 0 |
| 3. Shaiya file format support | 15 | 6 | 0 | 0 |
| 4. Shaiya data directory | 5 | 7 | 3 | 0 |
| 5. Verified WLD format knowledge | 30 | 12 | 0 | 0 |
| 6. Lossless binary serialization | 25 | 12 | 1 | 0 |
| 7. Unreal-style professional user interface | 21 | 7 | 0 | 3 |
| 8. Camera and viewport | 36 | 5 | 0 | 0 |
| 9. Object manipulation and gizmos | 8 | 16 | 17 | 0 |
| 10. World outliner and details panel | 4 | 26 | 6 | 0 |
| 11. Content browser | 4 | 10 | 8 | 0 |
| 12. Advanced terrain editor | 16 | 10 | 31 | 0 |
| 13. Dungeon editing | 4 | 1 | 20 | 0 |
| 14. Water and environment | 5 | 9 | 9 | 1 |
| 15. Monster, NPC, and SVMAP editor | 16 | 10 | 0 | 0 |
| 16. Effect and animation editor | 14 | 9 | 5 | 0 |
| 17. Advanced world-building features | 5 | 12 | 24 | 0 |
| 18. Advanced editor features | 7 | 9 | 8 | 0 |
| 19. Rendering and performance | 4 | 12 | 16 | 4 |
| 20. Undo, redo, and document history | 10 | 8 | 4 | 1 |
| 21. Quality assurance and regression testing | 9 | 9 | 8 | 1 |
| 23. Development rules | 6 | 7 | 0 | 4 |
| 24. First milestone | 14 | 2 | 0 | 1 |
| **All 664 rows** | **264** | **218** | **167** | **15** |

The list of placed things (section 10, and "a searchable object list" in section 24) is being built on its own
branch and is not counted here.

## 1. Product vision, and 22. Development phases

Section 1 names the product in fourteen lines and section 22 orders the work in seven phases. Both restate the
sections below, so they have no rows of their own:

| Section 1's line | Where its rows are |
|---|---|
| Real-time 3D world rendering; large-map performance | 19 |
| Professional object manipulation | 9 |
| Field and dungeon editing | 12, 13 |
| Terrain sculpting and texture painting | 12 |
| Water editing | 14 |
| Monster and NPC placement tools | 15 |
| Particle effect editing | 16 |
| Asset management | 4, 11 |
| Advanced undo and redo | 20 |
| Safe binary file saving | 6 |
| Visual debugging and validation | 18 |
| Procedural world-building tools | 17 |
| A professional English-language interface | 7 |
| Every visible tool performs a real operation; no decorative buttons | UNKNOWN: not every tool was run. None of the tools run so far was found to be for show |

## 2. Rust technology and architecture

| Requirement | State | Evidence |
|---|---|---|
| Rust as primary language | FOUND | Cargo workspace, edition 2024, all crates Rust. `Cargo.toml:2` |
| wgpu for GPU rendering | NOT FOUND | Uses Direct3D 11 via `windows` crate, plus three.js in the webview. `crates/studio-worldview/Cargo.toml:14` |
| winit native window | NOT FOUND | Uses Tauri 2 window plus DirectComposition view. `src-tauri/Cargo.toml:21` |
| egui with docking | NOT FOUND | UI is React 19; docked/saved layouts listed "not started". `ROADMAP.md:56` |
| glam maths | NOT FOUND | Searched glam; none. Own matrices/rays in worldview; three.js in UI. `crates/studio-worldview/src/view.rs:1` |
| rayon parallel CPU work | NOT FOUND | Searched rayon, thread::scope; no rayon dependency anywhere. `src-tauri/Cargo.toml:21` |
| serde and serde_json | FOUND | Both are dependencies, used for configs and protocol. `src-tauri/Cargo.toml:17` |
| DDS decode/encode libraries | PARTIAL | Own DXT/BC codec, not a library; `image` crate only for png/tga. `crates/studio-media/src/texture/codec.rs:16` |
| Tested binary reader/writer | FOUND | Own bounds-checked LE reader, with proptest in studio-base. `crates/studio-base/src/binary.rs:1` |
| BVH or spatial acceleration | PARTIAL | Per-placement sphere cull then box/triangles; linear, no tree. `crates/studio-worldview/src/pick.rs:1` |
| Prefer existing working components | FOUND | Roadmap says extend the editor, no second wgpu/egui editor. `ROADMAP.md:17` |
| Modular Cargo workspace | PARTIAL | 16 crates, but named differently from the list. `Cargo.toml:2` |
| crate editor_app | PARTIAL | Equivalent is the `data-studio` exe. `src-tauri/Cargo.toml:2` |
| crate editor_ui | PARTIAL | Equivalent is React, not a crate. `src/features/servermap/MapPage.tsx:1` |
| crate world_core | PARTIAL | Typed map in studio-worldfiles; edits in studio-art world_write. `crates/studio-worldfiles/src/world/scene.rs:1` |
| crate shaiya_formats | PARTIAL | Equivalent is studio-formats, studio-art, studio-media, studio-sah. `crates/studio-formats/src/registry.rs:1` |
| crate asset_manager | PARTIAL | Archive/folder access in studio-sah; no asset index crate. `crates/studio-sah/src/archive/client.rs:215` |
| crate renderer | PARTIAL | Equivalent is studio-worldview plus studio-view. `crates/studio-worldview/src/scene.rs:1` |
| crate terrain | PARTIAL | No crate; ground edits in studio-art and src-tauri. `crates/studio-art/src/legacy/world_write/ground.rs:1` |
| crate scene | PARTIAL | Typed world and placement lists in studio-worldfiles; worldview scene.rs. `crates/studio-worldfiles/src/world/scene/world.rs:203` |
| crate gizmos | PARTIAL | Handle code in the React page, not a crate. `src/features/servermap/useGizmo.ts:1` |
| crate selection | PARTIAL | Ray pick in worldview; box/row selection in UI. `crates/studio-worldview/src/pick.rs:1` |
| crate animation | PARTIAL | Clip, skin, anim code inside studio-art. `crates/studio-art/src/model/anim.rs:1` |
| crate effects | PARTIAL | Effect formats in studio-art; effect drawing in worldview. `crates/studio-worldview/src/effects.rs:1` |
| crate world_generator | NOT FOUND | Searched generator; roadmap says "generated worlds" not started. `ROADMAP.md:56` |
| crate history | PARTIAL | studio-world keeps saved copies and diffs; undo is in the tab/UI. `crates/studio-world/src/store.rs:1` |
| crate validation | PARTIAL | Checks in src-tauri and studio-world problems, no crate. `crates/studio-world/src/problems.rs:94` |
| crate diagnostics | PARTIAL | tracing logging in the exe only. `src-tauri/src/logging.rs:1` |
| Binary handling independent of renderer | FOUND | studio-art depends on no render crate. `crates/studio-art/Cargo.toml:8` |
| World document independent of UI | PARTIAL | Edits are Rust byte patches, but the edit list lives in the tab. `src-tauri/src/legacy/map_edit.rs:1` |
| Stable internal object identifiers | NOT FOUND | Searched stable id, uid, rowId; rows addressed by list + index. `src-tauri/src/legacy/map_held.rs:1` |
| Native Windows x64 desktop program | FOUND | Tauri exe; worldview/view crates are Windows-only. `src-tauri/Cargo.toml:1` |

## 3. Shaiya file format support

| Requirement | State | Evidence |
|---|---|---|
| .wld | FOUND | Reader and writer (byte patch). `crates/studio-art/src/legacy/world.rs:56`, `world_write.rs:422` |
| .dg | FOUND | Reader and writer (`Doc::write`). `crates/studio-art/src/legacy/dungeon_write.rs:221` |
| .smod | PARTIAL | Reader only, no writer found. `crates/studio-art/src/legacy/smod.rs:337` |
| .3do | FOUND | Reader and writer, writer reached from GLB import. `crates/studio-art/src/legacy/mesh_write.rs:163` |
| .3dc | FOUND | Reader and writer. `crates/studio-art/src/legacy/mesh_write.rs:121` |
| .ani | FOUND | Reader and writer. `crates/studio-art/src/legacy/ani_write.rs:28` |
| .mani | PARTIAL | Reader only (one 108-byte motion record); no writer. `crates/studio-art/src/legacy/world_extras.rs:50` |
| .vani | PARTIAL | Reader only, one frame shown. `crates/studio-art/src/legacy/vani.rs:24` |
| .eft | FOUND | Reader and writer (EFT/EF2/EF3). `crates/studio-art/src/legacy/effect_write.rs:90` |
| .wtr | PARTIAL | Reader only; roadmap gap 8. `crates/studio-art/src/legacy/world_extras.rs:21` |
| .svmap | FOUND | Reader and writer, floats kept by bits. `crates/studio-tables/src/world/svmap.rs:265` |
| .dds | FOUND | Reader and writer (DXT1/3/5 etc). `crates/studio-media/src/texture/legacy_write.rs:125` |
| .tga | FOUND | Reader and writer (kept in its own form). `crates/studio-media/src/texture/legacy_write.rs:57` |
| .sah | FOUND | Reader and writer. `crates/studio-sah/src/sah/write.rs:10` |
| .saf | FOUND | Reader; writer appends new files and saves with journal. `crates/studio-sah/src/sah/edit.rs:2` |
| .sdata | FOUND | Reader and writer per episode. `crates/studio-tables/src/sdata/file.rs:186` |
| Investigate formats for supplied client | FOUND | Readers cite game code addresses. `crates/studio-art/src/legacy/world.rs:147` |
| Layouts from files/public specs, none invented | FOUND | Addresses cited per field. `crates/studio-art/src/legacy/world.rs:345` |
| Explicit format profiles per episode | PARTIAL | Only an episode8 true/false rule, plus `ep6/ep8` start argument. `crates/studio-art/src/legacy/world.rs:136` |
| Prioritize extracted Data folders | PARTIAL | Folders and data.sah both open; no stated priority. `crates/studio-sah/src/archive/extracted.rs:121` |
| Read-only archive as extra source | FOUND | data.sah/data.saf opened read only; also data.spk. `src-tauri/src/commands/legacy_open.rs:1` |

## 4. Shaiya data directory

| Requirement | State | Evidence |
|---|---|---|
| User selects Data folder manually | FOUND | Opens a client or folder, remembered as a place. `src-tauri/src/commands/legacy_open.rs:1` |
| Build asset index from directories | PARTIAL | Entry list by path id; no category-based index. `crates/studio-worldview/src/scene.rs:166` |
| Discover directory variations | PARTIAL | Only tries path and `data\` prefix. `crates/studio-worldview/src/scene.rs:176` |
| Case-insensitive asset resolution | FOUND | Names folded to uppercase for lookup. `crates/studio-base/src/file_name.rs:7` |
| Resolve by category and expected path | PARTIAL | Fixed folders per list and `Terrain\detail\`; not general. `crates/studio-worldfiles/src/world/scene/world.rs:203` |
| Unrelated-folder texture never satisfies terrain | NOT FOUND | Opposite: falls back to the same file name anywhere in the client. `crates/studio-worldview/src/scene.rs:194` |
| Missing asset reports | PARTIAL | Models a map names but client lacks; textures only counted. `src-tauri/src/legacy/check_world.rs:59` |
| Duplicate filename detection | NOT FOUND | Searched duplicate, same name in check/tree/sah; none. `src-tauri/src/legacy/check.rs:1` |
| Asset dependency tracking | PARTIAL | Table rows to files only; map to assets not tracked. `crates/studio-art/src/legacy/uses.rs:1` |
| Asset thumbnails | FOUND | Model thumbnails cached by SHA-256; none for textures. `src/features/servermap/library/thumbs.ts:1` |
| Background indexing | NOT FOUND | Searched background, index, jobs.rs; none. `src-tauri/src/jobs.rs:1` |
| Automatic cache invalidation | PARTIAL | Index SHA rebasing, hash-keyed thumbnails; no asset-index cache. `src-tauri/src/legacy/changes.rs:7` |
| Progressive asset loading | PARTIAL | Models/textures read once on demand, misses counted. `crates/studio-worldview/src/scene.rs:406` |
| Multiple independent client profiles | FOUND | Each client is a place; world data kept per client. `src-tauri/src/commands/world_store.rs:3` |
| Incomplete Data folder never deletes assets/placements | FOUND | Missing files "skipped and counted, never fatal"; rows kept. `crates/studio-worldview/src/scene.rs:3` |

## 5. Verified WLD format knowledge

| Requirement | State | Evidence |
|---|---|---|
| Field signature 46 4C 44 00 | FOUND | Reader agrees (0x0044_4c46 = FLD\0). `crates/studio-art/src/legacy/world.rs:156` |
| Dungeon signature 44 55 4E 00 | FOUND | Reader agrees (0x004e_5544 = DUN\0). `crates/studio-art/src/legacy/world.rs:156` |
| Valid dungeon may have zero placements | FOUND | Counts of 0 read fine; no dedicated test seen. `crates/studio-art/src/legacy/world.rs:167` |
| Login2.wld 688 bytes, DUN_LOGIN_N.dg | PARTIAL | Run result recorded; no regression test in code. `TEST_RESULTS.md:23` |
| Detect signature before heuristics | PARTIAL | Type picked by extension first, signature checked inside reader. `crates/studio-art/src/legacy/world.rs:27` |
| Reject invalid layouts safely | FOUND | Refused with words, nothing changed. `crates/studio-art/src/legacy/world.rs:157` |
| GridSize = MapSize/2 + 1 | FOUND | Matches. `crates/studio-art/src/legacy/world.rs:264` |
| Heights little-endian u16 | FOUND | Matches. `crates/studio-art/src/legacy/world.rs:270` |
| HeightSampleCount = GridSize squared | FOUND | Matches. `crates/studio-art/src/legacy/world.rs:265` |
| HeightDataBytes = count * 2 | FOUND | Matches (heights then u8 materials). `crates/studio-art/src/legacy/world.rs:267` |
| WorldY = Raw * 0.02 - 200 | FOUND | Matches. `crates/studio-worldfiles/src/world/scene/world.rs:349` |
| Inverse with finite and u16 validation | PARTIAL | Rounds and clamps to u16; no finite check seen. `src-tauri/src/legacy/map_edit_ground.rs:249` |
| Raw 0/10000/15000 examples | FOUND | Follow from the formula; no example test read. `crates/studio-worldfiles/src/world/scene/world.rs:349` |
| X,Z horizontal; Y vertical | FOUND | Rows along +z, columns +x. `crates/studio-worldfiles/src/world/scene/world.rs:334` |
| GridSpacing = MapSize/(GridSize-1) | FOUND | Constant 2.0, which equals it. `crates/studio-worldfiles/src/world/scene/world.rs:342` |
| GridIndex = Z*GridSize + X | FOUND | Row-major, row along z. `crates/studio-worldfiles/src/world/scene/world.rs:334` |
| Header+terrain = 8 + heights + texture map | FOUND | 4 sig + 4 extent + 2n + n bytes. `crates/studio-art/src/legacy/world.rs:267` |
| Dungeon records right after signature | FOUND | Reads 256-byte layout name straight after. `crates/studio-art/src/legacy/world.rs:163` |
| Verify texture-grid encoding before write | PARTIAL | Read as one byte per sample, run on 421 maps; no standalone proof. `ROADMAP.md:24` |
| 38-item record order, as a whole | FOUND | Reader order matches, with exceptions in the rows below. `crates/studio-art/src/legacy/world.rs:146` |
| Item 1 header/terrain or signature | FOUND | Handled. `crates/studio-art/src/legacy/world.rs:154` |
| Item 2 terrain layers (fields) | FOUND | Handled, 1-255 layers. `crates/studio-art/src/legacy/world.rs:277` |
| Item 3 LayoutName | PARTIAL | Dungeon reads `layout`; field reads `water` after layers. `crates/studio-art/src/legacy/world.rs:306` |
| Items 4-17 asset/instance lists | FOUND | Seven lists: building, shape, tree, grass, two VAni, dungeon. `crates/studio-worldfiles/src/world/scene/world.rs:203` |
| Items 18-21 MANI, effect file, effects | FOUND | Handled. `crates/studio-art/src/legacy/world.rs:388` |
| Item 22 twelve bytes | PARTIAL | Passed over unread; Episode 8 has three lists instead. `crates/studio-art/src/legacy/world.rs:413` |
| Items 23-24 objects | FOUND | Handled; rows with a bad model index are skipped from view only. `crates/studio-art/src/legacy/world.rs:464` |
| Items 25-29 music/sound/zones | FOUND | Handled in the spec's order. `crates/studio-art/src/legacy/world.rs:484` |
| Item 30 MonsterRestrictedZones | PARTIAL | 28-byte records passed over, not decoded. `crates/studio-art/src/legacy/world.rs:421` |
| Item 31 PortalInstances | FOUND | Decoded. `crates/studio-art/src/legacy/world.rs:422` |
| Item 32 SpawnInstances | PARTIAL | Total + 36-byte groups passed over, not decoded. `crates/studio-art/src/legacy/world.rs:347` |
| Item 33 NamedAreaInstances | FOUND | Decoded; second 256 field skipped. `crates/studio-art/src/legacy/world.rs:529` |
| Item 34 NpcInstances | PARTIAL | NPCs decoded; patrol points passed over. `crates/studio-art/src/legacy/world.rs:557` |
| Items 35-37 sky/cloud names (fields only) | PARTIAL | Fields agree; dungeons also read them if bytes follow. `crates/studio-art/src/legacy/world.rs:444` |
| Item 38 footer and trailing data | PARTIAL | Colours and fog read; any extra trailing bytes refuse the whole map. `crates/studio-art/src/legacy/world.rs:453` |
| Lists have four-byte counts | FOUND | Matches; each held to a limit and bytes left. `crates/studio-art/src/legacy/smod.rs:28` |
| Names are 256-byte records | FOUND | Matches. `crates/studio-art/src/legacy/world.rs:230` |
| Layer: TextureFileName 256 bytes | FOUND | Matches. `crates/studio-art/src/legacy/world.rs:282` |
| Layer: LayerTileSize float32 | FOUND | Matches. `crates/studio-art/src/legacy/world.rs:284` |
| Layer: WalkSoundFileName 256 bytes | PARTIAL | Read as 256-byte "associated reference", named differently. `crates/studio-art/src/legacy/world.rs:290` |
| Determine missing details before writes | FOUND | Writes only files its reader accepts, and re-reads each result. `crates/studio-art/src/legacy/world_write.rs:217` |
| Validate counts, offsets, allocations | FOUND | Every count checked against bytes left. `crates/studio-art/src/legacy/smod.rs:28` |

## 6. Lossless binary serialization

| Requirement | State | Evidence |
|---|---|---|
| Lossless document model | PARTIAL | Edits patch the original bytes; no record-owning model. `crates/studio-art/src/legacy/world_write.rs:1` |
| Retain original complete file bytes | FOUND | Edited bytes kept; each saved copy kept by SHA. `crates/studio-world/src/store.rs:195` |
| Retain original record bytes | PARTIAL | Row byte SHA held per edit; no copy per record. `src-tauri/src/legacy/map_held.rs:1` |
| Retain original parsed field values | PARTIAL | Only a hash of the row, re-read from file each time. `src-tauri/src/legacy/map_held.rs:1` |
| Stable record identities | NOT FOUND | Rows addressed by list + index. `src-tauri/src/legacy/map_held.rs:1` |
| Retain unknown fields | FOUND | Unread spans stay as bytes. `crates/studio-art/src/legacy/world.rs:417` |
| Retain string padding | FOUND | Same name keeps its slot and bytes after the NUL. `crates/studio-art/src/legacy/world_write.rs:298` |
| Retain original encoding | FOUND | Names kept as raw bytes, not text. `crates/studio-art/src/legacy/world.rs:229` |
| Retain trailing bytes | PARTIAL | Map with trailing bytes is refused, not kept. `crates/studio-art/src/legacy/world.rs:453` |
| Retain record ordering | FOUND | Name lists keep order; new names go last. `crates/studio-art/src/legacy/world_write.rs:7` |
| Retain asset references | FOUND | Indices never move. `crates/studio-art/src/legacy/world_write.rs:6` |
| No-change save is byte-identical | FOUND | Unchanged copy returns false, nothing saved. `crates/studio-art/src/legacy/world_write.rs:223` |
| Numeric change edits only that field | FOUND | Writes only that field's bytes. `crates/studio-art/src/legacy/world_write.rs:312` |
| Insert/delete/reorder keeps unknown bytes | PARTIAL | Add after last and remove placement rows only; no reorder. `crates/studio-art/src/legacy/world_write.rs:567` |
| No padding restore by stale offsets | FOUND | Every edit walks the file's offsets afresh. `crates/studio-art/src/legacy/world_write.rs:422` |
| Track original bytes by record identity | PARTIAL | By row index and row SHA. `src-tauri/src/legacy/map_held.rs:1` |
| Fixed strings keep padding after NUL | FOUND | Same name leaves slot untouched. `crates/studio-art/src/legacy/world_write.rs:298` |
| Prove reconstruction before structural writes | PARTIAL | Headless in-memory trial exists; not a gate before writing. `src-tauri/src/cli/map_check.rs:1` |
| Unsafe layout opens read-only with reason | PARTIAL | Only one broken-spawn case opens; others refused whole. `crates/studio-art/src/legacy/world.rs:141` |
| Step 1 capture document revision | FOUND | SHA-256 of bytes compared with the edit's base. `src-tauri/src/legacy/map_edit.rs:516` |
| Step 2 serialize into staging file | FOUND | Both saves write `<file>.<random>.saving` beside the target (`written`), the change list's as `<n>.part`. `crates/studio-sah/src/archive/extract.rs` |
| Step 3 flush staging file | FOUND | `sync_all` before rename (`written`). `crates/studio-sah/src/archive/extract.rs` |
| Step 4 reopen via independent read path | FOUND | The temporary file is read from the disk, compared with the edited bytes and read by the studio's and the client's reader (`staged` in `write_checked`, `map_edit::reads`), before any backup is touched. `crates/studio-sah/src/archive/extract.rs` |
| Step 5 validate counts and asset refs | PARTIAL | Reader checks counts; missing models only a warning. `src-tauri/src/legacy/map_edit.rs:595` |
| Step 6 verify edited values vs intended | PARTIAL | Archive write checks edited files against caller's bytes only. `crates/studio-sah/src/sah/edit_verify.rs:1` |
| Step 7 verify untouched records/unknown bytes | PARTIAL | Other archive files hashed before/after; not records of the .wld. `crates/studio-sah/src/sah/edit_verify.rs:1` |
| Step 8 create/preserve original backup | FOUND | A map save keeps `.orig` once and `.bak` each time (`keep_backups`); "save the client" as before: old index kept as `.before-<time>`. `crates/studio-sah/src/archive/extract.rs` |
| Step 9 replace destination safely | FOUND | Rename-into-place, tried 5 times (`persist`, `retried`); index via `data.sah.new`. `crates/studio-sah/src/archive/extract.rs` |
| Step 10 reopen and verify published result | FOUND | A saved map is read again in its place and checked; one staged is read back through the list, which is written as it was again when that fails (`put`, `stage_held`, `changes::commit_read`). `src-tauri/src/legacy/map_edit.rs` |
| Step 11 update saved revision | FOUND | After a save into the list the tab reads the file anew and its edits begin on that reading (`afterSave`, then `load`); seen in the run: the next save's base was the staged copy's SHA-256. `src/features/legacy/LegacyMapEdit.tsx` |
| Keep .orig pristine backup | FOUND | `<file>.orig`, written only when none is there (`keep_backups`). For a .wld save only. `crates/studio-sah/src/archive/extract.rs` |
| Keep .bak of previous version | FOUND | `<file>.bak` for a .wld save (`keep_backups`), put back when the save fails; table files (incl. .svmap) as before. `crates/studio-sah/src/archive/extract.rs` |
| Separate crash-recovery data | PARTIAL | Change list survives restart; save journal; a map save keeps its edits while it runs and offers them after a stop. Edits not being saved are not kept. `src-tauri/src/legacy/map_edit_left.rs` |
| Visible changes summary | FOUND | Each save says row by row what changed. `crates/studio-world/src/store.rs:276` |
| Handle Windows locks, replace failures | FOUND | A rename or a read that fails is tried 5 times, 150 ms apart, then said in words (`retried`). `crates/studio-sah/src/archive/extract.rs` |
| Failed save keeps file and pending changes | FOUND | Save cuts back; refused save changes nothing, edits kept. `crates/studio-sah/src/sah/edit.rs:2` |
| Multi-file staging, rollback, recovery | FOUND | All-or-none folder write; save journal. `crates/studio-sah/src/archive/folder_write.rs:1` |
| No destructive repair on map open | FOUND | Reader only reads; a stopped save's journal is finished on open. `crates/studio-art/src/legacy/world.rs:4` |

## 7. Unreal-style professional user interface

Read again on 2026-12-18 after the workspace was built; what was run is in the table at the top of this paper.

| Requirement | State | Evidence |
|---|---|---|
| Dark graphite theme, restrained blue accents | FOUND | The workspace overrides the accent with blue. `src/styles/index.css` (`.workspace`) |
| Clean typography, clear hierarchy | UNKNOWN | Visual quality cannot be judged from code alone |
| Professional icons | FOUND | lucide-react icons. `src/features/servermap/MapToolbar.tsx` |
| High-DPI support | FOUND | Studio pixel ratio set; Game box sized in device pixels. `src/features/servermap/MapStage.tsx`; `src/features/gameview/gameView.ts:37` |
| Viewport must dominate the workspace | FOUND | The viewport is the middle of the workspace and never leaves its place. `src/features/workspace/Workspace.tsx` |
| Menu bar (File Edit View … Search) | FOUND | `src/features/workspace/MenuBar.tsx`; the map's menus in `src/features/servermap/workspaceMenus.ts` |
| Toolbar: Save Undo Redo, Select Move Rotate, Snap, View Modes | FOUND | `src/features/servermap/MapToolbar.tsx`, `tools/ToolRow.tsx` |
| Left World Outliner (search, layers, categories) | FOUND | The `outliner` panel of `src/features/servermap/MapPage.tsx` over `PlaceList.tsx` |
| Right Details/Inspector (Transform, Properties, Materials, References) | PARTIAL | `ClientCard.tsx`, `MapPanel.tsx`, `InspectSections.tsx`; a server row has References and no Materials |
| Bottom dock: Content Browser, Assets, Favorites, History, Output | FOUND | `PANELS` in `src/features/servermap/MapPage.tsx`; `library/PlacePanel.tsx`, `HistoryPanel.tsx` |
| Status bar: FPS, Objects, Triangles, Coordinates, Save Status | PARTIAL | `src/features/servermap/MapStatus.tsx`, `useStageStats.ts`; the Game picture reports no FPS or triangles |
| Dockable and resizable panels | FOUND | `Dock` in `src/features/workspace/Workspace.tsx`; the rules in `layout.ts` |
| Floating windows | PARTIAL | Inside the viewport only. `src/features/workspace/Floating.tsx` |
| Saved workspace layouts | FOUND | Kept in the browser store, saved by name. `src/features/workspace/layout.ts` |
| Reset layout | FOUND | Window menu. `src/features/workspace/Workspace.tsx` |
| Fullscreen viewport | FOUND | F11. `src/features/workspace/Workspace.tsx` |
| Multiple viewport configurations | PARTIAL | One, two or four views of the Studio picture; the others are look-only. `src/features/servermap/splitViews.ts`, `MapStage.tsx` |
| Context menus | PARTIAL | On the map. `src/features/workspace/ContextMenu.tsx`; none on outliner rows or assets |
| Command palette | FOUND | The command search of `src/features/workspace/MenuBar.tsx` (Ctrl+Shift+P) |
| Searchable settings | FOUND | `src/components/ui/SettingsPage.tsx`, `settingsSearch.ts` |
| Configurable keyboard shortcuts | FOUND | 27 commands of the 3D map. `src/lib/keyBindings.ts`, `src/features/servermap/MapKeysDialog.tsx`; the table editor's keys are fixed |
| Tooltips | FOUND | `title` tooltips on buttons and tools. `src/components/ui/primitives.tsx:107` |
| Recent projects | FOUND | Recent projects and places lists on the welcome page. `src/features/Welcome.tsx:40` |
| Asset favorites | FOUND | `src/features/workspace/favorites.ts`, `library/PlacePanel.tsx` |
| Progress indicators | FOUND | Jobs panel with "running" count. `src/components/Shell.tsx` |
| Clear error messages | PARTIAL | Refusals are written in words; no uniform error system checked. `src/features/legacy/move3d.ts` |
| Undo history panel | PARTIAL | Client steps by name; server steps counted only. `src/features/servermap/HistoryPanel.tsx`, `historySteps.ts` |
| Validation panel | FOUND | Docked list, checked again after edits, click goes to the row. `src/features/servermap/ProblemsDialog.tsx` |
| Output console | FOUND | The Output tab of the bottom dock, and the app-wide Output panel. `src/components/jobs/SessionPanel` |
| Avoid excess rounded cards, oversized controls, dashboards | UNKNOWN | Style judgement; not checkable by reading code |
| Serious professional desktop software | UNKNOWN | Subjective |

## 8. Camera and viewport

Read again on 2026-12-19 after the camera was built; what was run is in the table at the top of this paper.

| Requirement | State | Evidence |
|---|---|---|
| Perspective camera | FOUND | Studio. Game follows the Studio camera. `src/features/servermap/MapStage.tsx` |
| Orthographic camera | FOUND | `stage.eye`, an orthographic camera that follows the perspective pose. `src/features/servermap/MapStage.tsx`, `cameraViews.ts` |
| Top view | FOUND | `VIEW_TURNS` in `src/features/servermap/cameraViews.ts`; `setView` in `MapStage.tsx` |
| Bottom view | FOUND | Same |
| Front view | FOUND | Same |
| Back view | FOUND | Same |
| Left view | FOUND | Same |
| Right view | FOUND | Same |
| Four-viewport layout | PARTIAL | `src/features/servermap/splitViews.ts`; the views beside the edited one are look-only |
| Free-flight camera | FOUND | `src/features/gameview/flyCamera.ts` |
| Orbit camera | FOUND | `orbit` in `flyCamera.ts` and `MapStage.tsx`, started by `orbit(x)` in `MapPage.tsx` |
| Walk mode | FOUND | `setWalk` in `MapStage.tsx`; `WALK` and `feet` in `flyCamera.ts` |
| Camera bookmarks | FOUND | "Camera spots", kept for each map. `src/features/servermap/proof/SpotsPanel.tsx` |
| Camera speed adjustment | FOUND | `SPEED` in `cameraViews.ts`; the wheel in `flyCamera.ts` |
| Focus selected object | FOUND | F and double-click. `src/features/servermap/MapPage.tsx` (`lookAt`) |
| Frame selected group | FOUND | F with several chosen frames their bounds. `src/features/servermap/tools/useMapTools.ts` |
| Minimap navigation | PARTIAL | `src/features/servermap/overlays/Minimap.tsx`; no picture for a dungeon, not redrawn after a ground edit |
| Coordinate display | PARTIAL | The status bar's Coordinates. `src/features/servermap/MapStatus.tsx`; nothing for a dungeon |
| Distance measurement | PARTIAL | `src/features/servermap/measure/`; a dungeon has no floor to put a point on |
| Grid overlay | FOUND | `src/features/servermap/overlays/useGrid.ts`, `grid.ts` |
| Axis orientation widget | FOUND | `src/features/servermap/overlays/AxisWidget.tsx`, `axis.ts` |
| Ctrl: Right Mouse + WASD = Fly | FOUND | `src/features/gameview/flyCamera.ts` |
| Right Mouse + Q/E = Vertical | FOUND | E up, Q down; nothing while walking. `src/features/gameview/flyCamera.ts` |
| Mouse wheel = Zoom or camera speed | FOUND | Forward in perspective, zoom in orthographic, speed with the right button. `src/features/gameview/flyCamera.ts` |
| Middle Mouse = Pan | FOUND | `src/features/gameview/flyCamera.ts` |
| Alt + Left Mouse = Orbit | FOUND | `orbit(x)` in `src/features/servermap/MapPage.tsx` |
| F = Focus selection | FOUND | `src/features/servermap/MapPage.tsx` |
| Q = Selection mode | FOUND | `src/features/servermap/tools/useMapTools.ts` |
| W = Translate | FOUND | Same |
| E = Rotate | FOUND | Same |
| Ctrl+D = Duplicate | FOUND | `duplicate` in `src/features/servermap/tools/useMapTools.ts`; the copy is added after the last row. `crates/studio-tables/src/tables/session/rows_edit.rs` |
| Alt + Gizmo Drag = Duplicate and move | PARTIAL | `src/features/servermap/tools/altCopy.ts`, `copyAll` in `useMapTools.ts`, `useMove3D.ts`; not for rows the studio does not add, not in the 2D view |
| Delete = Delete selection | FOUND | `remove` in `src/features/servermap/tools/useMapTools.ts` |
| Ctrl+Z = Undo | FOUND | `onKey` in `src/features/servermap/MapPage.tsx` |
| Ctrl+Y = Redo | FOUND | Same |
| Ctrl+S = Save | FOUND | The tab's save, also from the map's File menu. `src/features/table/useSave.ts` |
| Ctrl+Shift+S = Save As | FOUND | With the keys on the map. `src/features/servermap/saveAs.ts`, `onKey` in `MapPage.tsx`; `legacy_map_target_free` in `src-tauri/src/legacy/map_edit.rs` |
| Escape = Cancel current operation | FOUND | `src/features/legacy/useMove3D.ts`, `src/features/servermap/tools/gestures.ts`, `measure/MeasureTool.tsx` |
| Resolve keyboard conflicts by interaction mode | FOUND | Keys go to the camera while a mouse button is held; Ctrl+Shift+S by where the keys are. `flyCamera.ts`, `MapPage.tsx` |
| Consistent matrices for render, picking, outlines, gizmos | FOUND | Every ray and handle uses `stage.eye`, the camera the view is drawn with; the turn ring has an orthographic camera of its own. `MapStage.tsx`, `useGizmo.ts`. The Game picture is perspective only |
| Orthographic object size independent of distance | FOUND | An orthographic camera; handles and blocks sized by `stage.pixel`. `MapStage.tsx`, `drawShapes.ts` |

## 9. Object manipulation and gizmos

| Requirement | State | Evidence |
|---|---|---|
| X, Y, Z handles | PARTIAL | Client place has a ground-plane grip and a height grip; no per-axis handles (ROADMAP gap 5). `src/features/legacy/useMove3D.ts:90` |
| XY, XZ, YZ plane handles | PARTIAL | Only the XZ ground move. `src/features/legacy/useMove3D.ts:92` |
| Free movement | PARTIAL | Free drag on the ground level only, not in 3D. `src/features/legacy/useMove3D.ts:92` |
| Surface-constrained movement | PARTIAL | End key drops a place to the floor; no drag along surfaces. `src/features/legacy/move3d.ts:138` |
| Local and world coordinates | NOT FOUND | Searched local/world switch; none (ROADMAP gap 5) |
| Grid snapping | PARTIAL | Ctrl snaps to whole steps; no grid size setting. `src/features/legacy/move3d.ts:102` |
| Numeric position input | FOUND | Typed x, y, z in the card; run on a field map, not yet on a dungeon. `src/features/servermap/ClientCard.tsx:76` |
| Relative position input | NOT FOUND | Typed values are absolute. `src/features/legacy/move3d.ts:116` |
| X, Y, Z rotation rings | PARTIAL | One ring, about the vertical (yaw). `src/features/legacy/useMove3D.ts:129` |
| Yaw, pitch, roll | PARTIAL | Yaw only. `src/features/legacy/move3d.ts:173` |
| Local and world rotation | NOT FOUND | No switch |
| Configurable rotation increments | NOT FOUND | Fixed constant. `src/features/legacy/move3d.ts:98` |
| 1/5/15/30/45/90-degree presets | PARTIAL | Only 15 degrees (Ctrl); `[`/`]` keys turn by fixed steps. `src/features/legacy/move3d.ts:98` |
| Quaternion-based interactive manipulation | NOT FOUND | Client turn is a sin/cos rotation of forward and up. `src/features/legacy/move3d.ts:173` |
| Accurate conversion to the WLD rotation representation | PARTIAL | A yaw turn rotates the forward and up vectors and writes them back as f32 cells; yaw only. `src/features/legacy/move3d.ts:82` |
| Preserve original basis unless rotation edited | FOUND | Only cells whose f32 changes are written. `src/features/legacy/move3d.ts:82` |
| Do not normalize or repair all placements automatically | FOUND | No repair/normalize code found; a turn keeps vector lengths and angle. `src/features/legacy/move3d.ts:5` |
| Explicit undoable repair action for invalid bases | NOT FOUND | Searched repair; a bad basis is only refused on save. `crates/studio-art/src/legacy/world_write.rs:321` |
| No scale property made from rotation vectors | FOUND | Size tool says models do not grow; turns keep lengths. `src/features/servermap/tools/ToolRow.tsx:29` |
| Persistent scaling only where format supports it | NOT FOUND | No scale feature exists (only box corner and ring sizing) |
| Separate scaled-copy workflow after confirmation | NOT FOUND | Searched scaled copy, rescale; none |
| Ctrl-click selection | FOUND | Toggles a thing, both halves (Studio). `src/features/servermap/tools/useMapTools.ts:513` |
| Shift selection | NOT FOUND | Shift only multiplies arrow steps |
| Rectangle selection by projected object bounds | PARTIAL | Box selects by projected centre point, not bounds. `src/features/servermap/tools/picked.ts:64` |
| Lasso selection | NOT FOUND | Searched lasso |
| Select similar objects | PARTIAL | "All like this": same list, or same model for placements. `src/features/servermap/tools/useMapTools.ts:412` |
| Select by asset name | PARTIAL | Only via a chosen thing's model, no typed name. `src/features/servermap/tools/picked.ts:86` |
| Select by object category | PARTIAL | Same kind via "All like this" only. `src/features/servermap/tools/picked.ts:86` |
| Select within radius | NOT FOUND | Searched radius (sound radius only) |
| Invert selection | NOT FOUND | Searched invert |
| Hide and isolate | PARTIAL | Whole kinds switch on/off; no hide/isolate of a selection. `src/features/servermap/MapPage.tsx:540` |
| Lock selection | NOT FOUND | `locked()` is a read-only table notice, not a selection lock. `src/features/servermap/MapPage.tsx:244` |
| Group transformation | PARTIAL | Many chosen move together as one step; no group turn or scale. `src/features/servermap/tools/useMapTools.ts:255` |
| Shared and individual pivots | NOT FOUND | Searched pivot |
| Custom pivot | NOT FOUND | Same |
| Align and distribute objects | NOT FOUND | Searched align, distribute |
| Snap to ground | FOUND | End key, one place, one edit. `src/features/legacy/useMove3D.ts:383` |
| Snap to surface normal | NOT FOUND | Only floor height, no normals |
| Accurate ray-to-mesh picking with spatial acceleration | PARTIAL | Game: sphere cull, box, triangle test, read-only pick. Studio: markers within 8 px, no mesh. `crates/studio-worldview/src/pick.rs:95` |
| A single mouse drag = one undo operation | FOUND | A drag keeps one edit (client place). `src/features/legacy/useMove3D.ts:290` |
| Escape restores state before the drag | FOUND | Escape ends the drag, writes nothing. `src/features/legacy/useMove3D.ts:311` |

## 10. World outliner and details panel

| Requirement | State | Evidence |
|---|---|---|
| Virtualized World Outliner, 100,000+ placements | PARTIAL | Virtualized row list per list in the Edit view, not an outliner. `src/features/legacy/LegacyMapEdit.tsx:138` |
| Organize by Buildings | PARTIAL | Placement list kind "building" has a kind switch, no outliner group. `src/features/world/mapModel.ts:410` |
| Organize by Shapes | PARTIAL | Kind "shape" switch only. `src/features/world/mapModel.ts:410` |
| Organize by Objects | PARTIAL | "objects" layer switch only. `src/features/servermap/clientKinds.ts:37` |
| Organize by Trees | PARTIAL | Kind "tree" switch only. `src/features/world/mapModel.ts:410` |
| Organize by Grass | PARTIAL | Kind "grass" switch, plus Grass switch. `src/features/servermap/MapPage.tsx:552` |
| Organize by Animated objects | PARTIAL | Kinds vaniType0/3 and "mani" (moving buildings) layer. `src/features/world/mapModel.ts:410` |
| Organize by Dungeon geometry | PARTIAL | Kind "dungeon" switch; dungeon panel lists pieces. `src/features/servermap/dungeon/DungeonPanel.tsx:1` |
| Organize by Effects | PARTIAL | "effects" layer switch. `src/features/servermap/clientKinds.ts:37` |
| Organize by NPCs | PARTIAL | Server NPC list and client "npcs" layer switch. `src/features/servermap/MapPage.tsx:540` |
| Organize by Monsters | PARTIAL | Server monster-area layer switch. `src/features/servermap/MapPage.tsx:543` |
| Organize by Portals | PARTIAL | Server and client portal switches. `src/features/servermap/MapPage.tsx:543` |
| Organize by Spawn zones | PARTIAL | Server respawn-area layer switch. `src/features/servermap/MapPanel.tsx:23` |
| Organize by Named areas | PARTIAL | Server named-area and client "boxes/labels" switches. `src/features/servermap/clientKinds.ts:37` |
| Organize by Sound zones | PARTIAL | Client "soundZones" switch. `src/features/servermap/clientKinds.ts:37` |
| Organize by Restricted zones | PARTIAL | Tactics zones layer marks restricted ones, separate document. `src/features/world/mapModel.ts:470` |
| Filtering | NOT FOUND | No outliner; only kind switches (ROADMAP gap 2). `ROADMAP.md:42` |
| Searching | NOT FOUND | Same; Edit view has no placement search |
| Grouping | NOT FOUND | No outliner groups |
| Visibility toggles | PARTIAL | Per-kind switches, not per-item. `src/features/servermap/MapPage.tsx:538` |
| Selection synchronization | PARTIAL | Click in 3D selects the row in the side panel; no outliner. `src/features/servermap/MapPage.tsx:313` |
| Double-click focusing | PARTIAL | Double-click in the 3D view looks at the shape, not in an outliner. `src/features/servermap/MapPage.tsx:349` |
| Details: Asset name | FOUND | Card's Name row, client places. `src/features/servermap/ClientCard.tsx:61` |
| Details: Asset path | PARTIAL | Only the list's folder shown, no full path. `src/features/world/mapModel.ts:808` |
| Details: Asset index | FOUND | "Name index" value. `src/features/world/mapModel.ts:808` |
| Details: Placement type | FOUND | Card's Kind and Row. `src/features/servermap/ClientCard.tsx:61` |
| Details: Position | FOUND | Typed x, y, z fields. `src/features/servermap/ClientCard.tsx:76` |
| Details: Rotation | PARTIAL | Forward, Up and Yaw shown; only yaw is typed. `src/features/world/mapModel.ts:757` |
| Details: Verified category-specific properties | PARTIAL | Read-only per-kind values shown; edited elsewhere. `src/features/world/mapModel.ts:767` |
| Details: Missing asset status | PARTIAL | Names outside the list flagged; missing sounds listed, no per-placement file check. `src/features/world/mapModel.ts:499` |
| Details: Referenced resources | PARTIAL | Asset lists on the .wld inspector's environment view, not in the card. `src/features/world/mapEnvironment.tsx:1` |
| Details: Multi-object editing | NOT FOUND | ROADMAP gap 3. `ROADMAP.md:44` |
| Details: Mixed values | NOT FOUND | Same |
| Details: Reset individual properties | NOT FOUND | Searched reset in card; only Escape to undo a typed value. `src/features/servermap/ClientCard.tsx:40` |
| No full rebuild of Outliner/Details on mouse movement | PARTIAL | Hover is frame-throttled but sets page state on each move. `src/features/servermap/MapPage.tsx:380` |
| Editor folders, labels, organization in an editor-only sidecar | PARTIAL | Notes, history and versions kept outside game files; no folders or labels. `src-tauri/src/commands/world_store.rs:1` |

## 11. Content browser

| Requirement | State | Evidence |
|---|---|---|
| Grid and list views | NOT FOUND | Only one list (`<ul>`) in the Place panel; searched "grid view", "list view", "viewMode". `src/features/servermap/library/PlacePanel.tsx:128` |
| Generated 3D thumbnails | PARTIAL | Models are drawn by three.js into small pictures, cached by hash. Only for models, no effects or audio. `src/features/servermap/library/thumbs.ts:1` |
| Search | FOUND | Word-by-word text search over a kind's items. `src/features/servermap/library/library.ts:100` |
| Category filters | PARTIAL | Kind dropdown, "On this map" and "In at least N maps" filters. No other category tree. `src/features/servermap/library/PlacePanel.tsx:103` |
| Folder navigation | PARTIAL | Each kind is fixed to one client folder; there is no folder tree to walk. `src/features/servermap/library/library.ts:31` |
| Favorites | NOT FOUND | Searched "favou?rite" under `src/features/servermap`. |
| Recently used assets | NOT FOUND | Searched "recent" under `src/features/servermap`. A "recent" list exists only for SAH key profiles (`src/features/legacy/SahProfiles.tsx:9`). |
| Asset preview viewport | NOT FOUND | Only the 72px list thumbnail; no larger preview viewport for an item. `src/features/servermap/library/thumbs.ts:21` |
| Animated model preview | NOT FOUND | Thumbnails are static stills. `src/features/servermap/library/thumbs.ts:1` |
| Texture preview | PARTIAL | Terrain slot textures are shown as small pictures, but not as a content-browser texture preview. `src/features/servermap/terrain/TerrainPanel.tsx:41` |
| Drag-and-drop placement | FOUND | An item is dragged into the 3D view, or chosen and then a click on the ground. `src/features/servermap/library/PlacePanel.tsx:152` |
| Ghost placement preview | NOT FOUND | usePlace has drag/over/drop handlers; searched "ghost" there and found nothing. `src/features/servermap/library/usePlace.ts:105` |
| Missing dependency reports | PARTIAL | Only on cross-map paste (a file or texture the destination client lacks); not a browser-wide report. `src/features/servermap/tools/crossMap.ts:99` |
| Find all references | PARTIAL | Only "on this map" and "in N maps" counts per file; there is no list of the referencing places. `src/features/servermap/library/library.ts:131` |
| Replace selected assets | NOT FOUND | Searched "replace asset" and "rename" for placements; no replace-by-asset command found. |
| Batch replacement | NOT FOUND | Same search as above. |
| Custom asset import | PARTIAL | `.glb` or `.obj` made into a client model, in the Stamps panel. `src/features/servermap/stamps/StampsPanel.tsx:4` |
| Asset usage statistics | PARTIAL | "In N maps" counts over the client's maps, used for sorting and filtering. `src/features/servermap/library/PlacePanel.tsx:113` |
| Persistent copy/paste between maps and restarts | PARTIAL | Copy and paste across maps works. The clip is a module variable, lost on restart. `src/features/servermap/tools/useMapTools.ts:84` |
| Retain names, relative positions, rotation bases, properties | FOUND | Rows are kept by file name with positions relative to the middle (`relative`/`landed`). `src/features/servermap/stamps/stampRows.ts:91` |
| Resolve destination asset table, create missing refs safely | PARTIAL | Names are checked against the destination client's files and the paste is refused or confirmed. Adds by name via the "add" op. Not read as a table lookup. `src/features/servermap/tools/crossMap.ts:99` |
| Never assume asset indices identical | FOUND | Rows carry file names, not indices; ops add by `name`. `src/features/servermap/stamps/stampRows.ts:169` |

Saved stamps (`src/features/servermap/stamps/useStamps.ts:1`) are a separate, stored copy feature. I did not verify whether they survive restarts; I read only the header comments.

## 12. Advanced terrain editor

| Requirement | State | Evidence |
|---|---|---|
| Raise | FOUND | `src/features/servermap/terrain/brush.ts:58` |
| Lower | FOUND | `src/features/servermap/terrain/brush.ts:67` |
| Smooth | FOUND | `src/features/servermap/terrain/brush.ts:66` |
| Flatten | FOUND | Brings ground to the height under the first click. `src/features/servermap/terrain/brush.ts:67` |
| Set exact height | NOT FOUND | Searched the terrain folder; flatten uses the clicked height, with no numeric input. `src/features/servermap/terrain/TerrainPanel.tsx:16` |
| Noise | NOT FOUND | Searched "noise" in `src/features/servermap/terrain`. |
| Erosion | NOT FOUND | Searched "erosion" in `src/features/servermap/terrain`. |
| Ramp | FOUND | Slope between two dragged points. `src/features/servermap/terrain/brush.ts:82` |
| Terrace | NOT FOUND | Searched "terrace". |
| Plateau | NOT FOUND | Searched "plateau". |
| Slope | PARTIAL | Only as the ramp tool; no separate slope tool. `src/features/servermap/terrain/brush.ts:82` |
| Sculpt along spline | PARTIAL | A road or river line lowers the ground along points. Not a sculpt brush along a spline. `src/lib/legacy/groundApi.ts:19` |
| Circular brush | FOUND | Radial cosine falloff. `src/features/servermap/terrain/brush.ts:29` |
| Square brush | NOT FOUND | Only the radial `Math.hypot` distance is used. `src/features/servermap/terrain/brush.ts:64` |
| Rectangular brush | NOT FOUND | Same. |
| Custom brush masks | NOT FOUND | Same. |
| Adjustable strength | FOUND | `src/features/servermap/terrain/TerrainPanel.tsx:103` |
| Adjustable radius | FOUND | "Size" slider, 2 to 128. `src/features/servermap/terrain/TerrainPanel.tsx:102` |
| Adjustable falloff | NOT FOUND | The falloff is a fixed cosine, with no control. `src/features/servermap/terrain/brush.ts:29` |
| Brush preview | FOUND | Brush ring drawn on the ground. `src/features/servermap/terrain/overlay.ts:56` |
| Terrain height sampling | FOUND | `heightAt` on the triangles (TS); `height_at` (Rust). `crates/studio-art/src/legacy/world_write/ground.rs:139` |
| Terrain measurement | NOT FOUND | Searched "measure" in the terrain folder and tools; the only hit is a comment in `ladders.ts`. |
| Undoable brush strokes | FOUND | Each stroke is one edit; the panel has an Undo button. `src/features/servermap/terrain/TerrainPanel.tsx:187` |
| Height from actual triangle surface | FOUND | The two-triangle split, chosen by `u+v<=1`. `crates/studio-art/src/legacy/world_write/ground.rs:139` |
| Recalculate normals, bounds, GPU buffers for changed regions only | PARTIAL | Only the changed box (plus one sample around it) has its positions and normals rewritten in the patch meshes. No bounds update seen. `src/features/servermap/terrain/live.ts:1` |
| Palette supports eight slots, 0 to 7 | NOT FOUND | The reader accepts up to 255 layers (`count(r,255,516)`); no 8-slot cap found in the reader, writer or panel. `crates/studio-art/src/legacy/world.rs:277` |
| WLD palette stores detail texture and tiling | FOUND | Read as a layer with texture, tile size and associated reference. `crates/studio-art/src/legacy/world.rs:282` |
| WLD texture grid identifies participating layers | PARTIAL | A per-sample u8 slot grid is read and written. Not related to layer participation. `crates/studio-art/src/legacy/world_write/ground.rs:112` |
| Even/even samples significant for patch selection | NOT FOUND | Searched "even" and "patch" selection in the ground code; nothing found. |
| External DDS coverage textures control blending via alpha | NOT FOUND | Searched "coverage", "_A", ".dds" in studio-art, the app source and the UI. ROADMAP gap 7 says the same. `ROADMAP.md:55` |
| Detail textures expected under Terrain/Detail | FOUND | Resolved as `Terrain\detail\<name>.dds`, and missing ones are reported. `src-tauri/src/commands/legacy_map_draw.rs:134` |
| Naming pattern `world/Field/<map>/<map>_<rowZ><colX>_A<slot>.dds` | NOT FOUND | Same search as above. |
| Verify tile mapping and orientation from supplied assets | NOT FOUND | Same search as above. |
| Support DXT3 and DXT5 coverage masks | NOT FOUND | No coverage code. DDS writing exists but is general, not for coverage. |
| Preserve RGB blocks, lightmaps, unrelated tiles, mips | NOT FOUND | Same. |
| Use each layer's actual tile size | PARTIAL | The tile size is read from each layer and used when drawing slot textures. No coverage use. `crates/studio-worldfiles/src/world/scene/world.rs:14` |
| Layer palette | FOUND | Slot buttons per layer. `src/features/servermap/terrain/TerrainPanel.tsx:119` |
| Layer thumbnails | FOUND | `SlotPicture`. `src/features/servermap/terrain/TerrainPanel.tsx:41` |
| Add layer | NOT FOUND | Searched add layer or slot in the terrain code and `layout.rs`; only existing slots can be chosen. `src/features/servermap/terrain/TerrainPanel.tsx:119` |
| Replace layer | NOT FOUND | Same search. |
| Remove layer with reference validation | NOT FOUND | Same search. |
| Paint layer | PARTIAL | Writes the WLD per-sample slot grid only, not the external DDS coverage textures. `src/features/servermap/terrain/brush.ts:98` |
| Erase coverage | NOT FOUND | No coverage code. The Scatter tool's Shift-erase works on scatter areas, not coverage. |
| Smooth coverage | NOT FOUND | Same. |
| Sample texture | PARTIAL | Shows the slot under the pointer. Does not sample a texture or coverage value. `src/features/servermap/terrain/TerrainPanel.tsx:128` |
| Brush opacity | NOT FOUND | Paint hides the strength slider, so painting has no opacity. `src/features/servermap/terrain/TerrainPanel.tsx:103` |
| Layer visibility | NOT FOUND | Searched the terrain panel; there is no per-layer switch. |
| Layer locking | NOT FOUND | Same. |
| Automatic slope-based painting | NOT FOUND | Searched "slope" in paint code; only the scatter rule's own area. |
| Automatic elevation-based painting | NOT FOUND | Same. |
| Terrain texture baking | NOT FOUND | Searched "bak" in the terrain folder. |
| Coverage visualization | NOT FOUND | No coverage code. |
| 60% brush gives alpha about 153/255 | NOT FOUND | No alpha painting. |
| Reopen files and verify result | PARTIAL | The writer re-reads the WLD result by the client's reader. Not coverage DDS. `crates/studio-art/src/legacy/world_write/ground.rs:3` |
| Missing coverage masks must not reduce eight-slot capacity | NOT FOUND | No coverage and no 8-slot logic. |
| Do not offer a ninth layer for the eight-slot client | PARTIAL | Layers can only be chosen, never added, so no ninth is offered. Not enforced by an 8 limit. `src/features/servermap/terrain/TerrainPanel.tsx:119` |
| Without templates, WLD index painting and explain limitation | PARTIAL | WLD index painting exists. The panel text says one texture a sample, with no coverage-limitation text. `src/features/servermap/terrain/TerrainPanel.tsx:128` |

## 13. Dungeon editing

| Requirement | State | Evidence |
|---|---|---|
| .dg loading (WLD references layout) | FOUND | The `.dg` is read by the client's `ParseDungeon` rule, and the WLD layout name is read. `crates/studio-art/src/legacy/dungeon.rs:1` |
| Implement actual dungeon geometry loading | FOUND | Meshes, textures and lightmaps are parsed. The Game view loads `World\Dungeon\<layout>`. `crates/studio-worldview/src/scene.rs:326` |
| Traverse dungeon node hierarchy | FOUND | Recursive octree node parse (depth limit 32). `crates/studio-art/src/legacy/dungeon.rs:38` |
| Load visible meshes and collision meshes | FOUND | Node objects and meshes plus an optional collision index list are parsed. `crates/studio-art/src/legacy/dungeon.rs:28` |
| Spatial acceleration structures for floor picking | NOT FOUND | Searched "bvh", "spatial", "floor". The studio ground `floor` for a dungeon is `() => null`. `src/features/servermap/legacyGround.ts:75` |
| Collision first, visible geometry as fallback | NOT FOUND | No floor query exists for dungeons. Collision is used only for the piece-edit logic. `crates/studio-art/src/legacy/dungeon_collision.rs:1` |
| Multilevel dungeon floors | NOT FOUND | Searched "floor", "level", "storey" in the dungeon code. |
| Staircases | NOT FOUND | A test fixture has a texture named "stairs.dds", and nothing else. |
| Bridges | NOT FOUND | Searched. |
| Ramps | NOT FOUND | Searched. |
| Platforms | NOT FOUND | Searched. |
| Balconies | NOT FOUND | Searched. |
| Underground rooms | NOT FOUND | Searched. |
| Floor-aware object placement | NOT FOUND | A dungeon has no floor function, so ground placement returns null. `src/features/servermap/legacyGround.ts:75` |
| Floor-aware camera navigation | NOT FOUND | Searched "floor" in the camera and game view code. |
| Dungeon minimap generation | NOT FOUND | Searched "minimap". |
| Vertical floor isolation | NOT FOUND | Searched "isolate". |
| Selected-floor visibility | NOT FOUND | Same. |
| Ceiling hiding | NOT FOUND | Searched "ceiling". |
| Collision visualization | NOT FOUND | Searched "collision" in worldview and the map views. |
| Walkable face test normal.y > 0 and normal.y² >= 0.25*len² | NOT FOUND | Searched "walkable", "0.25", "normal.y" in studio-art, the app and src. `walkable` exists only for server maps. `crates/studio-world/src/walls.rs:76` |
| Validate winding on the target format | NOT FOUND | Same search. |
| Distinguish floors above and below selection | NOT FOUND | No floor concept. |
| User chooses intended floor | NOT FOUND | No floor concept. |
| Placement edits preserve shared .dg geometry | PARTIAL | Placements are WLD rows, so the `.dg` is untouched. A separate dungeon builder does edit `.dg` pieces, saved into the change list. `src/features/servermap/dungeon/DungeonPanel.tsx:260` |

Note: the Dungeon builder (move, turn, copy and delete pieces, with collision follow-along) goes beyond this section's list. `crates/studio-art/src/legacy/dungeon_write.rs`

## 14. Water and environment

| Requirement | State | Evidence |
|---|---|---|
| Water surface visualization | PARTIAL | Flat plane at y 0, x/z -2048..3072. Studio view uses a plain color; the Game view uses frame textures. `src/features/servermap/clientScene.ts:89` |
| Supported water editing | NOT FOUND | A `.wtr` is read only (ROADMAP gap 8). `ROADMAP.md:57` |
| Field WLD references layout via LayoutName | PARTIAL | The WLD's water name is read and `.wtr` is loaded. The name is read from the WLD, not a field named "LayoutName". `crates/studio-art/src/legacy/world.rs:306` |
| Multiple maps may share one .wtr | UNKNOWN | No code handles sharing. Nothing found that checks shared references. |
| Texture tile size is LE float32 at start of data | FOUND | `tile` is the first `f32` read, with color, interval and count. `crates/studio-art/src/legacy/world_extras.rs:23` |
| Confirm the layout before editing | PARTIAL | The header is validated on read (finite tile, count limit). No edit exists. `crates/studio-art/src/legacy/world_extras.rs:24` |
| 1. Read and validate the referenced WTR | FOUND | Reader with validation. `crates/studio-art/src/legacy/world_extras.rs:21` |
| 2. Create uniquely named private copy | NOT FOUND | Searched "wtr" and "copy" in the writer; ROADMAP gap 8 says it is not made. `ROADMAP.md:57` |
| 3. Modify only the verified parameter | NOT FOUND | No `.wtr` writer found. |
| 4. Update that map's layout reference | NOT FOUND | No rename op for the water name found (sky names can be renamed). `src/features/servermap/atmosphere/atmosphere.ts:52` |
| 5. Save the map transactionally | PARTIAL | General WLD save goes through the change list, all or none. Not tied to water. `ROADMAP.md:16` |
| 6. Verify new reference after reopening | NOT FOUND | ROADMAP gap 9 says a saved `.wld` is not reopened as a whole. `ROADMAP.md:58` |
| 7. Preserve shared original | NOT FOUND | No water-copy flow. |
| 8. Roll back unpublished resources on failure | NOT FOUND | No water-copy flow. |
| Water height where verified | NOT FOUND | Water is fixed at y 0 in code. `src/features/servermap/clientScene.ts:89` |
| Water texture tiling | PARTIAL | `tile` is read and shown (read only). `src/features/world/mapEnvironment.tsx:505` |
| Water animation preview | PARTIAL | The Game view advances water frames on a clock. Not a control or an editor preview. `crates/studio-worldview/src/effects.rs:235` |
| Water visibility | NOT FOUND | Searched "water" in the servermap and gameview UI; no switch found. |
| Fog distance | FOUND | Fog start and end are editable numbers. `src/features/servermap/atmosphere/AtmospherePanel.tsx:143` |
| Fog color | PARTIAL | A WLD's colors are shown, not edited. EP8 `.env` fog colors are edited in the `.env` Edit view. `src/features/servermap/atmosphere/AtmospherePanel.tsx:165` |
| Sky texture | FOUND | Dome name is editable (a rename op). `src/features/servermap/atmosphere/AtmospherePanel.tsx:159` |
| Cloud textures | FOUND | Lower and upper cloud names are editable. `src/features/servermap/atmosphere/AtmospherePanel.tsx:157` |
| Environment preview | PARTIAL | A fog draw toggle in the Studio view; a time-of-day clock in the Game view (`view.rs`). No dedicated environment preview panel. `src/features/servermap/atmosphere/AtmospherePanel.tsx:149` |
| Separate editor-only preview controls from game-loadable settings | PARTIAL | The panel says which values are "shown, not edited" and the writer lists the values it writes. No separate editor-only control group. `crates/studio-art/src/legacy/world_write/atmosphere.rs:1` |

## 15. Monster, NPC, and SVMAP editor

| Requirement | State | Evidence |
|---|---|---|
| Monster spawn markers | PARTIAL | Server only: spawn areas drawn, monsters shown as dots at derived spots, not stored spawn records. `src/features/servermap/drawShapes.ts:176` |
| Monster model previews | PARTIAL | Models drawn from client tables, first frame of the clip only, not animated. `src/features/servermap/crowd.ts:24` |
| NPC markers | FOUND | Server NPC layer with pins and guard paths; client NPC layer too. `src/features/servermap/shapes.ts:49` |
| Optional NPC model previews | FOUND | Same crowd code draws NPC looks (`npc` flag). `src/features/servermap/crowd.ts:17` |
| Named areas | FOUND | Server `named_areas` layer and client named-box layers. `src/features/servermap/shapes.ts:48` |
| Portals | FOUND | Server and client portals drawn and moved as pairs. `src/features/servermap/tools/portals.ts` |
| Spawn zones | FOUND | Server monster and respawn areas drawn as boxes. `src/features/servermap/shapes.ts:47` |
| Restricted zones | PARTIAL | Only the `.zone` document draws a "restricted" tag, a 2D page feature, not the 3D page. `src/features/world/mapModel.ts:467` |
| Gameplay region overlays | PARTIAL | Wall overlay and heat/load sheets on the ground, not generic regions. `src/features/servermap/walls/overlay.ts` |
| Distinguish client WLD from server SVMAP | FOUND | Rows carry `half: "server"/"client"`; separate lists, `Half` enum. `src/features/servermap/commands/registry.ts:14` |
| Add monster spawn | FOUND | `newArea` adds a monster area over a ground box. `src/features/servermap/tools/serverRows.ts:79` |
| Move monster spawn | FOUND | `movedRows` moves rows by whole steps. `src/features/servermap/tools/serverRows.ts:32` |
| Duplicate monster spawn | FOUND | `copiedRows` copies rows after the last. `src/features/servermap/tools/serverRows.ts:39` |
| Delete monster spawn | FOUND | `removedRows` removes rows. `src/features/servermap/tools/serverRows.ts:56` |
| Edit verified spawn properties | FOUND | Server rows are a table document; every field edits and undoes (test). `crates/studio-tables/src/tables/server_map.rs:332`, `crates/studio-tables/src/tables/server_map/tests.rs:536` |
| Edit spawn boundaries | FOUND | `resize` command and Size tool (R) for server areas. `src/features/servermap/commands/catalog.json` |
| Visualize spawn areas | FOUND | Boxes drawn per list. `src/features/servermap/drawShapes.ts:160` |
| Multi-selection | FOUND | Ctrl+click, drawn box and select-all-like for server rows. `src/features/servermap/tools/useMapTools.ts:1` |
| Undo and redo | FOUND | Table session has undo and redo; page has Undo and Redo buttons. `src/features/servermap/MapPage.tsx:526` |
| Save and reopen | FOUND | Server write re-reads and compares; `.bak` backups kept. `crates/studio-tables/src/tables/server_map.rs:468` |
| Preserve unknown sections and unrelated data | PARTIAL | Untouched file is byte-identical and floats keep bits; the format has no unknown-section slot. `crates/studio-tables/src/tables/server_map/tests.rs:91` |
| Test new spawn records separately from existing | PARTIAL | A new-row test exists, plus "old error never blocks, new one does". `crates/studio-tables/src/world/svmap_check/tests.rs:263` |
| Truncated save candidate rejected | PARTIAL | Reader refuses every prefix, but this tests the reader, not a save candidate. `crates/studio-tables/src/world/svmap.rs:459` |
| Extended save candidate rejected | PARTIAL | Reader refuses a longer file ("left over"); same limit. `crates/studio-tables/src/world/svmap.rs:469` |
| Corrupted save candidate rejected | PARTIAL | Negative count and size 0 refused; the writer re-reads its output and compares. `crates/studio-tables/src/tables/server_map.rs:471` |
| Do not guess IDs/respawn fields/offsets | PARTIAL | Stored values are not converted, and unverified fields are locked. No spec check against a real server was found. `crates/studio-tables/src/tables/server_map/tests.rs:357` |

## 16. Effect and animation editor

| Requirement | State | Evidence |
|---|---|---|
| EFT file loading | FOUND | Reader and `effect_values` command load an `.eft`. `src/features/effectEdit/EffectEditor.tsx:50` |
| Effect browser | PARTIAL | Sequence picker inside one file, plus the map's sequences in the Place panel; no browser over the client's effect files. `src/features/EffectPlay.tsx:83` |
| Effect placement | FOUND | Library adds an effect row to a map at a ground point. `crates/studio-art/src/legacy/world_write/added.rs:31` |
| Effect replacement | PARTIAL | A placed effect's Sequence column is settable via `set`; no dedicated replace action. `crates/studio-art/src/legacy/world_write/layout.rs:124` |
| Effect deletion | NOT FOUND | Searched "effects" in `removedMany`. A map's effect rows are refused: "keep their count". `src/features/servermap/tools/clientRows.ts:68` |
| Individual emitter inspection | FOUND | Emitter form with field groups. `src/features/effectEdit/EmitterForm.tsx:34` |
| Particle preview | FOUND | Studio's own particle simulation, drawn in the player. `src/features/effectMath.ts:227` |
| Playback controls | FOUND | `ClipBar` has play, step and speed. `src/components/ClipBar.tsx:72` |
| Timeline scrubbing | FOUND | Time range slider in `ClipBar`. `src/components/ClipBar.tsx:71` |
| Texture inspection | PARTIAL | Textures listed, loaded and added in the editor and drawn on particles; no dedicated inspector found. `src/features/effectEdit/EffectEditor.tsx:30` |
| Color parameters | FOUND | Color and opacity keys table. `src/features/effectEdit/Keys.tsx:16` |
| Particle size | FOUND | Size keys table. `src/features/effectEdit/Keys.tsx:17` |
| Lifetime | FOUND | Life from/to fields. `src/features/effectEdit/fields.ts:34` |
| Spawn behavior | FOUND | Rate, emission time, spawn extents and velocity fields. `src/features/effectEdit/fields.ts:30` |
| Blend mode | FOUND | Source and destination blend selects. `src/features/effectEdit/fields.ts:40` |
| Effect parameter editing | FOUND | Edits saved via `effect_save` into the change list. `src/features/effectEdit/EffectEditor.tsx:5` |
| Preserve unknown EFT fields | PARTIAL | Untouched values keep their bits and `unknown44` is carried; unknowns are not shown. `crates/studio-art/src/effect/edit.rs:87` |
| Validate particle size vs game | PARTIAL | The 0.3 fallback is coded in both player and tool, but nothing verifies it against the target client. `src/features/effectMath.ts:228` |
| Verify 0.3 empty-size fallback for target | NOT FOUND | Searched "0.3" in the effect crate and for a verification note. Only the hard-coded value exists. `crates/studio-worldview/src/effects.rs:445` |
| Skeletal animation preview | FOUND | `.ANI` clip viewer with the clip bar. `src/features/legacy/LegacyClip.tsx:1` |
| Vertex animation preview | FOUND | `.VANI` ("morph") mesh viewer. `src/features/legacy/meshNames.ts:8` |
| Rotating objects preview | PARTIAL | MANI motion (swing/orbit/spin) is read and listed as a doc; nothing found that plays it. `src/features/world/mapModel.ts:149` |
| Windmills preview | NOT FOUND | Searched windmill, waterwheel, mani in render code. Only MANI data fields, no playback. |
| Waterwheels preview | NOT FOUND | Same search as windmills. |
| Flags preview | NOT FOUND | Searched flag and cloth animation; only unrelated "flag" boolean fields. |
| Animated water preview | PARTIAL | Static water plane in the world view; `.wtr` is read-only. `src/features/world/map3d.tsx:90` |
| Monster/NPC idle animations | PARTIAL | First frame of the first clip, not played. `src/features/servermap/crowd.ts:27` |
| Distinguish approximate from verified | PARTIAL | Player carries a note: "the studio's own picture... the game may show it otherwise". `src/features/EffectPlay.tsx:98` |

## 17. Advanced world-building features

| Requirement | State | Evidence |
|---|---|---|
| Foliage: paint trees and grass groups | PARTIAL | Scatter tool paints an area, then Fill places one model by rule. `src/features/servermap/terrain/TerrainPanel.tsx:24` |
| Weighted asset selection | NOT FOUND | Searched weight in terrain. A rule takes one model file. `src/features/servermap/terrain/TerrainPanel.tsx:162` |
| Density controls | FOUND | Density slider (places per 100x100). `src/features/servermap/terrain/TerrainPanel.tsx:165` |
| Random rotation | FOUND | Each place gets a random turn. `src/features/servermap/terrain/scatter.ts:59` |
| Minimum spacing | FOUND | Spacing slider and a grid check. `src/features/servermap/terrain/scatter.ts:52` |
| Slope restrictions | NOT FOUND | Searched slope in scatter and panel; none. |
| Height restrictions | NOT FOUND | Searched height limits in scatter; none. |
| Erase brush | PARTIAL | Shift-drag erases the rule's painted area; no brush for erasing placed foliage. `src/features/servermap/terrain/TerrainPanel.tsx:24` |
| Deterministic random seeds | PARTIAL | Seeded mulberry32 gives repeatable places, but the seed is random per Fill with no seed control. `src/features/servermap/terrain/useTerrain.ts:152` |
| Collision-aware placement | NOT FOUND | Searched collision in scatter and terrain; none. |
| Spline: roads | PARTIAL | Polyline "line" carved into ground, width, depth, slot; no spline curve, no road placements. `src/lib/legacy/groundApi.ts:19` |
| Spline: paths | PARTIAL | Same line tool; no separate path type. `src/lib/legacy/groundApi.ts:19` |
| Spline: fences | NOT FOUND | Searched fence. Only a drawing height constant (`FENCE`) and server-wall painting. |
| Spline: walls | PARTIAL | Server walls painted by brush (walkability), not wall models along a line. `src/features/servermap/walls/WallsTools.tsx:1` |
| Spline: bridges | NOT FOUND | Searched bridge; none. |
| Spline: rivers | PARTIAL | Same line tool with negative depth; no spline curve or water mesh. `src/features/servermap/terrain/TerrainPanel.tsx:23` |
| Spline: repeating decorations | NOT FOUND | Lines make only ground; no placements along a line. |
| Spline: terrain alignment | PARTIAL | `follow` flag on lines and ramp tool; for lines it is a ground edit. `src/lib/legacy/groundApi.ts:19` |
| Bake spline results into placements and terrain | PARTIAL | Terrain baked via ground ops; no placements baked from splines. `src/lib/legacy/groundApi.ts:19` |
| Prefab: save groups of placements as assets | FOUND | Stamps panel saves chosen rows of both halves as a reusable stamp. `crates/studio-world/src/stamps.rs:1` |
| Prefab examples (villages...marketplaces) | NOT FOUND | No shipped or categorised prefabs; stamps are user-made only. |
| Prefab: preserve relative positions and rotations | FOUND | Rows relative to the middle, quarter turns on put-down. `src/features/servermap/stamps/stampRows.ts:1` |
| Prefab: preserve asset dependencies | PARTIAL | Stamp rows name model files; no dependency list or check was found. `src/features/servermap/stamps/stampRows.ts:1` |
| Generator: forests | NOT FOUND | Searched procedural, generator, forest, biome across src, src-tauri and crates. Scatter is a manual rule. |
| Generator: mountains | NOT FOUND | Same search. |
| Generator: valleys | NOT FOUND | Same search. |
| Generator: islands | NOT FOUND | Same search. |
| Generator: villages | NOT FOUND | Same search. |
| Generator: cities | NOT FOUND | Same search. |
| Generator: roads | NOT FOUND | Same search. Roads are drawn by hand. |
| Generator: rivers | NOT FOUND | Same search. |
| Generator: PvP arenas | NOT FOUND | Same search. |
| Generator: monster camps | NOT FOUND | Same search. |
| Generator: dungeon decoration | NOT FOUND | Same search. The Dungeon panel is manual piece editing. |
| Generator uses real assets of the client | NOT FOUND | No generator. Scatter's model list is the client's folder, manual. |
| Generator preview before applying | NOT FOUND | No generator. The Proposals panel previews proposed commands from an outside tool, not a generator. `src/features/servermap/commands/ProposalsPanel.tsx` |
| Repeatable seeds | PARTIAL | Scatter only, seeded but with no seed control. `src/features/servermap/terrain/scatter.ts:18` |
| Placement constraints | NOT FOUND | Scatter has only spacing. |
| Terrain suitability | NOT FOUND | No slope or height rule anywhere. |
| Path clearance | NOT FOUND | No such code. |
| Undoable generation | PARTIAL | Scatter fills are undoable edits; no generator exists. `src/features/servermap/terrain/TerrainPanel.tsx:171` |

## 18. Advanced editor features

| Requirement | State | Evidence |
|---|---|---|
| Before and after comparison | FOUND | Diff panel compares a saved copy to the map now, drawn on the map. `src/features/servermap/proof/DiffPanel.tsx:1` |
| Map differences between two WLD versions | FOUND | Diff between two saved copies, or a copy and now; both halves. `crates/studio-world/src/moved.rs:1` |
| Highlight added and removed objects | FOUND | Colours per change kind (moved/appeared/went away/changed). `src/features/servermap/proof/diffDraw.ts` |
| Search and replace across placements | PARTIAL | `Find.tsx` is app-wide Ctrl+K navigation, not search-and-replace. A `set` command and the Edit view's rows exist. `src/features/Find.tsx:1` |
| Asset dependency graph | NOT FOUND | Searched dependency graph; `LinkCheck.tsx` lists missing ids and files for tables only. |
| Non-destructive editor layers | PARTIAL | Layer visibility switches only; no editor-only layers. The roadmap says "Not started". `ROADMAP.md:61` |
| Editor-only object collections | NOT FOUND | Roadmap lists editor-only layers as not started. `ROADMAP.md:61` |
| Persistent bookmarks | FOUND | Camera spots kept in `spots.json`; "Keep this view" adds one. `crates/studio-world/src/spots.rs:1` |
| Map snapshots | FOUND | Each save keeps a copy of each changed half (Versions, History). `crates/studio-world/src/lib.rs:1` |
| Recovery after crashes | PARTIAL | Dungeon builder keeps edits on disk until Save/Discard; no general map crash recovery found. `src/features/servermap/dungeon/DungeonPanel.tsx:6` |
| Automatic backup management | PARTIAL | Saves keep `.bak` files and pruned copies (`sweep`); backups of an open table are managed in `table_backups.rs`. `src-tauri/src/commands/table_backups.rs:1` |
| Bulk editing | PARTIAL | Many rows move, copy and delete together; no shared fields for many places (Roadmap gap 3). `ROADMAP.md:50` |
| Validation with clickable problem locations | FOUND | Problems list; a click goes to the row on the map. `src/features/servermap/ProblemsDialog.tsx:43` |
| Duplicate placement detection | PARTIAL | `doubled` covers client portals and NPCs only, not model placements. `crates/studio-world/src/problems.rs:53` |
| Floating object detection | NOT FOUND | Searched floating, off-ground in problems; none. |
| Underground object detection | NOT FOUND | Same search; none. |
| Invalid rotation detection | NOT FOUND | Rules listed: area, npc, off-map, pair, portal; none for rotation. |
| Asset reference repair with preview | NOT FOUND | Searched repair; none for map assets. A `respell` module exists in the art crate but was not read as a map tool. |
| Collision visualization | PARTIAL | Server walls overlay and reach check drawn; dungeon collision code exists in the art crate, no collision view found. `src/features/servermap/walls/overlay.ts` |
| Terrain slope visualization | NOT FOUND | Searched slope in servermap and world; only the ramp tool and normals. |
| Heatmap of object density | PARTIAL | Load overlay counts monsters, placed models or effects per cell. `src/features/servermap/proof/LoadPanel.tsx:1` |
| Performance heatmap | NOT FOUND | Load counts objects; no frame or draw cost. Roadmap gap 10 says no frame time. `ROADMAP.md:60` |
| First-person walkthrough preview | PARTIAL | Fly camera (WASD) with a low-height mode; no walking on the ground. `src/features/gameview/flyCamera.ts:1` |
| Editor-only metadata outside game files | FOUND | History, notes, spots and walked marks live in the studio's own folder. `crates/studio-world/src/lib.rs:1` |

## 19. Rendering and performance

| Requirement | State | Evidence |
|---|---|---|
| Design for 100,000 placements | PARTIAL | Largest real map 66,201 places was read (`TEST_RESULTS.md:20`); no 100k render test. `ROADMAP.md:62` lists counts beyond 100,000 as not started. |
| GPU instancing | FOUND | Both: Studio `src/features/servermap/clientScene.ts:206`, Game `crates/studio-worldview/src/win.rs:671`. |
| Frustum culling | PARTIAL | Studio only: three.js default per-mesh culling with a bounding sphere. Game: none found. `src/features/servermap/clientScene.ts:209` |
| Spatial partitioning | NOT FOUND | Searched quadtree, spatial, grid_cell; only terrain patches exist. |
| BVH-based picking | PARTIAL | Game: sphere cull, nearest-first, then linear triangle test, no BVH. Studio picks by box. `crates/studio-worldview/src/pick.rs:90` |
| Terrain chunking | FOUND | Studio only: ground drawn in patches. Game draws one terrain buffer split by texture. `src/features/servermap/legacyGround.ts:89` |
| Distance-based visibility | PARTIAL | Studio: monsters and NPCs drawn only within a reach (`crowd.ts:105`). Game: grass fades out by distance (`win.rs:655`). Not for placements generally. |
| Level of detail | NOT FOUND | Searched LOD, level.of.detail; only a D3D sampler `MaxLOD` (`win.rs:857`). |
| Texture caching | FOUND | Both: Game `crates/studio-worldview/src/scene.rs:259`; Studio `src/features/servermap/clientScene.ts:122`. |
| Mesh caching | FOUND | Both: Game `crates/studio-worldview/src/scene.rs:261`; Studio opens each model file once (`clientScene.ts:197`). |
| Background asset decoding | PARTIAL | Studio: async loads 4 at a time via Rust commands (`crowd.ts:15`). Game: `scene::load` seen as one call, not confirmed background. |
| Progressive world loading | PARTIAL | Studio: ground first, models after with a done/total callback (`clientScene.ts:193`). Game: no streaming found. |
| GPU upload budgeting | PARTIAL | Only effects are budgeted, by corners. `crates/studio-worldview/src/effects.rs:281` |
| Dirty-region updates | PARTIAL | Studio comment says terrain tools redraw in place; `live.ts` not read. `src/features/servermap/legacyGround.ts:27` |
| Efficient draw-call batching | PARTIAL | Instanced per model and mesh, but state is set per mesh; no merging. `crates/studio-worldview/src/win.rs:655` |
| Memory-conscious resource eviction | PARTIAL | Only frees the whole scene on close; no budgeted eviction. `src/features/servermap/clientScene.ts:23` |
| Virtualized object lists | PARTIAL | `@tanstack/react-virtual` is used for tables, not a placement list (`ROADMAP.md:48`). `package.json:25` |
| Render terrain early, assets stream in | PARTIAL | Studio: ground drawn before models load behind it. Game: not found. `src/features/servermap/legacyGround.ts:2` |
| No full-world rebuild when one object moves | UNKNOWN | Not traced either picture's redraw on a single move. |
| No inspector rebuild during a drag | UNKNOWN | Not traced; Escape ends a drag (`src/features/legacy/useMove3D.ts:311`). |
| No per-frame temp collections | UNKNOWN | Not audited; not determinable by reading within effort. |
| Counter: FPS | NOT FOUND | Searched fps, FPS, frame time in worldview, gameview, `MapStage.tsx`. `ROADMAP.md:60` agrees. |
| Counter: CPU frame time | NOT FOUND | Same search; `effects.rs:192` `frame_time` is effect animation, not a counter. |
| Counter: GPU frame time | NOT FOUND | Same search. |
| Counter: Draw calls | NOT FOUND | Searched draw_calls, drawCalls, renderer.info. |
| Counter: Visible instances | NOT FOUND | Same search. |
| Counter: Total instances | NOT FOUND | Same search. |
| Counter: Triangles | NOT FOUND | Searched triangles; hits are pick and effect data only. |
| Counter: Loaded textures | NOT FOUND | Same search; the placement-model loading progress `on(done,total)` counts model files only. |
| Counter: Texture memory | NOT FOUND | Same search. |
| Counter: Mesh memory | NOT FOUND | Same search. |
| Counter: Pending asset requests | NOT FOUND | Same search; model-file progress only. |
| Counter: Picking time | NOT FOUND | A real Game test prints time per pick but there is no on-screen counter. `crates/studio-worldview/src/tests.rs:1185` |
| Counter: Terrain update time | NOT FOUND | Same search. |
| Target 60 FPS | UNKNOWN | No measurement or frame cap found. |
| Measure and report real performance | NOT FOUND | `TEST_RESULTS.md` has load timings only ("2 to 3 seconds", line 20), no render figures. |

## 20. Undo, redo, and document history

Two mechanisms exist. The server `.svmap`/table half uses a Rust session with undo and redo (`crates/studio-tables/src/tables/session.rs`). The client `.wld` half keeps a draft list of edits, and Undo drops the last one (`src/lib/legacy/mapEditApi.ts:112`). Undo on a client edit has no matching redo. The Redo button at `src/features/servermap/MapPage.tsx:529` steps both halves together, tied to the server table's own redo.

| Requirement | State | Evidence |
|---|---|---|
| Command-based editing system | FOUND | Named commands list; client edits are `MapOp`s. `src/lib/legacy/mapEditApi.ts:11` |
| Every operation undoable and redoable | PARTIAL | Undo for both halves; client-only draft has no redo. `src/features/servermap/MapPage.tsx:526` |
| Transform commands | FOUND | `set` op with `also` (a move or turn is one edit). `src/lib/legacy/mapEditApi.ts:13` |
| Placement creation | FOUND | `add` op. `src/lib/legacy/mapEditApi.ts:16` |
| Placement deletion | FOUND | `removeRow` op. `src/lib/legacy/mapEditApi.ts:21` |
| Asset replacement | PARTIAL | `rename` op changes a name-list entry (file name); no model swap command. `src/lib/legacy/mapEditApi.ts:14` |
| Terrain strokes | FOUND | `ground` op. `src/lib/legacy/groundApi.ts:15` |
| Texture painting | PARTIAL | `paint` op writes the slot of each sample, not coverage textures. `src/lib/legacy/groundApi.ts:17` |
| Layer changes | NOT FOUND | Searched layer ops; terrain layer add or replace not written (`ROADMAP.md:55`); editor layers not started (line 62). |
| Spawn changes | PARTIAL | Generic `set`/`add` on respawn and monster-area lists, no dedicated kind. `src/features/servermap/commands/catalog.json` |
| Rotation repairs | NOT FOUND | Searched repair, normalise, fix_rotation in servermap, move3d, map_edit, world_write. |
| Water changes | NOT FOUND | `.wtr` is read only (`ROADMAP.md:57`); no water write function. |
| Batch operations | FOUND | Many-row gesture joined into one undo step. `src/features/servermap/tools/clientRows.ts:1` |
| At least 200 undo steps | PARTIAL | Server session `MAX_UNDO` is 500; client draft has no cap. `crates/studio-tables/src/tables/session.rs:414` |
| Configurable memory budgets | NOT FOUND | Fixed constant only; searched budget, MAX_UNDO. |
| Grouped commands | FOUND | `joined` marks edits that Undo takes together. `src/lib/legacy/mapEditApi.ts:107` |
| Named history entries | PARTIAL | Per-save history list with take back; undo steps are not named. `src/features/servermap/HistoryDialog.tsx:1` |
| Saved-state tracking | FOUND | Server `Saved` struct; client "edits that are not saved" mark. `crates/studio-tables/src/tables/session.rs:394` |
| Canceling active edits | FOUND | Escape ends a drag and cancels a terrain stroke. `src/features/servermap/terrain/useTerrain.ts:297` |
| Undo after saving | PARTIAL | Server side keeps `since` edits past the saved state. Client draft after save was not traced. `crates/studio-tables/src/tables/session.rs:398` |
| Redo after saving | UNKNOWN | Server redo exists; behaviour after save not traced, no redo on the client draft. |
| Recovery of multi-file edits | PARTIAL | Both-halves failure leaves both unchanged (test); History "take back" per save. `src-tauri/src/legacy/pairs_tests.rs:246` |
| Undo and save restores original bytes | FOUND | Real test: place moved or file added then taken out gives the same bytes. `crates/studio-art/src/legacy/world_write/real_tests.rs:7` |

## 21. Quality assurance and regression testing

Only `--map-commands`, `--map-read` and `--map-check` exist (`src-tauri/src/cli.rs:13`). No `world-editor` binary exists and no command shares those names.

| Requirement | State | Evidence |
|---|---|---|
| Headless diagnostic tool alongside the editor | PARTIAL | Same exe's flags, JSON output, no separate tool. `src-tauri/src/cli.rs:13` |
| `--inspect <map.wld>` | FOUND | Run 2026-12-18 on one map and on a client: what each map holds, as JSON. A start of `data-studio.exe`, not of a `world-editor`. `STARTS` in `src-tauri/src/cli/map_check.rs` |
| `--validate <map.wld>` | FOUND | Run: exit 0 on a map that reads, 1 on a cut file, with the reader's words. The same reading as `--inspect`. `src-tauri/src/cli/map_check.rs` |
| `--roundtrip <map.wld>` | FOUND | Run: the map saved unchanged to a scratch file, read again by the client's reader, byte for byte the file. `src-tauri/src/cli/map_check.rs` |
| `--test-all <DataFolder>` | PARTIAL | Run: `--map-check` under this name, every `.wld` of a client or folder; maps only, no other file kind. `src-tauri/src/cli/map_check.rs` |
| `--test-structural <DataFolder>` | FOUND | Run: 400 buildings added, saved, read again, taken out, saved, byte for byte the file; each map. `src-tauri/src/cli/map_check.rs` |
| `--test-gizmos` | NOT FOUND | No such command; gizmo tests exist only as UI tests (`tests/ui/legacyMove3D.test.ts:174`). |
| `--test-terrain <map.wld>` | NOT FOUND | No such command; real test exists only under cargo (`crates/studio-art/src/legacy/world_write/ground_real_tests.rs:110`). |
| `--test-dungeon <map.wld>` | PARTIAL | `--map-check` tells field from dungeon; no dedicated command. `src-tauri/src/cli/map_check.rs:96` |
| `--test-svmap <map.svmap>` | NOT FOUND | `--map-read` reads an `.svmap`; no test command. |
| `--test-effects <EffectFolder>` | NOT FOUND | Searched cli for effect checks. |
| `--benchmark <map.wld>` | NOT FOUND | No timing command. |
| `--screenshot <map.wld> <png>` | NOT FOUND | Game view process has a `save` png op (`crates/studio-worldview/src/protocol.rs:442`), not on the command line; `ROADMAP.md:62` says no screenshot start for Studio. |
| Nonzero exit code on assertion failure | FOUND | Exit 1 for a refused map or failed trial, 2 for a wrong start. `src-tauri/src/cli/map_check.rs:4` |
| Round-trip tests apart from intentional repairs | UNKNOWN | No repair feature found, so nothing to separate. |
| Scratch copies for mutation tests | FOUND | In-memory copies only, nothing written. `src-tauri/src/cli/map_check.rs:4` |
| A. No-edit save, every WLD, exact bytes | FOUND | Real, 4 clients, byte for byte. `crates/studio-art/src/legacy/world_write/real_tests.rs:267` |
| B. Insert 400 buildings, reopen, remove, same bytes | FOUND | Real files, in memory, not saved to disk. `src-tauri/src/cli/map_check.rs:20` |
| C. Move, rotate, tilt, duplicate, delete, undo, redo, reopen | PARTIAL | Move, turn and undo covered by synthetic UI tests; real test moves one place; no tilt, redo or duplicate test seen. `tests/ui/legacyMove3D.test.ts:81` |
| D. Dungeon detection: Login2.wld, multilevel dungeon | PARTIAL | Login2 appears in a manual `--map-check` run (`TEST_RESULTS.md:23`); synthetic dungeon unit test; multilevel not found. `crates/studio-art/src/legacy/world/tests.rs:282` |
| E. Terrain: layer, sculpt, paint, save, undo, bytes | PARTIAL | Real: heights out and in byte for byte; no add or replace layer. `crates/studio-art/src/legacy/world_write/ground_real_tests.rs:110` |
| F. Water: shared resource, other maps unchanged | NOT FOUND | Water is read only; searched water, wtr write tests. |
| G. SVMAP: add, move, save, reopen, undo, reject damaged | PARTIAL | Synthetic: untouched bytes, add, remove, undo, out-of-range refused; no damaged-file test found. `crates/studio-tables/src/tables/server_map/tests.rs:91` |
| H. File safety: locked, failed replace, interrupted | PARTIAL | Synthetic: failure on first or second of two files leaves both; locked-file simulation not found. `src-tauri/src/legacy/pairs_tests.rs:246` |
| I. Rendering: ortho, perspective, bounds, gizmo, picking | PARTIAL | Pointer-ray and handle tests are synthetic TS; one real Game pick test; no orthographic anywhere. `tests/ui/legacyMove3D.test.ts:174` |
| J. Benchmark at 10k, 50k, 100k placements | NOT FOUND | No benchmark; the 66,201-place map was only read (`TEST_RESULTS.md:20`). |
| Never claim the historical tests passed | FOUND | `TEST_RESULTS.md` lists only runs that happened. `TEST_RESULTS.md:3` |

## 23. Development rules

Root files: `ROADMAP.md` exists (69 lines), `TEST_RESULTS.md` exists (85 lines), `FORMAT_SPEC.md` does not exist, and `BUILD.md` does not exist. `README.md` has a Build section (`npm install`, `cargo tauri build --no-bundle`; needs Windows, Rust, Node, Tauri CLI, `README.md:26`) and a Test section (`cargo test --workspace`, `npm run typecheck`, `npm run test:ui`, real-data env vars `STUDIO_LEGACY_SAMPLES` and `STUDIO_REQUIRE_REAL_DATA`, `README.md:38`).

| Requirement | State | Evidence |
|---|---|---|
| 1. Never claim works without testing | PARTIAL | ROADMAP separates "run" from "read". `ROADMAP.md:4` |
| 2. No fabricated data in place of format support | PARTIAL | Code states "Nothing is guessed", no audit. `src/features/servermap/legacyGround.ts:3` |
| 3. Never silently discard unknown bytes | FOUND | Writer edits only changed bytes and re-reads. `crates/studio-art/src/legacy/world_write.rs` (`ROADMAP.md:14`) |
| 4. Never auto-remove unresolved assets | UNKNOWN | No rule or check found. |
| 5. Never modify originals in automated tests | FOUND | Tests work on memory copies. `TEST_RESULTS.md:3` |
| 6. Don't break working features | UNKNOWN | Cannot be shown by reading code. |
| 7. Every fixed bug has a regression test | UNKNOWN | No policy found; many tests exist. |
| 8. Save changes pass round-trip tests | PARTIAL | Real round-trip tests for `.wld`; the CLI adds `--map-check`. `crates/studio-art/src/legacy/world_write/real_tests.rs:267` |
| 9. ROADMAP.md: implemented, partial, blocked, planned | PARTIAL | Exists, uses run, read, missing, gaps; no "blocked" section. `ROADMAP.md:23` |
| 10. FORMAT_SPEC.md of verified layouts | FOUND | Written 2026-12-18 from the reader and writer, each statement with its `path:line`; what the code does not establish is listed as unknown. `FORMAT_SPEC.md` |
| 11. TEST_RESULTS.md of real outcomes | FOUND | `TEST_RESULTS.md:1` |
| 12. BUILD.md clean-machine instructions | PARTIAL | Written 2026-12-18 with the checks and the release build that was run; not tried on a clean machine. `BUILD.md` |
| 13. cargo fmt, clippy, test, release builds | FOUND | All run 2026-12-18; the release build made, started and its map check run on four clients. `TEST_RESULTS.md`, `BUILD.md` |
| 14. Commit milestones separately | FOUND | Separate feat and docs commits (`2a89c66`, `6f5ecff`, `78b1e40`). `git log` |
| 15. Original visual assets and icons | UNKNOWN | `src-tauri/icons/` exists; origin of the artwork not determinable. |
| 16. Compatible with real Shaiya clients | PARTIAL | Reads and writes tested on four real clients' maps. `TEST_RESULTS.md:6` |
| 17. Synthetic fixtures labelled accurately | PARTIAL | Synthetic tests exist (`world_write/tests.rs:13`); `ROADMAP.md:32` marks `.svmap` "synthetic tests only". |

## 24. First milestone

| Requirement | State | Evidence |
|---|---|---|
| Inspect workspace, assessment and roadmap | FOUND | `ROADMAP.md:1` |
| Professional native Rust editor interface | PARTIAL | It is a Tauri 2 + React webview, not a native Rust GUI; `ROADMAP.md:20` rejects the wgpu/egui editor. `ROADMAP.md:9` |
| Functional 3D viewport | FOUND | Both: Studio three.js, Game D3D11. `crates/studio-worldview/src/win.rs:626` |
| Selection of a Shaiya Data directory | FOUND | Folder picker for a client. `src/features/legacy/LegacyHome.tsx:70` |
| Opening a real WLD file | FOUND | Real-client reads (`TEST_RESULTS.md:6`). `crates/studio-art/src/legacy/world.rs` |
| Field and dungeon detection | FOUND | `src-tauri/src/cli/map_check.rs:96` |
| Terrain rendering where supported | FOUND | Both: `crates/studio-worldview/src/win.rs:628`, `src/features/servermap/legacyGround.ts:89`. |
| A searchable object list | PARTIAL | Edit-view rows only; "no one searchable outliner" (`ROADMAP.md:48`). The only filter is the add-file picker. `src/features/legacy/LegacyMapEdit.tsx:248` |
| Object selection | FOUND | Studio by box (`tests/ui/legacyMove3D.test.ts:185`); Game by triangle (`crates/studio-worldview/src/pick.rs:94`). |
| A working transform inspector | FOUND | Card with typed X, Y, Z and yaw, one undo step each (run, `TEST_RESULTS.md:53`); code `src/features/servermap/ClientCard.tsx:38`. |
| Moving and rotating a placement | FOUND | Ground move, height grip and turn ring. `src/features/legacy/useMove3D.ts:3` |
| Duplicating and deleting a placement | FOUND | Rows copied and taken out as one undo step. `src/features/servermap/tools/clientRows.ts:1` |
| Undo and redo | FOUND | Run: see "What counts as met". `redoStep` in `src/lib/legacy/mapEditApi.ts` |
| Safe saving to a scratch copy | FOUND | Run: see "What counts as met". "Save as…" is in the Edit view, not on the 3D page. `src/features/legacy/LegacyMapEdit.tsx` |
| Reopening and verifying saved changes | FOUND | Run: see "What counts as met". `write_checked` (`crates/studio-sah/src/archive/extract.rs`) with `reads` in `src-tauri/src/legacy/map_edit.rs`; `--map-check` saves each trial step to a scratch file and reads it back. |
| Name missing inputs, continue other work | FOUND | ROADMAP gaps name missing evidence (gap 1). `ROADMAP.md:44` |
| Compilable source and runnable application | UNKNOWN | Nothing built here; `TEST_RESULTS.md:46` records a clean `npm run build`, with no release build logged. |

## What the readers did not read

- The Rust side of the server map's picture, of the road and river carve, and of the Game picture's effects, beyond
  a search.
- `src/features/servermap/terrain/live.ts` and `src/features/table/useVirtualGrid.ts`; rows that name them go by
  their comments.
- Whether the Game picture loads its scene in the background.
- Line numbers in `move3d.ts` and `flyCamera.ts` may be off by one or two.
