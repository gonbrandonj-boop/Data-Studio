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

Moving, turning and choosing placed things (section 9), as run on 2026-12-19 on the program with an Episode 6
client, map 18 (a field); the runs are in `TEST_RESULTS.md`. All of it is the Studio picture on the server map's 3D
page, mostly on one building of the client's map. In the Game picture the same handles are drawn over the game's
picture and a drag writes the same edit.

| The editor must provide | Met? | The run, or what is missing |
|---|---|---|
| X, Y, Z handles | Yes | Each arrow moved the building along its axis alone, one edit each. |
| XY, XZ, YZ plane handles | Yes | Each square moved it in its two axes. |
| Free movement | Yes | The middle: a move in the plane facing the camera. |
| Surface-constrained movement | In part | "On the ground": the place followed the ground under the pointer over a hill. A field's ground only: not other models' faces, and not a dungeon (no floor is read). |
| Local and world coordinates | Yes | With Local the handles stand along the building's own right, up and forward, and a drag moved it along its stored forward. |
| Grid snapping | Yes | Grid 5 with Snap: X 805, then 820 and 880; Ctrl alone in a drag; the arrow keys. A grid typed as text is refused. |
| Numeric position input | Yes | X, Y and Z typed in the card. |
| Relative position input | Yes | "By" 1, 2, 3 and Move. |
| X, Y, Z rotation rings | Yes | Each ring dragged. |
| Yaw, pitch, roll | Yes | Each typed in the card and changed alone. |
| Local and world rotation | Yes | World: the ring about Y changed the yaw alone. Local: the ring about the building's own forward changed the roll alone. |
| Configurable rotation increments | Yes | An angle typed, 22.5, and a ring drag of 22.5 degrees. |
| 1, 5, 15, 30, 45 and 90-degree presets | Yes | Each chosen and stepped once: the yaw went on by 1, 5, 15, 30, 45 and 90. |
| Quaternion-based interactive manipulation | Yes | After drags of all three rings the stored forward and up are 1 long and at a right angle (their product -4e-9). |
| Accurate conversion to the original WLD rotation representation | Yes | A map saved with the turned building differs from the map saved without the turns in 22 bytes, all in that row's six rotation cells; the game's own loader drew the building leaning as the studio did. |
| Preserve the original basis values unless the user edits rotation | Yes | Moves by arrow, square and typed number left forward and up as stored; the saved file's position cells and every other row were the same. |
| Do not normalize or repair all placements automatically | Yes | A row given an up of 0, 0, 0 was shown as stored with a warning and nothing written. |
| An explicit, undoable repair action for invalid rotation bases | Yes | "Repair rotation" wrote up 0, 1, 0 as one edit; Ctrl+Z brought the stored values back. |
| Do not manufacture a scale property by changing rotation vectors | Yes | There is no scale handle or field; every turn left the vectors' lengths as they were. |
| Enable persistent scaling only where the target format supports it | Not run | No instance in a known `.wld` list has a scale, so none is offered. The Size tool (an area's corners, a sound's radius) was not run again in this part. |
| A separate model-editing workflow may create a scaled copy | No | Not built. The specification says "may"; `QUESTIONS.md`, question 5. |
| Ctrl-click selection | Yes | Adds a thing and takes a chosen one out. |
| Shift selection | Yes | Adds only: a Shift-click on a chosen thing leaves it chosen; Shift with a box added 16 to 13. |
| Rectangle selection by projected object bounds | Yes | A box over a building's roof chose it with its mark outside the box. |
| Lasso selection | Yes | A line drawn round two buildings chose the 4 things inside it. |
| Select similar objects | Yes | One small stone, "Choose all like this": the 83 of that model. |
| Select by asset name | Yes | "housest": 4; a full name: 1. |
| Select by object category | Yes | NPCs of the server: 48; the client's buildings: 197. |
| Select within radius | Yes | Within 60 steps of a building: 9. |
| Invert selection | Yes | 9 to 410 and back. |
| Hide and isolate | Yes | A hidden building is not drawn and not clicked; Isolate left four buildings drawn; Show all. Kept for the session only. |
| Lock selection | Yes | A locked building is left out by a click, a Ctrl-click, a box and a name; a locked NPC cannot be selected from the list, and both its halves are locked. Kept for the session only. |
| Group transformation | Yes | Two buildings moved together by the group's arrow and three turned by its ring, each one undo step. A group has no scale handle (the formats have none). |
| Shared and individual pivots | Yes | Shared: carried round the middle. Each its own: turned in place. |
| Custom pivot | Yes | Set by a click on the ground; the three were carried round it. |
| Align and distribute objects | Yes | Along X: Least, Middle and Spread. "Most" was pressed only on things already in line. |
| Snap to ground | Yes | Three lifted buildings put back on the ground as one step. |
| Snap to surface normal | In part | "To slope" stood a tower on a hillside along the ground's normal. The ground of a field only, not other models' faces. |
| Accurate ray-to-mesh picking with spatial acceleration | In part | Studio: a click on a building's wall 27 pixels from its mark chose it, open ground chose nothing. Thinned grass and a dungeon's layout model are not clickable; the Game picture has its own pick, not changed here. |
| A single mouse drag must create one undo operation | Yes | Every drag above was one step, also with Delete, an arrow key and Ctrl+Z pressed during a group's drag. |
| Escape must restore the state before the drag | Yes | Escape during a drag of an arrow, a ring and a group's arrow: nothing written. |

Thirty-six of the forty-one lines are met and three in part; one was not run and one, which the specification
allows and does not demand, is not built. Not run: any of it in a dungeon or in the four-view layout; the server's
rows other than an NPC under a group's handles.

The World Outliner and the Details panel (section 10), as run on 2026-12-19 on the program with an Episode 6
client: map 18 (a field), map 48 (a field with a zone) and map 11 (a dungeon); the runs are in `TEST_RESULTS.md`.
The list is the World Outliner panel of the server map's 3D page; the Details panel is the dock on its right.

| The editor must provide | Met? | The run, or what is missing |
|---|---|---|
| A virtualized World Outliner supporting at least 100,000 placements | Yes | Run 2026-12-20 on a map file of 100,000 placements (Episode 6's map 18 filled to the format's limit, with its server map: 100,283 things): open in 1.5 to 1.8 s, 16 lines in the page, a search in 6 to 21 ms, a category in 5 to 7 ms, a scroll's longest frame 13.8 ms, one line chosen in 5 to 8 ms, "By name" over 91,562 places in 0.8 s. A Shift range chooses at most 20,000 and says so. |
| Organize by Buildings, Shapes, Objects, Trees, Grass | Yes | Map 18: 197, 189, 2, 247 and 297, each under its own heading. |
| Organize by Animated objects | Yes | 7,665 on map 18: both lists of swaying models and the moving buildings, a heading for each kind under it. |
| Organize by Dungeon geometry | Yes | Map 11: the 671 pieces of its dungeon file. One chosen shows its values and its box; pieces are changed in the dungeon builder, not here. |
| Organize by Effects, NPCs, Monsters, Portals, Spawn zones, Named areas, Sound zones | Yes | Map 18: 25, 102, 84, 4, 2, 8 and 51; where the client and the server both have the kind, one heading with both under it. |
| Organize by Restricted zones | In part | Map 48: the one zone of the client's zone file that lies on it, listed, drawn, looked at and hidden. Read only here: zones are edited on the zone file's own page. |
| Filtering | Yes | By category, and by state: chosen, hidden, locked, labelled, missing file. |
| Searching | Yes | "housest" left the four houses; a label typed for a thing finds it too. |
| Grouping | Yes | By category, by kind, by asset and by the editor's own folders; groups close and open, all at once too. |
| Visibility toggles | Yes | The eye of a row hid one house, the eye of a heading 247 trees; both came back. Kept for the session only, as section 9's Hide is. |
| Selection synchronization | Yes | A click, Ctrl and a click, Shift and a click in the list chose the same things in the picture and the tool row; a click on a house in the picture opened its group and marked its row. |
| Double-click focusing | Yes | The camera flew to the row's place; to a zone's middle and to a dungeon piece too. |
| Details: asset name, asset path, asset index, placement type | Yes | All four lines on a building; a sound or music row shows the paths the client looks in. |
| Details: position and rotation | Yes | X, Y, Z, yaw, pitch and roll typed, with the stored forward and up shown. |
| Details: verified category-specific properties | In part | Each kind's own values as the file holds them are shown; they are edited in the Client map view, and a server row's in its own fields here. |
| Details: missing asset status | In part | Two music zones of map 18 name files the client does not have: marked in the list, found by the "missing file" filter, and said in the card. A missing model was not met in this client; that case is covered by the rule tests only. |
| Details: referenced resources | Yes | Materials (each texture and whether the client has it) and References (the rows and maps that name the same file), under the card. |
| Details: multi-object editing | In part | A number typed for X, Y, Z, yaw, pitch or roll is given to every thing chosen, one Undo. Position and rotation only; a server row among them moves in whole steps and is not turned. |
| Details: mixed values | Yes | Values the chosen do not share say "mixed"; the placement types and the asset names are counted. |
| Details: reset individual properties | In part | X, Y and Z each, and the rotation as one, go back to what the file holds, for one thing and for many; a server row's changed fields each have their own arrow. Not offered once a row was added or taken out before the save, and not for a kind's other values. |
| Do not rebuild the entire Outliner or Details panel during every mouse movement | Yes | Forty pointer moves over the picture with a place chosen: neither panel was drawn again (counted in the development build). |
| Store custom editor folders, labels, and organization in an editor-specific sidecar | Yes | `outline.json` in the studio's own folder for the map. It survived a restart, followed its things when a row above was deleted, and kept the entry of a deleted thing until told to forget it. No file of the game's is written. |

The Content Browser (section 11), as run on 2026-12-19 on the program with an Episode 6 client: map 18 and
map 1 (fields); the runs are in `TEST_RESULTS.md`. It is the Content Browser tab of the dock under the server map's
3D page (Favorites and Recent beside it); the same panel with fewer parts is the Place panel of a `.wld` page.

| The editor must provide | Met? | The run, or what is missing |
|---|---|---|
| Grid and list views | Yes | Two buttons; the grid drew 28 pictures of buildings, the list one line for each with what is known of it. The choice is kept for the panel. |
| Generated 3D thumbnails | In part | Every model of the six placement kinds and of objects is drawn into a small picture from its own file. Effects, music and sounds have none, and a model just imported has none until the change list is applied to the client. |
| Search | Yes | "Guardtower01" left 1 of 545 buildings; the text is kept through a save. |
| Category filters | Yes | Eleven categories (buildings, shapes, trees, grass, two kinds of moving models, dungeon pieces, objects and ladders, effects, music, sounds), "On this map" and "In at least N maps". |
| Folder navigation | Yes | The folders below a category's own folder: Sounds showed `Sound` with `Music` (52 files) below it; into it "52 of 1,124", back in `Sound` itself "1,072 of 1,124", every folder "1,124 of 1,124". |
| Favorites | Yes | A star on `eagle.vani` put it on the Favorites tab; there after the page was loaded again. |
| Recently used assets | Yes | The Recent tab listed the two buildings placed, the newest first; still there after the studio was closed and started three times. |
| Asset preview viewport | In part | A model clicked is drawn in a view of its own beside the list: a drag turns it, the wheel zooms. Effects, music and sounds have no preview; a sound is not played. |
| Animated model preview | Yes | `eagle.vani` (64 frames): Play ran 0 → 1.5 → 2.7 s, Pause held, the picture at frame 12 differed from frame 0. "Keep it in view" holds a model that travels in the middle. The moving models of a map only: monsters and NPCs are not in this browser. |
| Texture preview | In part | The textures a model draws with are shown as pictures under its preview; a click enlarges one (64 to 256 px). There is no category of the client's textures by themselves. |
| Drag-and-drop placement | Yes | A house dragged from the list into the view and let go became row 198 at 1000.66, 79.61, 976.56; Undo took it back. |
| Ghost placement preview | Yes | A see-through copy of the model (15 parts for the guard tower) followed the pointer over the ground, for an item chosen and for one dragged, and was gone on the click, the drop and Escape. What has no model shows a marker. Over the Game picture it is drawn by the studio's layer on top; how it sits against the game's own drawing was not judged. |
| Missing dependency reports | Yes | Map 18: "2 missing dependencies on this map, in 2 rows" (two music files); map 1: six lines (five music files, and three sound rows that name no file). "Choose" selects a line's rows; the report is copied as text. This client lacks no texture, so texture lines were not seen in the program (rule tests only). |
| Find all references | Yes | "Choose its 3 rows" selected the three trees of a file on the map; "Maps that name it" listed the 13 maps of the client that do. In the other maps the maps are named, not their rows. |
| Replace selected assets | Yes | Three chosen trees given another file: counts 3 → 0 and 2 → 5, the picture changed, one Undo. With a file the map did not name: saved, the page loaded again, "3 rows on this map". |
| Batch replacement | Yes | "Replace all 7" rows of one tree file with another in one step; one Undo. |
| Custom asset import | In part | A `.obj` picked in the browser became `s11_crate.smod` in the client's change list, was listed and found by search at once, and was placed as a row. Static models for buildings, shapes, trees and grass only; no picture, preview or drawing of it until the change list is applied. |
| Asset usage statistics | Yes | The figures of a category: "545 in the client · 26 on this map, in 197 rows · 74 in no map of the client" and the eight most placed; each item with its rows here and the maps that name it. |
| Persistent copy and paste between maps and application restarts | Yes | Three trees copied on map 18, the studio closed and started: Paste on map 1 put three rows in; an NPC with both its halves the same way. |
| Retain asset names, relative positions, rotation bases, and supported properties | Yes | The kept copy holds each row's file name, its place from the middle of the copy, its forward and up and its other values; pasted, the trees stood as far apart and turned as before (yaw 69.9, 117.2, −148.3). |
| Resolve the destination asset table and create missing asset references safely | Yes | Map 1 did not name the tree's file: the name was added after the last of its list ("Asset index 20 (the list has 21 names)") in the same undo step. A paste that would stand off the map was refused whole. |
| Never assume asset indices are identical between maps | Yes | A copy and a replace carry names only; the number is looked up in the map written, whatever the case of the letters. |

Sixteen of the twenty-two lines are met and six in part. Not run: a map of 100,000 real placements (none is at
hand); a model missing from the client; a typed value for more than a few things at once; any of it in the Game
picture or with a screen reader.

The terrain editor (section 12), as run on 2026-12-19 on the program with an Episode 6 client: maps 18, 1 and 19
(fields); the runs are in `TEST_RESULTS.md`. It is the Terrain panel of the server map's 3D page (Tools → Terrain);
the `.wld` page has the same panel without the coverage textures.

| The editor must provide | Met? | The run, or what is missing |
|---|---|---|
| Raise | Yes | A drag raised 487 samples by up to 5.98; Undo left none changed. |
| Lower | Yes | A drag lowered 514 samples by up to 6.10; Undo. |
| Smooth | Yes | A drag moved 409 samples between -0.78 and +0.58 toward their neighbours; Undo. |
| Flatten | Yes | A drag brought 493 samples (-3.60 to +7.06) to the height under the first click; Undo. |
| Set exact height | Yes | Height typed 25: a drag brought 507 samples to it (up to +18.14 at full strength over the drag); Ctrl+click took 18.03 from the ground into the field. |
| Noise | Yes | Feature 8, seed 1: 451 samples moved between -2.28 and +3.66; the same bumps for one seed (test). |
| Erosion | Yes | A drag let 170 samples slide (-0.60 to +0.42): ground steeper than the brush allows goes down to its lowest neighbour. It is this slide only; no water is modelled (`QUESTIONS.md` 8). |
| Ramp | Yes | A drag from one point to another gave 493 samples the slope between them (-1.84 to +5.22); Undo. |
| Terrace | Yes | Step 2: 463 samples moved by at most 0.98 to the nearest step; Undo. |
| Plateau | Yes | 257 samples raised (up to 6.74) to the height under the first click; none lowered; Undo. |
| Slope | Yes | 451 samples took a slope of the angle typed, rising the way the drag first went (-1.10 to +11.48); Undo. |
| Sculpt along spline | Yes | Four points clicked, Finish: 787 samples in a band 62 by 26 took a bed between the points' heights, as one edit; one Undo took it back. Eight brushes can be laid along the curve. |
| Circular brush | Yes | Size 16, no falloff: one click changed 203 samples in a 16 by 16 box. |
| Square brush | Yes | The same click with Square: 256 samples, 16 by 16. |
| Rectangular brush | Yes | Length 2: 512 samples, 16 by 32; turned 90 degrees: 32 by 16. |
| Custom brush masks | Yes | A picture half white, half black was given: the click raised 128 samples, 8 by 16, the white half. White is the whole brush, black none. |
| Adjustable strength | Yes | One click at 0.25 raised the ground by 0.38, at 1 by 1.50. |
| Adjustable radius | Yes | Size 16: 191 samples in 16 by 15; size 32: 762 in 31 by 31. |
| Adjustable falloff | Yes | Falloff 0: all 203 samples at the full rise; 0.5: 59 of 191; 1: 2 of 180. |
| Brush preview | Yes | The brush's outline lies on the ground under the pointer in its own shape (a ring, a square, a turned rectangle); seen in a picture. |
| Terrain height sampling | Yes | The panel says x, z, height and slope under the pointer ("x 706.7, z 587.6, height 18.03, slope 1.4°"); Ctrl+click with Set height takes the height. |
| Terrain measurement | Yes | Two clicks: "87.5 over the map, 93.1 along the ground, 87.5 straight; down 0.1 (0.1°); the ground between is from 6.5 to 19.8 high". |
| Undoable brush strokes | Yes | Every stroke above was one edit ("1 edit of the client's map") and one Undo left no sample changed. |
| Calculate terrain height from the actual triangle surface for ground placement and visual consistency | Yes | The height under the pointer and of a placed thing is read from the two triangles of the cell, as the client splits it; not changed by this part. |
| Recalculate affected normals, terrain bounds, and GPU buffers only for changed regions | Yes | One click that raised 203 samples: 250 of 263,169 normals changed, 17,478 vertices were sent to the graphics card in 2 ranges, and the ground's highest point went 148.76 → 200 → 148.76 with Undo. |
| The terrain palette supports eight slots, indexed 0 through 7 | Yes | The palette lists slots 1 to 8 on every field, with or without a texture; the writer refuses slot 9. |
| The WLD palette stores the detail texture and tiling information | Yes | Each row shows its texture and "every N units"; both were changed, saved and read back from the file. |
| The WLD terrain texture grid identifies participating layers | Yes | Which slots a patch draws is worked out from the grid as the game does (Game.exe `sub_5DB590`); the coverage view shows red where a patch does not draw the slot. |
| Even/even texture-grid samples are significant for patch selection | Yes | Only the 8 by 8 even samples of a 16-cell patch are read, and a neighbour's two nearest (test); a paint names its slot at one even sample of each patch it reached (8,359 → 8,361 samples). |
| External DDS coverage textures control blending through alpha | Yes | The 3D ground blends the slots in rising order, each by its coverage texture's alpha (left out under 8), as Game.exe `sub_5D8180` draws them; painted alpha changes the picture at once. |
| Terrain detail textures are expected under Terrain/Detail | Yes | The picker lists "125 of 125 textures of Terrain\detail"; a slot's picture is read from there. |
| Known coverage file naming pattern world/Field/<map>/<map>_<rowZ><colX>_A<slot>.dds | Yes | The saves named `world\Field\18\18_00_A2.dds`, `world\Field\1\1_01_A2.dds`, `world\Field\19\19_00_A1.dds`. |
| Verify the tile mapping and orientation from supplied assets | Yes | Game.exe names a tile row then column (`sub_5C9300`). On map 1 (2 by 2 tiles) a paint at x 1607, z 252 changed `1_01_A*` (row 0, column 1) and read 153 on that tile, 0 on tile 00. The real-client test read every coverage file of four clients as laid out, against the slot grid. |
| Support DXT3 and DXT5 coverage masks | Yes | Map 18 and map 1 hold the interpolated form (DXT5), map 19 the four-bit form (DXT3): each was painted at 60%, saved and read back. |
| Preserve RGB blocks, lightmaps, unrelated tiles, and appropriate mip levels when painting coverage | Yes | After the save on map 18: colour changed in 0 texels of every picture, the light texture in 0 bytes, alpha only in the two slots painted; on map 1 only tile 01's files were written. Every smaller level follows (test); bytes after the levels stay. |
| Use each terrain layer's actual tile size | Yes | The ground repeats each slot's texture by its own size from the tile's own corner; slot 2 typed from 8 to 16 changed the picture at once and the file after the save. |
| Layer palette | Yes | Eight rows: picture, name, tile size, "coverage on 1 of 1 tile", eye, lock. |
| Layer thumbnails | Yes | Each slot with a texture shows it small; the picture changed with a replaced texture. |
| Add layer | Yes | Slot 6 (empty) was given `A8_sand`, and slot 8 was added after the last; both in the file after a save and a fresh start. |
| Replace layer | Yes | Slot 2's texture was replaced from the client's 125; the 3D ground, the row and the saved file followed; put back. |
| Remove layer with reference validation | Yes | Slot 6 with 1,251 samples naming it: "paint them with another slot first, then take it out", nothing changed. With none naming it, it was taken out. The field's only slot is refused (test). |
| Paint layer | Yes | A stroke paints the slot's coverage alpha and is one edit; saved, only the alpha of the blocks painted changed in the client's textures. |
| Erase coverage | Yes | At 100% the middle went to 0; at 50% from 153 to 85 at the centre; saved ("The map file itself is as it was"). |
| Smooth coverage | Yes | A hard edge was evened out toward the mean of the 3 by 3 around each texel, across tile edges too (test); Undo. |
| Sample texture | Yes | Ctrl+click took the slot drawn on top under the pointer; the panel names the slot there and its coverage. |
| Brush opacity | Yes | The Opacity slider says "60% (153 of 255)"; the alpha painted is that, however often the stroke passes. |
| Layer visibility | Yes | The eye of slot 1 left dark holes where only it is drawn; nothing in the file changes. |
| Layer locking | Yes | With slot 3 locked a click painted nothing and said "Slot 3 is locked: unlock it to paint it."; a locked slot above is not cleared either. |
| Automatic slope-based painting | Yes | "Only on slopes" 20 to 90 degrees: of 18 texels a click changed, every one lay on ground of 21.7° to 50.4°; the flat middle was left. "Fill the map where they fit" painted the whole map so as one edit. |
| Automatic elevation-based painting | Yes | "Only at heights" 16 to 17: a click changed 8 texels, all on ground 16.00 to 16.96 high; the fill 911 texels, all between 16 and 17. |
| Terrain texture baking | In part | "Bake to a picture…" blends the whole ground as the game does into a PNG of 512, 1024 or 2048 pixels, with or without the light: map 19 at 512 with it, map 18 at 1024 without, both looked at. It is a picture beside the client; nothing is baked into a texture the client reads (`QUESTIONS.md` 8). |
| Coverage visualization | Yes | "Show the slot's coverage": the chosen slot's alpha from dark blue to yellow, red where the patch does not draw the slot; seen in a picture. |
| A 60 percent brush with full center influence should produce a target alpha of approximately 153/255, subject to compression | Yes | Map 18 (DXT5): the row read `26, 95, 153, 153, 153, 153, 153, 153, 153, 124, 53`. Map 19 (DXT3): `17, 119, 153, 153, 153, 153, 136, 34` after the save. |
| Reopen the files and verify the result | Yes | The save opens each staged file again before the list names it; the page was then started fresh and read the same row from the client's change list. |
| Missing coverage masks on a tile must not incorrectly reduce the palette's eight-slot capacity | Yes | Slots 6 and 8 have no coverage file on map 18: both were listed, given a texture ("coverage on 0 of 1 tile"), chosen and painted through the slot grid. |
| Do not offer a ninth layer for the verified eight-slot client | Yes | With eight textures the palette offers only "Replace texture…" and says "there is no ninth to add"; the writer refuses slot 9 (test). |
| When proper coverage templates are absent, provide supported WLD index painting and explain the limitation | Yes | Slot 6 without a coverage file: only "Slot grid" can be chosen and the panel says why and what the game then draws (whole 32-unit patches, no soft edge); 1,251 samples were painted. The `.wld` page says the same of itself and painted 8,612 → 9,865 samples. |

Fifty-six of the fifty-seven lines are met and one in part. Not run: the game itself with a painted map (the
studio's picture follows Game.exe as read, and was not held beside the game's); a client of another episode in the
program (their coverage files were read by a test only); "save the client", which writes the change list into
`data.saf`; a stroke the studio refuses on its first paint; a paint across the edge of two tiles (tests only); a
dungeon, which has no ground.

The dungeon floors (section 13), as run on 2026-12-19 on the program with an Episode 6 client: maps 38, 42, 48, 53,
59 and 60 (dungeons); the runs are in `TEST_RESULTS.md`. They are the "Dungeon floors" window of the server map's 3D
page (Tools → Dungeon floors), in the Studio picture.

| The editor must provide | Met? | The run, or what is missing |
|---|---|---|
| .dg loading (WLD references layout) | Yes | Maps 11, 38, 42, 48, 53, 59 and 60: each map's `.wld` names its layout and the studio reads `World\Dungeon\<layout>` from the client (map 48: `F_Dun_Hell.dg`). |
| Implement actual dungeon geometry loading | Yes | The layout is drawn in the Studio picture with its textures: map 48, 583 meshes and 44,973 triangles; seen in pictures of maps 38, 42, 48, 59 and 60. |
| Traverse dungeon node hierarchy | Yes | Every node of the tree is walked for what it draws and for its collision; the panel says how many: map 48, 126 nodes, 74 with collision; map 60, 43 and 16. |
| Load visible meshes and collision meshes | Yes | Both are read and can each be the floors: map 48, 6,437 collision triangles; map 38, 902 floor triangles from its collision and 7,115 from what is drawn. |
| Spatial acceleration structures for floor picking | Yes | A grid of cells over the floors' triangles answers the floor under a place, the floors at a place and the first floor a ray meets; the pointer's place followed the mouse over map 38's 7,115 floor triangles. A test holds the grid's answers against looking at every triangle. |
| Collision first, visible geometry as fallback | Yes | A file's floors are its collision when any of it can be stood on, else what is drawn (224 and 10 of the 234 files of four clients). "Both" adds what is drawn in the nodes with no collision: on map 60 the stadium's upper terrace said "no ground" with the collision alone, and with both the pointer read (2.0, 28.3, 138.0) and three more storeys were listed. A drawn triangle counts only where its stored normals bear out its winding. Within a node that has collision, nothing drawn is added (`ROADMAP.md`, gap 50). |
| Multilevel dungeon floors | Yes | Map 48 lists six storeys (18.5, 24, 28, 32, 43, 50), map 59 three, maps 38, 42 and 53 two. Where two floors lie over one another the pointer reads the upper (690.0, 31.9, 768.0) and, with the lower storey alone, the lower (690.0, 24.8, 768.1). |
| Staircases | Yes | Map 59's staircase (drawn as twelve treads from 5.6 to 8.4; a slope in the collision) was walked up on foot with W held: the feet rose 4.84, 5.45, 6.54, 8.06, 9.68 to the gallery at 10.25; on what is drawn, 4.83 to 10.26. |
| Bridges | Yes | Map 48's rock span, 6 wide and over 20 long, 4.1 over the cave floor: the pointer on it read (678.0, 35.8, 890.0); a model placed on it listed "On it: 35.77 | Below: 31.65 (4.12 down)", and "Put here" set it on the floor under the span. The two lie in one storey by the storey rule; the list of floors at the selection tells them apart. |
| Ramps | Yes | Map 53's ramp was walked up on foot: feet 8.33, 8.80, 9.38, 10.32, 11.25, 12.18. |
| Platforms | Yes | The same walk went on over the platform the ramp leads to (11.81) and off it to the floor at 8.33; map 42's roof at 11.3 over its hall took the pointer and a placed thing. |
| Balconies | Yes | Map 59's two galleries, 10 wide and 40 long at 10.2 along both sides of the hall: the pointer on a gallery read (6.0, 10.2, 46.0) and beside it the hall's floor (20.0, 1.0, 45.6); the walk up the stairs went on along the gallery at 10.25. Seen with the ceilings hidden. |
| Underground rooms | Yes | A room under another floor: map 48's floor at 24.8 under the one at 31.9, shown alone as Floor 2 (heights 23 to 27) and pointed at; map 42's hall under its roof, seen with Floor 1 alone. No dungeon of this client has a floor under height 0; a room at -8 is in the tests. |
| Floor-aware object placement | Yes | Map 42: a model placed from the Content Browser landed on the hall's floor (0.95) with Floor 1 alone and on the roof (11.34) with all floors shown; "To ground" put a lamp on the floor under it; a monster area drawn on the floor took its height (0.95). Undo took each back. |
| Floor-aware camera navigation | Yes | "Go" beside a storey takes the camera to it and keeps it under the floor above; "Camera up a floor" and "down" step through the storeys and say when there is none; walk mode stands on the floors and climbs stairs and ramps (maps 53 and 59); a press on the small map moved the camera to (140.9, 386.6). |
| Dungeon minimap generation | Yes | The panel draws the small map of the storey shown (map 38, Floor 1: floors grey by height, slopes amber, a ring at the camera); "Save the small map…" wrote a 1024 by 1024 PNG through the save dialog. It is a picture of the floors, not a file of the client (`ROADMAP.md`, gap 53). |
| Vertical floor isolation | Yes | A storey chosen in the list, or a band of heights typed (0.5 to 3), cuts the picture to those heights: map 48, Floor 2, 23 to 27; map 42, Floor 1 shows the hall without its roof. A band typed the wrong way round cannot be applied. |
| Selected-floor visibility | Yes | With a storey alone only it is drawn and only it answers: the pointer, the Place tool and a click reach that storey (map 42's NPC 15 was picked with its storey shown, "Nothing selected" with the other); "All floors" shows everything again. |
| Ceiling hiding | Yes | "Hide the ceilings" leaves out every drawn triangle that leans over by more than 10 degrees: map 38 went from 33,503 drawn triangles to 24,079 and back; map 59's glass roof went, and the hall and its galleries showed. |
| Collision visualization | Yes | "Collision picture": the floors only or everything, coloured by kind (level floor green, slope amber, wall red, ceiling blue) with a legend, and a switch to see it through what is drawn: map 42, 1,352 triangles, 204 of them floors; seen on maps 38, 59 and 60. |
| Walkable face test normal.y > 0 and normal.y² >= 0.25*len² | Yes | It is the test every floor passes; the panel says how many do (map 60: 156 of 338 collision triangles). A test holds it at 59, 60 and 61 degrees and for a face turned down. |
| Validate winding on the target format | Yes | Measured on all 234 `.DG` of the clients of four episodes and kept as a test: drawn triangles wind as their stored normals say 7,264,048 times against 43,211; collision that faces up lies on drawn floor (area 12,666,554 against 911 on a ceiling only), collision that faces down on ceilings (2,606,178 against 15,023). A triangle faces `(b - a) × (c - a)`. |
| Distinguish floors above and below selection | Yes | With a placed thing chosen the panel lists the floors at its place: "Above: 11.34 (10.39 up), floor 2 | On it: 0.95, floor 1"; after a typed move of 5 down, "Above 5.00 up | Below 5.39 down". |
| User chooses intended floor | Yes | "Put here" beside a listed floor sets the thing on it (the lamp on the roof at 11.34, the model on the floor under the span at 31.65) as one edit that Undo takes back; a storey shown alone is the one the Place tool and "To ground" use. |
| Placement edits preserve shared .dg geometry | Yes | The lamp put on the roof was saved: the change list gained `Data\world\42.wld` alone, no `.dg`; the floors read before and after were the same; the map opened again showed the lamp on the roof. A test puts a thing on a floor and compares the layout's bytes. Reading the floors writes nothing. |

All twenty-five lines are met by a run. Not run, or not there: the game itself with a thing moved onto a floor; a
dungeon of another episode in the program (their 234 layouts were read by a test); the Game picture, which shows
every floor and ceiling and no collision; a dungeon with a floor under height 0; the client's own limit for a slope
that can be walked, which was not read from Game.exe (the specification's 60 degrees is used); the camera does not
stop at a wall; the pointer reaches a floor through a drawn roof that has no collision (`ROADMAP.md`, gaps 50 to 56).

Water and environment (section 14), as run on 2026-12-19 on the program with an Episode 6 client: map 18 (a field
whose water layout eleven other maps name too), maps 0 and 2 (fields), maps 42 and 60 (dungeons); the runs are in
`TEST_RESULTS.md`. It is the "Water and environment" window of the server map's 3D page (World → Water and
environment). What the game does with each value was read from Episode 6's `Game.exe` (`FORMAT_SPEC.md`, sections
17 and 21); the other episodes' games were not read.

| The editor must provide | Met? | The run, or what is missing |
|---|---|---|
| Water surface visualization | Yes | Map 18's water is drawn as the game draws it: one sheet at height 0 from -2048 to 3072 each way, with the layout's 32 frame textures repeated 48 times at its tile size of 64, in its colour (white, 85% opaque) and without fog. In the Studio picture and in the Game picture: there, with the water named the low ground lies under a sheet, and with no water named it is bare (48,813 of the picture's 658,900 pixels differ; undone, none). |
| Supported water editing | Yes | The tile size (the one value of a layout whose place and meaning are proven) and which layout the map names. A layout's colour, frame time and frames are shown and not edited (`ROADMAP.md`, gap 58). |
| Field WLD references layout via LayoutName | Yes | The window names the layout the map's file names and where the client holds it (`Entity\Water\B1_Water.wtr`); a dungeon names none, and the window says so (map 42). 134 fields of four clients name a layout and 10 name none (a test). |
| Multiple maps may share one .wtr | Yes | The window says who else names it: "the 11 other maps that name it". Counted over the client's maps at each opening (57 ms). Of the four clients' 19 layouts, 10 are shared, one by 23 maps (a test). |
| Texture tile size is LE float32 at start of data | Yes | Read so (64 for `B1_Water.wtr`), written so (the staged copy's first four bytes read 40.0, and every byte after them equals the original's, by SHA-256), and the game's own use of those four bytes read from `Game.exe` (0x5d706f). |
| Confirm the layout before editing | Yes | The layout is read whole before anything is made from it: its length must be exactly its header and frames, its tile size a number. All 19 real layouts pass (a test). One that does not read, or is not in the client, refuses the edit with nothing written (tests; no real layout was damaged to see it). |
| 1. Read and validate the referenced WTR | Yes | As above, at the edit and again at the save. |
| 2. Create uniquely named private copy | Yes | Tile size 32 typed on map 18: "18_water.wtr is this map's own layout, made when the map is saved: a copy of B1_Water.wtr with the tile size 32." Saved: the change list gained `Add Data\Entity\Water\18_water.wtr (8208 bytes)`. A name that is taken gives the next (`18_water2.wtr`, seen). Only a name that is the map's own (`<map>_water<n>.wtr`) is ever written. |
| 3. Modify only the verified parameter | Yes | The copy's bytes from 4 on are the original's (same SHA-256); only the four bytes of the tile size differ. |
| 4. Update that map's layout reference | Yes | The map's file names `18_water.wtr` after the edit; nothing else in it changed (a test compares the bytes). |
| 5. Save the map transactionally | Yes | The map and its layout go into the change list as one change (15 rows became 16: one Replace and one Add, one Undo for both), each read again before the list names it and once more through the list. Save as… writes both beside one another (`18.wld`, `18_water2.wtr`, `18.svmap`). |
| 6. Verify new reference after reopening | Yes | The save's message says the map was read again and names the copy; after a reload of the page and after the program was closed and started again, the map names its own layout with the size saved, and the water is drawn with it. |
| 7. Preserve shared original | Yes | `B1_Water.wtr` afterwards: 8,208 bytes, tile size 64, not in the change list, still named by the 11 other maps. |
| 8. Roll back unpublished resources on failure | Yes | A save made to fail at its second file (a folder put where the copy would be written): "world\18.wld was not saved. Its edits are still in this tab.", the change list as it was (16 rows, the same ids), no copy left behind, the tab's two edits still there; with the folder gone the same save went through. |
| Water height where verified | Yes | What was verified is that there is none to set: the game draws the water at height 0, a constant in its code (0x5d9d34), and a layout holds no height. The window says "0, fixed by the game" and offers no field. |
| Water texture tiling | Yes | The tile size typed (32, 80, 12.5): the repeats in the picture follow at once (96, 38.4, 245.76), one edit and one Undo step each; 0 and -5 are refused in words and the field shows the map's value again; "abc" stays in the field with "abc is not a number."; Escape drops what was typed. |
| Water animation preview | Yes | The frames play at the layout's own pace, a frame every 75 ms for its interval of 150 (12.6 pictures a second counted); "Play the water's frames" off holds the first frame. |
| Water visibility | Yes | "Show the water" takes the sheet out of the Studio picture and puts it back. The Game picture has no such switch (`ROADMAP.md`, gap 60). |
| Fog distance | Yes | The file's fog start and end are typed (180 and 420), saved and there after a restart. The window says what was read from the game: Episode 6 reads these two numbers and never uses them, its fog being the player's own choice of 150 to 200, 200 to 300 or 200 to 400. The preview draws any of the three, or the file's numbers. |
| Fog color | Yes | The map's third colour, which the game hands to its fog (0x45b9cc): picked (32, 19, 20 became 48, 80, 112), saved, there after a restart, and the preview's fog takes it. A drag through the picker makes one edit, when the picker is left. |
| Sky texture | Yes | The dome chosen from the client's `Sky` folder (`Sky_A1.bmp`), saved, there after a restart, and drawn. |
| Cloud textures | Yes | The lower sheet chosen (`clouds01_A1.tga`) and the upper set to none, saved, there after a restart, and drawn at heights 1000 and 1100. A dungeon whose file holds no sky names is told so and offered none (map 42); one that holds them takes a name (map 60). |
| Environment preview | Yes | The Studio picture draws the map's water, sky dome, cloud sheets and fog together, each by a switch. The Game picture draws the water, a map's own layout not yet saved included, and no sky (`ROADMAP.md`, gap 60). |
| Separate editor-only preview controls from game-loadable settings | Yes | Three headings: "Water · loaded by the game", "Fog, sky and clouds · loaded by the game" and "Preview · the editor's own, saved in no file". Each preview switch was turned with the edit count watched: none made an edit. |

All twenty-four lines are met by a run. Not run, or not there: the game itself with a map and its own layout saved
(the proof ends at the files and the two pictures); "save the client" into `data.saf` with an added layout; another
episode's client in the program (their layouts and maps were read by tests); the game of any episode but 6, and
Episode 6's shader path for water, were not read (`ROADMAP.md`, gap 57); a layout's colour, frame time and frames
are not edited (gap 58); an own layout that no map names any more stays where it was saved, and a map the change
list adds is not counted among those that share a layout (gap 59); the Game picture has no sky, clouds or preview
switches (gap 60); the dome's shape, the clouds' blending and their staying over the camera are the preview's own,
and a dungeon without sky names cannot be given any (gap 61); the layout's refusals were met in tests only, no real
layout being damaged.

Monsters, NPCs and the server's map file (section 15), as run on 2026-12-19 on the program with an Episode 6
client: map 18 (a field: 84 monster areas when opened, 48 NPCs) and map 48 (a dungeon with walls and a restricted
zone); the runs are in `TEST_RESULTS.md`. It is the server map's 3D page. What the game reads of the file was read
from Episode 6's `Game.exe` (`FORMAT_SPEC.md`, section 21); the server's program was not read.

| The editor must provide | Met? | The run, or what is missing |
|---|---|---|
| Monster spawn markers | Yes | Every monster area of map 18 has a mark over its middle and a name beside it ("Maneating Wolf x3 +1 more"; 87 marks), the same size near and far and in the view from above, hidden beyond 450 steps. A click on a mark chooses its area. A switch ("Spawn marks") and a View-menu line turn them off and on. In the Studio picture and over the Game picture. |
| Monster model previews | Yes | With "Monster models" on, the monsters of each area stand as their own models from the client's tables (wolves, boars), and a monster drawn with its model has no dot; off, they are dots (75 of 214 dots left with models on, 214 off). The models stand in their first frame and are the Studio picture's: the Game picture draws dots (`ROADMAP.md`, gap 65). |
| NPC markers | Yes | Each of map 18's 48 server NPCs has a pin, and a guard its path; the client's 54 NPC rows are a layer of their own. |
| Optional NPC model previews | Yes | A switch of its own, "NPC models": on, the NPCs stand as their models; off, as pins only (photographed both ways). The choice is kept between runs. |
| Named areas | Yes | Map 18's four named areas are drawn as boxes, chosen and read in Details. |
| Portals | Yes | Map 18's two portals are drawn as marks, chosen and read in Details; the server's row and the client's are moved, copied and deleted as one. |
| Spawn zones | Yes | Monster areas and respawn areas are drawn as boxes on the ground, each list with its own colour and switch. |
| Restricted zones | Yes | Map 48 (a dungeon): the one zone of the client's `world\TacticsZone.zon` that names this map is listed under "Restricted zones", drawn as its outline (the square from 0 to 2048) and read in Details (Restricted 2, heights -100 to 500). The server's map file holds no such zone; a zone is edited on its own file's page, not here (`ROADMAP.md`, gap 66). |
| Gameplay region overlays | Yes | Map 48: the server's walls lie over the floors as a red sheet, and Build → Heat lays the monsters per 10 x 10 steps, their level, experience an hour or drops an hour over the ground (0.48 to 33.67 monsters; 0 of 115 areas unknown). |
| Distinguish client WLD from server SVMAP | Yes | The Layers list has two headings, "Client's map · 18.wld" and "Server's map · 18.svmap", and a third for the picture's own switches; the outliner's categories end in "(client)" or "(server)"; Details names the file a row is in; the save line says which half is not saved ("the server map and 2 edits of the client's map"). |
| Add monster spawn | Yes | The "Monster area" tool: a box drawn on the ground became area 86 (87 areas), as high as most of the map's (2), empty; a monster chosen from the client's own monster list and a count typed. With an area chosen first, the new one takes that area's monsters. |
| Move monster spawn | Yes | Dragged with the Move tool (z +33), and two at once by "Move by numbers" (5, 0, 3). |
| Duplicate monster spawn | Yes | The panel's Duplicate (84 areas became 85, the copy one width beside) and Ctrl+D. |
| Delete monster spawn | Yes | The Delete key; two chosen together went as one step (85 to 83) and one Undo brought both back. |
| Edit verified spawn properties | Yes | A monster changed for another by a picker of the client's monster table (Maneating Wolf to Maned Wild Boar, 220); its count typed (4); "abc" typed there kept the field open with "must be a whole number" and changed nothing; a monster added (Wild Boar 103) and removed. |
| Edit spawn boundaries | Yes | "X to" typed (780), and a corner block dragged with the Size tool (806 to 816, 567 to 575). |
| Visualize spawn areas | Yes | Each area is a box on the ground with its mark, name and monsters; the chosen one is drawn over the rest. |
| Multi-selection | Yes | Ctrl+click on two spawns: "2 things chosen"; moved together, deleted together. |
| Undo and redo | Yes | Every edit above was undone and redone, by the menu and by Ctrl+Z and Ctrl+Y. A step that changes both files (an NPC copied, then deleted) goes back and comes again whole, one after another: 49/55, 48/54, 49/55, 48/54 server and client NPCs. |
| Save and reopen | Yes | Saved: the change list took `world\18.svmap` as one Replace. The program closed and started again, the map opened: the saved areas, monsters and counts are there. |
| Preserve unknown sections and unrelated data | Yes | The saved file against the one opened, byte for byte: the 131,108 bytes before the monster areas and the 2,320 after them are the same, 83 of the 84 areas it had are the same, the one edited differs as edited. All 154 server maps of two real clients are written back as their own bytes with a spawn added and taken out of the comparison (a test). The file has no section the reader does not read: every one reads to its last byte. |
| Test new spawn records separately from existing | Yes | Tests of their own: the new area is read back and compared with what was asked, apart from the areas the file had, which must be the file's own bytes; on a made-up map, through the program's save, and on each of the 154 real maps. |
| Truncated save candidate rejected | Yes | A file to save that is cut short, or cut to nothing, is refused by the save itself with nothing staged and the map still unsaved; on each of the 154 real maps too. Met by tests of the program's own save: the program cannot be made to offer a damaged file by hand. |
| Extended save candidate rejected | Yes | A file to save with bytes after its last list is refused the same way, on the made-up map and on the 154 real ones. |
| Corrupted save candidate rejected | Yes | A file to save with a count changed (it no longer reads) and one with a value changed (it reads, as another map) are both refused: the file must read and be, byte for byte, what the edited map writes. A file saved to disk is read again and put back as it was when it is not what was written. |
| Do not guess IDs/respawn fields/offsets | Partly | Nothing the editor writes is guessed: a monster is chosen from the client's own table, the file holds no respawn time and none is offered, and the file's layout up to the end of the monster areas was read from Episode 6's `Game.exe` (`FORMAT_SPEC.md`, section 21). Not proven from a program: that a record's two numbers are a monster and a count (measured: 1,620 of 1,622 numbers are monsters of the client), and the layout and meaning of the four lists after the areas, which the game does not read. The server's program was not read (`ROADMAP.md`, gaps 62 to 64). |

25 of the twenty-six lines are met by a run, and one partly. Not run, or not there: the game's server with a
saved map (the proof ends at the file's bytes and the two pictures); "save the client" into `data.saf` with the
edited server map; another episode's client in the program (its 98 server maps were read and written by a test); a
damaged file to save seen refused in the program's window (tests of the save itself only); the meaning of a
record's two numbers and the lists after the monster areas from a program (`ROADMAP.md`, gaps 62 to 64); models
that move, and models in the Game picture (gap 65); a restricted zone edited on this page (gap 66); names beyond
450 steps, the server's steps by name in the History tab, a press on one of several chosen things keeping the rest
(gaps 67 to 69); a step of both files taken back whole after another edit was made since (gap 70).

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
| 2. Rust technology and architecture | 9 | 18 | 5 | 0 |
| 3. Shaiya file format support | 21 | 0 | 0 | 0 |
| 4. Shaiya data directory | 15 | 0 | 0 | 0 |
| 5. Verified WLD format knowledge | 38 | 4 | 0 | 0 |
| 6. Lossless binary serialization | 37 | 1 | 0 | 0 |
| 7. Unreal-style professional user interface | 21 | 7 | 0 | 3 |
| 8. Camera and viewport | 36 | 5 | 0 | 0 |
| 9. Object manipulation and gizmos | 36 | 4 | 1 | 0 |
| 10. World outliner and details panel | 31 | 5 | 0 | 0 |
| 11. Content browser | 18 | 4 | 0 | 0 |
| 12. Advanced terrain editor | 56 | 1 | 0 | 0 |
| 13. Dungeon editing | 25 | 0 | 0 | 0 |
| 14. Water and environment | 24 | 0 | 0 | 0 |
| 15. Monster, NPC, and SVMAP editor | 25 | 1 | 0 | 0 |
| 16. Effect and animation editor | 27 | 1 | 0 | 0 |
| 17. Advanced world-building features | 37 | 4 | 0 | 0 |
| 18. Advanced editor features | 24 | 0 | 0 | 0 |
| 19. Rendering and performance | 31 | 4 | 1 | 0 |
| 20. Undo, redo, and document history | 23 | 0 | 0 | 0 |
| 21. Quality assurance and regression testing | 27 | 0 | 0 | 0 |
| 22. Development phases | 47 | 5 | 0 | 0 |
| 23. Development rules | 12 | 5 | 0 | 0 |
| 24. First milestone | 16 | 1 | 0 | 0 |
| **All 716 rows** | **636** | **70** | **7** | **3** |

Counted on 2026-12-20, when the last of the 24 sections was closed. Section 22's 52 items were given rows of their
own on that day (664 rows before). The three "unknown" are section 7's (rows no run can settle: taste).

## 1. Product vision

Section 1 names the product in fourteen lines. They restate the sections below, so they have no rows of their own
(section 22, the seven phases, has its rows further down):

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
| Every visible tool performs a real operation; no decorative buttons | UNKNOWN as a whole: not every tool was run. Checked on 2026-12-19: each of the 877 buttons and menu items in the page's source has a handler, and no text says a thing is still to come; the tools of sections 7 to 21 were each run for their own rows and none was for show, and the first milestone's tools were run again in the release build (section 24) |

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
| DDS decode/encode libraries | FOUND | DDS is decoded with `bcdec_rs`, encoded with `intel_tex_2` and its header read and written with `ddsfile` (DXT1, DXT3, DXT5, BC4, BC5, BC7 and the plain forms). Run: the crate's 48 tests with the four real clients' textures pass. `crates/studio-media/Cargo.toml:12`, `crates/studio-media/src/texture/codec.rs:16`, `crates/studio-media/src/texture/legacy_write_tests.rs:217` |
| Tested binary reader/writer | FOUND | Own bounds-checked LE reader, with proptest in studio-base. `crates/studio-base/src/binary.rs:1` |
| BVH or spatial acceleration | FOUND | The Game picture's picker walks a grid of cells over x and z and tries only the things in the cells the ray crosses; the answer is the linear search's on every ray tested (8,000 made-up rays, and 5,760 a view on real maps). Run on a real client: map 1 (65,899 things) from above 101 to 7.9 microseconds a pick, across 169 to 72; map 18 (8,594) 14.8 to 5.9 and 16.6 to 9.0. A grid, not a tree; a model's own triangles are still tried one by one. `crates/studio-worldview/src/pick.rs:150`, `crates/studio-worldview/src/pick_grid_tests.rs:263`, `crates/studio-worldview/src/session.rs:282` |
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
| crate world_generator | PARTIAL | No crate of that name: the rules that lay rows on a map (scatter rules, roads, rivers; section 17) are in the map's edit code and the page. `src-tauri/src/legacy/map_edit_ground.rs:169` |
| crate history | PARTIAL | studio-world keeps saved copies and diffs; undo is in the tab/UI. `crates/studio-world/src/store.rs:1` |
| crate validation | PARTIAL | Checks in src-tauri and studio-world problems, no crate. `crates/studio-world/src/problems.rs:94` |
| crate diagnostics | PARTIAL | tracing logging in the exe only. `src-tauri/src/logging.rs:1` |
| Binary handling independent of renderer | FOUND | studio-art depends on no render crate. `crates/studio-art/Cargo.toml:8` |
| World document independent of UI | PARTIAL | Edits are Rust byte patches, but the edit list lives in the tab. `src-tauri/src/legacy/map_edit.rs:1` |
| Stable internal object identifiers | FOUND | Each row of a map being edited has an identity that outlives the rows added and taken out around it: its place in the file the edits began on, or the edit that added it. Run in the app (section 6, "Stable record identities"). It lives for the tab's edits and is not written into the game's file (`QUESTIONS.md`, 13). `src-tauri/src/legacy/map_ids.rs:18` |
| Native Windows x64 desktop program | FOUND | Tauri exe; worldview/view crates are Windows-only. `src-tauri/Cargo.toml:1` |

## 3. Shaiya file format support

| Requirement | State | Evidence |
|---|---|---|
| .wld | FOUND | Reader and writer (byte patch). `crates/studio-art/src/legacy/world.rs:56`, `world_write.rs:422` |
| .dg | FOUND | Reader and writer (`Doc::write`). `crates/studio-art/src/legacy/dungeon_write.rs:221` |
| .smod | FOUND | Read, made from a GLB or OBJ (section 11), and a read one is written again: its sphere and boxes, a mesh's positions, normals, colours and texture coordinates, and a mesh's texture name; counts, faces and the collision are kept byte for byte. Run on the four real clients: 9,271 models copied byte for byte, 9,270 with a vertex moved and a texture renamed and put back; the 5 the reader refuses are never copied. No panel edits a read model yet (`ROADMAP.md`). `crates/studio-art/src/legacy/smod_write.rs:585`, `crates/studio-art/src/legacy/smod_write_real_tests.rs:283`, `crates/studio-world/src/model_import.rs:137` |
| .3do | FOUND | Reader and writer, writer reached from GLB import. `crates/studio-art/src/legacy/mesh_write.rs:163` |
| .3dc | FOUND | Reader and writer. `crates/studio-art/src/legacy/mesh_write.rs:121` |
| .ani | FOUND | Reader and writer. `crates/studio-art/src/legacy/ani_write.rs:28` |
| .mani | FOUND | Read (a moving building's motion plays in the map pictures, section 16) and written: every field of the 108-byte record, the rest of the file kept. Run on the four real clients: 207 motions written back byte for byte, and changed in the changed field's bytes alone. No panel edits a motion yet: the writer is reached from tests only (`ROADMAP.md`). `crates/studio-art/src/legacy/mani_write.rs:171`, `crates/studio-art/src/legacy/mani_write_real_tests.rs:25` |
| .vani | FOUND | Read (every frame plays, section 16) and written: a mesh's texture name and its other own values, frames kept. Run on the four real clients: 471 files of 919 meshes copied byte for byte and changed in their own bytes alone. No panel edits one yet (`ROADMAP.md`). `crates/studio-art/src/legacy/vani_write.rs:376`, `crates/studio-art/src/legacy/vani_write_real_tests.rs:160` |
| .eft | FOUND | Reader and writer (EFT/EF2/EF3). `crates/studio-art/src/legacy/effect_write.rs:90` |
| .wtr | FOUND | Read whole and written: tile size, colour, frame time, a frame's name, a frame added after the last and the last taken away, each changing its own bytes alone, into a map's own copy of a layout. Run in the app on map 18's own layout: colour, frame time, frame 2's name and a 33rd frame set in World > Water and environment, saved, and the staged file read byte by byte (`TEST_RESULTS.md`). `crates/studio-art/src/legacy/water_write.rs:110`, `src-tauri/src/legacy/map_edit_water.rs:469`, `src/features/servermap/water/WaterPanel.tsx:193` |
| .svmap | FOUND | Run (section 15). Reader and writer, floats kept by bits; a file to save is checked byte for byte before it is staged. `crates/studio-tables/src/world/svmap.rs:265`, `crates/studio-tables/src/tables/server_map.rs:483` |
| .dds | FOUND | Reader and writer (DXT1/3/5 etc). `crates/studio-media/src/texture/legacy_write.rs:125` |
| .tga | FOUND | Reader and writer (kept in its own form). `crates/studio-media/src/texture/legacy_write.rs:57` |
| .sah | FOUND | Reader and writer. `crates/studio-sah/src/sah/write.rs:10` |
| .saf | FOUND | Reader; writer appends new files and saves with journal. `crates/studio-sah/src/sah/edit.rs:2` |
| .sdata | FOUND | Reader and writer per episode. `crates/studio-tables/src/sdata/file.rs:186` |
| Investigate formats for supplied client | FOUND | Readers cite game code addresses. `crates/studio-art/src/legacy/world.rs:147` |
| Layouts from files/public specs, none invented | FOUND | Addresses cited per field. `crates/studio-art/src/legacy/world.rs:345` |
| Explicit format profiles per episode | FOUND | Two named profiles, Episodes 4 to 6 and Episode 8, by the number in the client's index; each says its rule for the four formats the two read differently (`data.sah`, `.wld`, `.smod`, a character's clips), and the reader's `.wld` difference is tested against the list. The client's Inspector names the profile and lists the rules. No profile for a modified client: no difference was verified in one (`QUESTIONS.md`, 13). `crates/studio-art/src/legacy/profile.rs:14`, `crates/studio-art/src/legacy/profile_tests.rs:33`, `src/features/Inspector.tsx:91` |
| Prioritize extracted Data folders | FOUND | An extracted folder opens as its client and is the source a save writes into, file by file, with what each save replaced kept; a `data.sah` client is read and written too. Run in the app: a folder holding only `world\\18.wld` and two copies was opened, its map edited, proven and saved into the folder's change list (section 6, step 5). `crates/studio-sah/src/archive/extracted.rs:121`, `src-tauri/src/legacy/folder_facts.rs:42` |
| Read-only archive as extra source | FOUND | data.sah/data.saf opened read only; also data.spk. `src-tauri/src/commands/legacy_open.rs:1` |

## 4. Shaiya data directory

| Requirement | State | Evidence |
|---|---|---|
| User selects Data folder manually | FOUND | Opens a client or folder, remembered as a place. `src-tauri/src/commands/legacy_open.rs:1` |
| Build asset index from directories | FOUND | Every open client is indexed by the folder the game reads each kind of file from, 21 kinds. Run in the app on the Episode 6 client: 40,122 files, 35,061 of them in those folders (world 214, dungeon 649, field 633, building 545, shape 1,456, tree 387, grass 278, terrain detail 125, effect 4,413, character 12,326, monster 6,489, NPC 1,812, music 52). Check client shows the folders as a table before its check runs. `crates/studio-sah/src/archive/assets.rs:196`, `src/features/legacy/ClientCheck.tsx:105` |
| Discover directory variations | FOUND | The index takes each folder as the client spells it, under a root `data` folder or not, and keeps every spelling with its files. Run in the app: the Episode 6 client spells `Sound\Back` as `Sound\back` and `World\Dungeon` as `world\dungeon`, and Check client's table says so; in a folder made for it, `WORLD` and `terrain\DETAIL` were found as the world and terrain detail folders. Tested with two spellings of one folder in one client. `crates/studio-sah/src/archive/assets.rs:240`, `src-tauri/src/commands/legacy_assets_tests.rs:65` |
| Case-insensitive asset resolution | FOUND | A name is found whatever its letter case, in its folder whatever that folder's. Run in the app: map 18's `R1_Grass.tga` was found as `terrain\DETAIL\r1_grass.DDS`. Letters outside ASCII are compared as they are (`ROADMAP.md`, gap 102). `crates/studio-sah/src/archive/assets.rs:256` |
| Resolve by category and expected path | FOUND | One lookup by kind and name gives the file at that kind's path and no other. The 3D view, the map's drawing, the missing report, Check client and the dependency list ask it for terrain textures; music, sounds and effect files are looked for at their own paths. `crates/studio-sah/src/archive/assets.rs:256`, `src-tauri/src/commands/legacy_map_draw.rs:268` |
| Unrelated-folder texture never satisfies terrain | FOUND | The fallback to the same file name anywhere in the client is gone for terrain. Run in the app: with `R1_Rock.dds` only in `Entity\Texture`, map 18's report says `Terrain\Detail\R1_Rock.dds` is not in the client and names the file standing at `Entity\Texture`, where the game does not read a terrain texture. Tested in the scene reader and in Check client. `crates/studio-worldview/src/scene.rs:214`, `src-tauri/src/legacy/check_assets_tests.rs:77` |
| Missing asset reports | FOUND | A map's report lists the models, model textures, effect sequences, terrain textures, music and sounds it names that the client lacks, with the rows that name them, and copies as text; Check client flags the maps whose terrain names a missing texture. Run in the app: map 18 on the Episode 6 client has nothing missing; the same map in a folder with only its world file lists 6 terrain textures by slot. Music is looked for in `Sound\Music` and sounds in `Sound\Back`, where all four sample clients keep them (before this the report missed map 18's music). The report is not asked again when the client's files change under it (`ROADMAP.md`, gap 102). `src/features/servermap/library/MissingReport.tsx:64`, `src/features/servermap/atmosphere/atmosphere.ts:137` |
| Duplicate filename detection | FOUND | The index finds every file name that stands in more than one folder. Run in the app on the Episode 6 client: 2,317 names, 253 of them with a file in a folder a map's files are read from; Check client lists those 552 files, terrain textures first, each with where its namesakes stand, counted apart from the flags and never as damage. The list is held to 2,000 files and five namesakes a file. `crates/studio-sah/src/archive/assets.rs:286`, `src-tauri/src/legacy/check.rs:166` |
| Asset dependency tracking | FOUND | The Dependencies window lists what a map needs: each model with its textures, and beside the models its terrain textures by slot, its effect file with the textures and meshes its effect rows draw with, its music and its sounds, each with whether the client has it. Run in the app on map 18: 40 files beside its models (6 terrain textures, the effect file with 15 textures and 1 mesh, 2 music, 15 sounds), all there, answered in 14 ms. An effect file the client lacks is said as not there. Table rows to files are tracked as before. `src-tauri/src/commands/legacy_art_map.rs:229`, `src/features/servermap/proof/DependsPanel.tsx:57` |
| Asset thumbnails | FOUND | Model thumbnails cached by SHA-256; none for textures. `src/features/servermap/library/thumbs.ts:1` |
| Background indexing | FOUND | The index is made on a thread of its own as the client opens, and a caller that asks first waits for that one build. Run in the app: the Episode 5 client (24,628 files) opened in 27 ms and its index answered in 4 ms when first asked. Check client's own reading of every file runs as a job with progress and Cancel. `src-tauri/src/commands/legacy_assets.rs:38`, `src-tauri/src/commands/legacy_assets_tests.rs:51` |
| Automatic cache invalidation | FOUND | The index and the library's counts are kept by client and index SHA-256, and read again once the client's change list was written (a file staged, undone, saved) or a client was saved or closed. Tested by staging a change. Thumbnails stay keyed by SHA-256. `src-tauri/src/legacy/per_client.rs:67`, `src-tauri/src/commands/legacy_assets_tests.rs:28` |
| Progressive asset loading | FOUND | The 3D view shows the ground first and reads the models after, four at a time, each file once. Run in the app on map 18: the status went 0, 6, 14, 32, 56, 88, 116, 138 of 142 models while the view was up. Files the client lacks are skipped and counted. `src/features/servermap/clientScene.ts:198`, `src/features/servermap/MapStage.tsx:573` |
| Multiple independent client profiles | FOUND | Each client is a place; world data kept per client. `src-tauri/src/commands/world_store.rs:3` |
| Incomplete Data folder never deletes assets/placements | FOUND | Missing files are skipped and counted, never fatal, and the rows that name them stay. Run in the app: map 18 opened from a folder holding only its world file (6 terrain textures, 3 music and 18 sounds missing) keeps all its rows (198, 189, 242, 298, 817 and 6,847 placements, 26 effects, 57 NPCs) and is not read-only. `crates/studio-worldview/src/scene.rs:214` |

## 5. Verified WLD format knowledge

| Requirement | State | Evidence |
|---|---|---|
| Field signature 46 4C 44 00 | FOUND | Reader agrees (0x0044_4c46 = FLD\0). `crates/studio-art/src/legacy/world.rs:156` |
| Dungeon signature 44 55 4E 00 | FOUND | Reader agrees (0x004e_5544 = DUN\0). `crates/studio-art/src/legacy/world.rs:156` |
| Valid dungeon may have zero placements | FOUND | Tested: a 688-byte dungeon with every count 0 reads, under any name. `crates/studio-art/src/legacy/world/tests.rs:313` |
| Login2.wld 688 bytes, DUN_LOGIN_N.dg | FOUND | Run on the four real clients: every `Login2.wld` (4 found) is 688 bytes, a dungeon by its signature, naming `DUN_LOGIN_N.dg`; the sweep asserts it and that at least one was found. A made-up 688-byte one is tested beside it. `crates/studio-art/src/legacy/world/real_tests.rs:62`, `crates/studio-art/src/legacy/world/tests.rs:313` |
| Detect signature before heuristics | FOUND | The first bytes decide before the name: `FLD`/`FL2` or `DUN` is a map whatever it is called, and the format list knows it the same way. Run in the app: `world\18.old`, a copy of map 18, is listed as "legacy-wld / known by its first bytes", opens as a map on a double click, and its Edit view changed a value. `crates/studio-art/src/legacy/world.rs:52`, `crates/studio-formats/src/registry.rs:155`, `src/features/legacy/openFile.ts:39` |
| Reject invalid layouts safely | FOUND | Refused with words, nothing changed. `crates/studio-art/src/legacy/world.rs:157` |
| GridSize = MapSize/2 + 1 | FOUND | Matches. `crates/studio-art/src/legacy/world.rs:264` |
| Heights little-endian u16 | FOUND | Matches. `crates/studio-art/src/legacy/world.rs:270` |
| HeightSampleCount = GridSize squared | FOUND | Matches. `crates/studio-art/src/legacy/world.rs:265` |
| HeightDataBytes = count * 2 | FOUND | Matches (heights then u8 materials). `crates/studio-art/src/legacy/world.rs:267` |
| WorldY = Raw * 0.02 - 200 | FOUND | Matches. `crates/studio-worldfiles/src/world/scene/world.rs:349` |
| Inverse with finite and u16 validation | FOUND | A level is stored as its rounded step only when it is finite and between -200 and 1110.7; any other is refused, never rounded or clamped into the range: a level half a step outside is outside, a brush stroke that would leave the range is refused with the height it would give, and a road or river whose bed would leave it is refused with the sample where. Tested. `crates/studio-art/src/legacy/world_write/ground.rs:120`, `crates/studio-art/src/legacy/world_write/ground_tests.rs:139` |
| Raw 0/10000/15000 examples | FOUND | Follow from the formula; no example test read. `crates/studio-worldfiles/src/world/scene/world.rs:349` |
| X,Z horizontal; Y vertical | FOUND | Rows along +z, columns +x. `crates/studio-worldfiles/src/world/scene/world.rs:334` |
| GridSpacing = MapSize/(GridSize-1) | FOUND | Constant 2.0, which equals it. `crates/studio-worldfiles/src/world/scene/world.rs:342` |
| GridIndex = Z*GridSize + X | FOUND | Row-major, row along z. `crates/studio-worldfiles/src/world/scene/world.rs:334` |
| Header+terrain = 8 + heights + texture map | FOUND | 4 sig + 4 extent + 2n + n bytes. `crates/studio-art/src/legacy/world.rs:267` |
| Dungeon records right after signature | FOUND | Reads 256-byte layout name straight after. `crates/studio-art/src/legacy/world.rs:163` |
| Verify texture-grid encoding before write | FOUND | One byte a sample, and a slot of 8 or more is refused where it would change a sample: the game draws only slots under 8 (Episode 6 `Game.exe` 0x5db5d0, `FORMAT_SPEC.md`); one a file already holds stays as it is. Run in the app on map 18: painting slot 10 was refused ("The game draws only a field's first 8 ground slots: slot 10 would leave a hole in the ground"). For the other episodes the limit of 8 is not read from their game. `crates/studio-art/src/legacy/world_write/ground.rs:112`, `crates/studio-art/src/legacy/world_write/ground_tests.rs:109` |
| 38-item record order, as a whole | FOUND | Reader order matches, with exceptions in the rows below. `crates/studio-art/src/legacy/world.rs:146` |
| Item 1 header/terrain or signature | FOUND | Handled. `crates/studio-art/src/legacy/world.rs:154` |
| Item 2 terrain layers (fields) | FOUND | Handled, 1-255 layers. `crates/studio-art/src/legacy/world.rs:277` |
| Item 3 LayoutName | FOUND | As the game reads it: a dungeon's layout name follows its signature (the 4 real `Login2.wld` name `DUN_LOGIN_N.dg`, asserted); a field has no such name there, its water layout's name follows its ground layers. `crates/studio-art/src/legacy/world.rs:235` |
| Items 4-17 asset/instance lists | FOUND | Seven lists: building, shape, tree, grass, two VAni, dungeon. `crates/studio-worldfiles/src/world/scene/world.rs:203` |
| Items 18-21 MANI, effect file, effects | FOUND | Handled. `crates/studio-art/src/legacy/world.rs:388` |
| Item 22 twelve bytes | PARTIAL | Not decoded (Episode 8 has three lists there): what they mean needs the game's code. Kept byte for byte, and a save is now refused if one of them differs from the file before the edit ("a byte the studio does not read changed"). `crates/studio-art/src/legacy/world_write/proof.rs:186` |
| Items 23-24 objects | FOUND | Handled; rows with a bad model index are skipped from view only. `crates/studio-art/src/legacy/world.rs:464` |
| Items 25-29 music/sound/zones | FOUND | Handled in the spec's order. `crates/studio-art/src/legacy/world.rs:484` |
| Item 30 MonsterRestrictedZones | PARTIAL | The 28-byte records are passed over, not decoded: their fields need the game's code. Kept byte for byte, checked by every save. `crates/studio-art/src/legacy/world_write/proof.rs:186` |
| Item 31 PortalInstances | FOUND | Decoded. `crates/studio-art/src/legacy/world.rs:422` |
| Item 32 SpawnInstances | PARTIAL | Total and 36-byte groups shown as nine words a group, their meaning not decoded (needs the game's code). Kept byte for byte, checked by every save. `crates/studio-art/src/legacy/world_write/proof.rs:186` |
| Item 33 NamedAreaInstances | FOUND | Decoded; second 256 field skipped. `crates/studio-art/src/legacy/world.rs:529` |
| Item 34 NpcInstances | FOUND | Type, id, position, the four bytes at 20 (the game passes over them; shown as the facing the studio writes there) and each NPC's patrol points are decoded. Run in the app on map 18: 54 NPCs, 23 with patrol points, the first facing 2.178. `crates/studio-art/src/legacy/world.rs:635`, `src/features/world/mapModel.ts:816` |
| Items 35-37 sky/cloud names (fields only) | FOUND | As the game reads them: a field always holds the three names before its colours; a dungeon holds them only when bytes follow its fog (`FORMAT_SPEC.md`). `crates/studio-art/src/legacy/world.rs:537` |
| Item 38 footer and trailing data | FOUND | Colours and fog are read. A map with bytes after its last list is no longer refused: it opens to look at, with the reason, is never edited, and its bytes stay as they are. Run in the app: map 18 with 7 bytes added opened with Map, 3D and Environment and no Edit, the note and the Read-only badge saying "This map holds 7 bytes after its last list…"; an edit sent anyway was refused with the same words. What the game does with such bytes is not known. `crates/studio-art/src/legacy/world.rs:188`, `crates/studio-art/src/legacy/world/tests.rs:409` |
| Lists have four-byte counts | FOUND | Matches; each held to a limit and bytes left. `crates/studio-art/src/legacy/smod.rs:28` |
| Names are 256-byte records | FOUND | Matches. `crates/studio-art/src/legacy/world.rs:230` |
| Layer: TextureFileName 256 bytes | FOUND | Matches. `crates/studio-art/src/legacy/world.rs:282` |
| Layer: LayerTileSize float32 | FOUND | Matches. `crates/studio-art/src/legacy/world.rs:284` |
| Layer: WalkSoundFileName 256 bytes | PARTIAL | Read and kept as a 256-byte name, shown as "Footstep reference". That the game plays it as the walking sound is not proven: no game code was read for it. `crates/studio-art/src/legacy/world.rs:362` |
| Determine missing details before writes | FOUND | Writes only files its reader accepts, and re-reads each result. `crates/studio-art/src/legacy/world_write.rs:217` |
| Validate counts, offsets, allocations | FOUND | Every count checked against bytes left. `crates/studio-art/src/legacy/smod.rs:28` |

## 6. Lossless binary serialization

| Requirement | State | Evidence |
|---|---|---|
| Lossless document model | FOUND | The file's own bytes are the document: an edit patches them in place, each row has an identity for the tab's session, the tab keeps the file it began on, and every save proves each edit against the file before it. No record is ever written again from parsed values. `crates/studio-art/src/legacy/world_write/proof.rs:186`, `src-tauri/src/legacy/map_ids.rs:18` |
| Retain original complete file bytes | FOUND | Edited bytes kept; each saved copy kept by SHA. `crates/studio-world/src/store.rs:195` |
| Retain original record bytes | FOUND | Each edit keeps the SHA-256 of its row's whole bytes, those no column names too (an NPC's bytes 20 to 23 changed under an edit refuse it: tested), and the tab keeps the file its edits began on, so every row's first bytes are there by its identity. `src-tauri/src/legacy/map_held.rs:77`, `src-tauri/src/legacy/map_edit_more_tests.rs:342` |
| Retain original parsed field values | FOUND | Each value set and each rename keeps what it took the place of (`was`), said in the edit list and in a refusal (`X "7" (was "2")`), and the Edit view gets, row by row, what the file holds (`asRead`). Run in the app: a typed X showed "333.5 (the file holds "789.08844")". `src-tauri/src/legacy/map_held.rs:243`, `src/lib/legacy/mapEditApi.ts:96` |
| Stable record identities | FOUND | A row the file held is known by its place in the file the edits began on, whatever was added or taken out before it since; a row an edit added by that edit; a rule's rows by the rule. Run in the app on map 18: after two rows were taken out and one added, the rows were "2", "3", "4"… and "+4.0", and row 3 showed the file's own row 5 beside it. The identities live for the tab's edits, not in the file, and an added row's changes when an earlier edit is undone. `src-tauri/src/legacy/map_ids.rs:94`, `src-tauri/src/legacy/map_ids_tests.rs:41` |
| Retain unknown fields | FOUND | Unread spans stay as bytes. `crates/studio-art/src/legacy/world.rs:417` |
| Retain string padding | FOUND | Same name keeps its slot and bytes after the NUL. `crates/studio-art/src/legacy/world_write.rs:298` |
| Retain original encoding | FOUND | Names kept as raw bytes, not text. `crates/studio-art/src/legacy/world.rs:229` |
| Retain trailing bytes | FOUND | A map with bytes after its last list opens read only; nothing is written to it, so the bytes stay. See "Item 38" in section 5 for the run. `crates/studio-art/src/legacy/world.rs:163` |
| Retain record ordering | FOUND | Name lists keep order; new names go last. `crates/studio-art/src/legacy/world_write.rs:7` |
| Retain asset references | FOUND | Indices never move. `crates/studio-art/src/legacy/world_write.rs:6` |
| No-change save is byte-identical | FOUND | Unchanged copy returns false, nothing saved. `crates/studio-art/src/legacy/world_write.rs:223` |
| Numeric change edits only that field | FOUND | Writes only that field's bytes. `crates/studio-art/src/legacy/world_write.rs:312` |
| Insert/delete/reorder keeps unknown bytes | PARTIAL | Rows are added after the last and taken out (a placement, effect, sound zone or named box anywhere; a portal, NPC or ladder only the last, as the server pairs them by row), and the save proves that every row that stays is the same bytes in the same order. The save also proves which rows went (by their numbers before the edit), that the list holds exactly as many more rows and names as the edit adds, and that each added row and name holds what the edit set, byte for byte. Run in the app: 19 edits of every kind on map 18 proven and staged in 205 ms. No reorder: no list is proven free to be reordered. The NPC remove from the middle is written and tested but not offered (`QUESTIONS.md`). `crates/studio-art/src/legacy/world_write/proof.rs:70` |
| No padding restore by stale offsets | FOUND | Every edit walks the file's offsets afresh. `crates/studio-art/src/legacy/world_write.rs:422` |
| Track original bytes by record identity | FOUND | By the row's identity the view gives what the file holds for it, and each edit holds its row's whole-bytes SHA-256; an edit whose row holds other bytes is refused, never written to another row. `src-tauri/src/legacy/map_edit.rs:246`, `src-tauri/src/legacy/map_held.rs:64` |
| Fixed strings keep padding after NUL | FOUND | Same name leaves slot untouched. `crates/studio-art/src/legacy/world_write.rs:298` |
| Prove reconstruction before structural writes | FOUND | Before any edit that adds or takes out rows, every byte of the file must be in exactly one known part (heights, slots, layers, each list's count and rows, each name slot, and the bytes between); else the edit is refused and values can still be set. Tested with a file cut short. `src-tauri/src/legacy/map_proof.rs:42`, `crates/studio-art/src/legacy/world_write/proof.rs:175` |
| Unsafe layout opens read-only with reason | FOUND | Two layouts open to look at and are never edited, each with its reason on the page and on the Read-only badge: a map with bytes after its last list, and one whose spawn counts do not fit. A file the reader cannot walk at all (cut short, another signature) is refused in words: there is nothing to show. `crates/studio-art/src/legacy/world.rs:69`, `src/features/legacy/LegacyMap.tsx:125` |
| Step 1 capture document revision | FOUND | SHA-256 of bytes compared with the edit's base. `src-tauri/src/legacy/map_edit.rs:516` |
| Step 2 serialize into staging file | FOUND | Both saves write `<file>.<random>.saving` beside the target (`written`), the change list's as `<n>.part`. `crates/studio-sah/src/archive/extract.rs` |
| Step 3 flush staging file | FOUND | `sync_all` before rename (`written`). `crates/studio-sah/src/archive/extract.rs` |
| Step 4 reopen via independent read path | FOUND | The temporary file is read from the disk, compared with the edited bytes and read by the studio's and the client's reader (`staged` in `write_checked`, `map_edit::reads`), before any backup is touched. `crates/studio-sah/src/archive/extract.rs` |
| Step 5 validate counts and asset refs | FOUND | The save checks, edit by edit, that each list holds exactly the rows it held plus those added (or an ordered rest of them after a remove), and that no new row names a file past its list's names. A model the client lacks stays a warning, as the owner's rule is that nothing unresolved is ever dropped. Run in the app: eight edits of map 18 (a move, two removes, an add, a new NPC, an NPC's id, a raise with places following, a road) were proven and saved in 116 ms; the staged copy is 12 bytes shorter, as two 40-byte rows out, one in and a 28-byte NPC make it. `src-tauri/src/legacy/map_proof.rs:63` |
| Step 6 verify edited values vs intended | FOUND | Each value an edit set is read back from the file after it and must be the bytes of what was typed (a number as the format stores it, a text in the client's code page); tested with a value said to be another. `crates/studio-art/src/legacy/world_write/proof.rs:363`, `src-tauri/src/legacy/map_proof_tests.rs:90` |
| Step 7 verify untouched records/unknown bytes | FOUND | Against the file just before each edit: every byte no list names, every row and name the edit does not own, and the ground it does not own must be the same, else the save stops with "Edit N did not pass the check a save makes of every edit" and nothing is written. Tested for every kind of edit the tab keeps, and for a byte changed beside a right edit. `src-tauri/src/legacy/map_proof_tests.rs:43`, `src-tauri/src/legacy/map_edit.rs:588` |
| Step 8 create/preserve original backup | FOUND | A map save keeps `.orig` once and `.bak` each time (`keep_backups`); "save the client" as before: old index kept as `.before-<time>`. `crates/studio-sah/src/archive/extract.rs` |
| Step 9 replace destination safely | FOUND | Rename-into-place, tried 5 times (`persist`, `retried`); index via `data.sah.new`. `crates/studio-sah/src/archive/extract.rs` |
| Step 10 reopen and verify published result | FOUND | A saved map is read again in its place and checked; one staged is read back through the list, which is written as it was again when that fails (`put`, `stage_held`, `changes::commit_read`). `src-tauri/src/legacy/map_edit.rs` |
| Step 11 update saved revision | FOUND | After a save into the list the tab reads the file anew and its edits begin on that reading (`afterSave`, then `load`); seen in the run: the next save's base was the staged copy's SHA-256. `src/features/legacy/LegacyMapEdit.tsx` |
| Keep .orig pristine backup | FOUND | `<file>.orig`, written only when none is there (`keep_backups`). For a .wld save only. `crates/studio-sah/src/archive/extract.rs` |
| Keep .bak of previous version | FOUND | `<file>.bak` for a .wld save (`keep_backups`), put back when the save fails; table files (incl. .svmap) as before. `crates/studio-sah/src/archive/extract.rs` |
| Separate crash-recovery data | FOUND | Section 18's: a map tab's unsaved edits of both halves are written to the studio's own folder of the map and offered after a crash (run there, the studio killed twice); a save that did not end is offered at the next start. Not kept: edits made in a `.wld`'s own tab (gap 94). `crates/studio-world/src/unsaved.rs:128`, `src-tauri/src/legacy/map_edit_left.rs:36` |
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
| X, Y, Z handles | FOUND | Three arrows, along the world's or the place's own directions; run. `src/features/legacy/gizmo3d.ts:72` |
| XY, XZ, YZ plane handles | FOUND | Three squares; inside a square the square is meant unless the pointer is right on an arrow; run. `src/features/legacy/gizmo3d.ts:72` |
| Free movement | FOUND | The middle: a move in the plane facing the camera; run. `src/features/legacy/gizmo3d.ts:125` |
| Surface-constrained movement | PARTIAL | "On the ground": the middle and the ground's square follow the floor under the pointer, the height over it kept. The floor of a field only: not other models' faces, and a dungeon has no floor. `src/features/legacy/gizmo3d.ts:158` |
| Local and world coordinates | FOUND | World / Local in the bar and the Edit menu; run. `src/features/legacy/turn3d.ts:96` |
| Grid snapping | FOUND | Snap, or Ctrl in a drag; the grid chosen or typed (0.1 to 10 presets), kept between runs; run. `src/features/servermap/tools/transform.ts:30` |
| Numeric position input | FOUND | Typed x, y, z in the card; run on a field map, not on a dungeon. `src/features/servermap/ClientCard.tsx:76` |
| Relative position input | FOUND | "By" x, y, z and Move, for one or many, along the handles' directions; run. `src/features/servermap/tools/useMapTools.ts:477` |
| X, Y, Z rotation rings | FOUND | Three rings; run. `src/features/legacy/gizmo3d.ts:54` |
| Yaw, pitch, roll | FOUND | Rings, and Yaw, Pitch and Roll typed in the card; run. `src/features/legacy/turn3d.ts:101` |
| Local and world rotation | FOUND | The rings stand along the world's or the place's own directions; run. `src/features/legacy/turn3d.ts:96` |
| Configurable rotation increments | FOUND | An angle chosen or typed, kept between runs; run. `src/features/servermap/tools/transform.ts:30` |
| 1/5/15/30/45/90-degree presets | FOUND | Each run with the `]` key. `src/features/servermap/tools/transform.ts:23` |
| Quaternion-based interactive manipulation | FOUND | A ring's drag is a turn about an axis, made and joined as quaternions; forward and up stay at a right angle; run and tested. `src/features/legacy/turn3d.ts:41` |
| Accurate conversion to the WLD rotation representation | FOUND | The turned forward and up are written as the row's six f32 cells, their stored lengths kept; a saved file differed in those cells only, and the game's loader drew the same leaning building; run. `src/features/legacy/turn3d.ts:64` |
| Preserve original basis unless rotation edited | FOUND | Only cells whose f32 changes are written; a move left forward and up as stored; run. `src/features/legacy/move3d.ts:86` |
| Do not normalize or repair all placements automatically | FOUND | A row with no usable basis stays as stored and is only warned about; a turn keeps stored lengths; run and tested. `src/features/legacy/turn3d.ts:80` |
| Explicit undoable repair action for invalid bases | FOUND | "Repair rotation" in the card of such a row: one edit, undone by Ctrl+Z; run. `src/features/servermap/ClientCard.tsx:103` |
| No scale property made from rotation vectors | FOUND | No scale handle or field; turns keep the stored lengths (tested); the Size tool says models do not grow. `src/features/servermap/tools/ToolRow.tsx:29` |
| Persistent scaling only where format supports it | PARTIAL | No instance of a known `.wld` list has a scale, so none is offered; the Size tool changes only sizes the files store (an area's corners, a sound's radius). Not run again in this part. |
| Separate scaled-copy workflow after confirmation | NOT FOUND | Not built; the specification says such a workflow "may" exist (`QUESTIONS.md`, question 5). |
| Ctrl-click selection | FOUND | Toggles a thing, both halves; run. `src/features/servermap/tools/useMapTools.ts:184` |
| Shift selection | FOUND | Shift-click and Shift with a box or a line add and never take out; run. `src/features/servermap/tools/useMapTools.ts:824` |
| Rectangle selection by projected object bounds | FOUND | A model's eight corners on the screen; a mark's point for things with no model; run. `src/features/servermap/tools/selection.ts:44` |
| Lasso selection | FOUND | A line drawn round things (the Lasso switch); run. `src/features/servermap/tools/selection.ts:63` |
| Select similar objects | FOUND | "Choose all like this": the same model, or the same list; run (83 of one stone). `src/features/servermap/tools/useMapTools.ts:712` |
| Select by asset name | FOUND | A part of a model's file name typed; run. `src/features/servermap/tools/selection.ts:80` |
| Select by object category | FOUND | "All of a kind", each kind with its count; run. `src/features/servermap/tools/selection.ts:93` |
| Select within radius | FOUND | Within so many steps of what is chosen (or of the pivot); run. `src/features/servermap/tools/selection.ts:96` |
| Invert selection | FOUND | Run. `src/features/servermap/tools/useMapTools.ts:532` |
| Hide and isolate | FOUND | Hide, Isolate, Show all; a hidden thing is not drawn, picked or chosen by a rule. Kept for the session, by row number; let go when rows are added or taken out. Run. `src/features/servermap/tools/useMapTools.ts:540` |
| Lock selection | FOUND | Lock, Unlock all; a locked thing and its other half are not chosen or changed. Kept as hidden things are. Run. `src/features/servermap/tools/useMapTools.ts:557` |
| Group transformation | FOUND | One set of handles for many: move and turn as one undo step, copies with Alt. No scale (the formats have none). Server rows keep to the ground and turn about the vertical only. Run. `src/features/servermap/tools/useGroupGizmo.ts:30` |
| Shared and individual pivots | FOUND | "Shared" (the middle) and "Each its own"; run. `src/features/servermap/tools/transform.ts:41` |
| Custom pivot | FOUND | "Set on the ground" and a click; stays until cleared; run. `src/features/servermap/tools/useMapTools.ts:381` |
| Align and distribute objects | FOUND | Least, Middle, Most and Spread along a chosen axis; run but for Most. `src/features/servermap/tools/transform.ts:61` |
| Snap to ground | FOUND | End for one place, "To ground" for many as one step; run. `src/features/servermap/tools/useMapTools.ts:503` |
| Snap to surface normal | PARTIAL | "To slope": the up of each place along the ground's normal under it. A field's ground only, not other models' faces. Run. `src/features/legacy/turn3d.ts:136` |
| Accurate ray-to-mesh picking with spatial acceleration | PARTIAL | Studio: a click is tried against the placed models' triangles, found through a grid of 16-step cells; run. Not for thinned grass or a dungeon's layout model; the Game picture has its own pick. `src/features/servermap/modelPick.ts:145` |
| A single mouse drag = one undo operation | FOUND | One place: one edit. Many: one step of each half; run, also with keys pressed during the drag. `src/features/servermap/tools/useGroupGizmo.ts:84` |
| Escape restores state before the drag | FOUND | Escape, a lost pointer or a lost window end a drag with nothing written; run. `src/features/servermap/tools/useGroupGizmo.ts:102` |

## 10. World outliner and details panel

| Requirement | State | Evidence |
|---|---|---|
| Virtualized World Outliner, 100,000+ placements | FOUND | Run 2026-12-20 on a map file of 100,000 placements (100,283 things with its server map): 16 lines in the page, a search in 6 to 21 ms, a scroll's longest frame 13.8 ms; a Shift range stops at 20,000 and says so (`TEST_RESULTS.md`, "The World Outliner at 100,000 placements"). Above the format's 100,000 only made-up rows were run (150,000). `src/features/servermap/PlaceList.tsx:115`, `tests/harness/outlinerLoad.tsx:1` |
| Organize by Buildings | FOUND | The placement list of kind building; run. `src/features/servermap/placeLines.ts:25` |
| Organize by Shapes | FOUND | Kind shape; run. `src/features/servermap/placeLines.ts:25` |
| Organize by Objects | FOUND | The client's objects layer; run. `src/features/servermap/placeLines.ts:30` |
| Organize by Trees | FOUND | Kind tree; run. `src/features/servermap/placeLines.ts:25` |
| Organize by Grass | FOUND | Kind grass; run. `src/features/servermap/placeLines.ts:25` |
| Organize by Animated objects | FOUND | Both VAni lists and the MANI rows; run. `src/features/servermap/placeLines.ts:25` |
| Organize by Dungeon geometry | FOUND | The pieces of the map's .DG, and a placement list of kind dungeon; run on map 11. Read only here. `src/features/servermap/shownOnly.ts:27` |
| Organize by Effects | FOUND | Run. `src/features/servermap/placeLines.ts:30` |
| Organize by NPCs | FOUND | The client's and the server's under one heading; run. `src/features/servermap/placeLines.ts:34` |
| Organize by Monsters | FOUND | The server's monster areas; run. `src/features/servermap/placeLines.ts:34` |
| Organize by Portals | FOUND | Both halves; run. `src/features/servermap/placeLines.ts:34` |
| Organize by Spawn zones | FOUND | The server's respawn areas; run. `src/features/servermap/placeLines.ts:34` |
| Organize by Named areas | FOUND | The server's named areas, the client's named boxes and hover labels; run. `src/features/servermap/placeLines.ts:30` |
| Organize by Sound zones | FOUND | Sound zones, music zones and ambient sounds; run. `src/features/servermap/placeLines.ts:30` |
| Organize by Restricted zones | PARTIAL | The zones of the client's `world\TacticsZone.zon` on this map: listed, drawn, looked at, hidden; run on map 48. Not edited here. `src/features/servermap/useTacticsZones.ts:24` |
| Filtering | FOUND | Category and state; run. `src/features/servermap/placeLines.ts:181` |
| Searching | FOUND | Name, file or label; run. `src/features/servermap/placeLines.ts:181` |
| Grouping | FOUND | Category, kind, asset, folder; run. `src/features/servermap/placeLines.ts:262` |
| Visibility toggles | FOUND | A row's eye and a heading's; run. For the session only. `src/features/servermap/PlaceList.tsx:348` |
| Selection synchronization | FOUND | Both ways, one and many; run. `src/features/servermap/MapPage.tsx:482`, `src/features/legacy/useMove3D.ts:391` |
| Double-click focusing | FOUND | Run. `src/features/servermap/PlaceList.tsx:325` |
| Details: Asset name | FOUND | Run. `src/features/servermap/ClientCard.tsx:109` |
| Details: Asset path | FOUND | The path in the client; for a sound, the paths looked in. Run. `src/features/servermap/inspect.ts:143` |
| Details: Asset index | FOUND | The number and how many names the list has. Run. `src/features/servermap/inspect.ts:123` |
| Details: Placement type | FOUND | Run. `src/features/servermap/ClientCard.tsx:109` |
| Details: Position | FOUND | Typed x, y, z; run. `src/features/servermap/TypedNumber.tsx:13` |
| Details: Rotation | FOUND | Typed yaw, pitch and roll, the stored forward and up shown; run. `src/features/servermap/ClientCard.tsx:120` |
| Details: Verified category-specific properties | PARTIAL | Each kind's values shown as read; edited in the Client map view. `src/features/world/mapModel.ts:767` |
| Details: Missing asset status | PARTIAL | Asked of the client for every file the map names; run on two music zones. A missing model is covered by tests only. `src/features/servermap/inspect.ts:112`, `src/features/servermap/useMissingFiles.ts:23` |
| Details: Referenced resources | FOUND | Materials and References under the card; seen in the run. `src/features/servermap/ClientCard.tsx:18` |
| Details: Multi-object editing | PARTIAL | Position and rotation typed for all chosen; run. Not the kinds' other values. `src/features/servermap/tools/useMapTools.ts:492`, `src/features/servermap/ManyCard.tsx:21` |
| Details: Mixed values | FOUND | Run. `src/features/servermap/tools/manyValues.ts:50` |
| Details: Reset individual properties | PARTIAL | x, y, z each and the rotation, for one and for many; a server row's changed fields; run. Not after a row was added or taken out, not the kinds' other values. `src/features/servermap/tools/manyValues.ts:78`, `src/features/servermap/MapPanel.tsx:253` |
| No full rebuild of Outliner/Details on mouse movement | FOUND | Both are memos handed the same values from one drawing of the page to the next; 0 drawings in 40 pointer moves. `src/features/servermap/MapPage.tsx:523`, `src/lib/devRenders.ts:7` |
| Editor folders, labels, organization in an editor-only sidecar | FOUND | `outline.json` in the studio's folder of the map; run across a restart. `crates/studio-world/src/outline.rs:124`, `src/features/servermap/useOutline.ts:50`, `src/features/servermap/outline.ts:56` |

## 11. Content browser

| Requirement | State | Evidence |
|---|---|---|
| Grid and list views | FOUND | Run. `src/features/servermap/library/browse.ts:13`, `src/features/servermap/library/ItemTile.tsx:56` |
| Generated 3D thumbnails | PARTIAL | Models only; none for effects, music, sounds or a model not yet in the client. `src/features/servermap/library/thumbs.ts:11` |
| Search | FOUND | Run. `src/features/servermap/library/library.ts:101` |
| Category filters | FOUND | Eleven categories, "On this map", "In at least N maps"; run. `src/features/servermap/library/PlacePanel.tsx:204` |
| Folder navigation | FOUND | The folders below a category's folder; run on Sounds. `src/features/servermap/library/browse.ts:51` |
| Favorites | FOUND | Run across a reload. `src/features/workspace/favorites.ts:19` |
| Recently used assets | FOUND | Run across three restarts. `src/features/workspace/recents.ts:65` |
| Asset preview viewport | PARTIAL | Models; run (turn, zoom). Nothing for effects, music, sounds. `src/features/servermap/library/AssetPreview.tsx:37` |
| Animated model preview | FOUND | The stored frames of a moving model, played and paused; run. `src/features/servermap/library/previewFrames.ts:22` |
| Texture preview | PARTIAL | A model's textures as pictures, enlarged on a click; run. No category of textures. `src/features/servermap/library/AssetPreview.tsx:3` |
| Drag-and-drop placement | FOUND | Run. `src/features/servermap/library/usePlace.ts:125` |
| Ghost placement preview | FOUND | Run in the Studio picture, chosen and dragged; drawn on top of the Game picture. `src/features/servermap/library/useGhost.ts:50`, `src/features/servermap/library/ghost.ts:21` |
| Missing dependency reports | FOUND | Files, rows that name none, textures; run on maps 18 and 1 (texture lines by tests only). `src/features/servermap/library/missing.ts:47`, `src/features/servermap/library/MissingReport.tsx:60` |
| Find all references | FOUND | The rows on the open map are chosen; the client's maps that name the file are listed. Run. `src/features/servermap/library/browse.ts:103`, `src-tauri/src/commands/legacy_art.rs:183` |
| Replace selected assets | FOUND | Run, saved and read back. `src/features/servermap/library/replace.ts:25`, `crates/studio-art/src/legacy/world_write/replaced.rs:17` |
| Batch replacement | FOUND | Every row of one file on the map; run. `src/features/servermap/library/ItemSide.tsx:45` |
| Custom asset import | PARTIAL | `.glb` or `.obj` into a static model of lists 0 to 3, from the browser and the Stamps panel; run. Not drawn until applied to the client. `src/features/servermap/stamps/importModel.ts:15` |
| Asset usage statistics | FOUND | A category's figures and each item's rows and maps; run. `src/features/servermap/library/browse.ts:143` |
| Persistent copy/paste between maps and restarts | FOUND | The last copy is kept in the studio's own folder; run across restarts. `crates/studio-world/src/clip.rs:81`, `src/features/servermap/tools/clipStore.ts:38` |
| Retain names, relative positions, rotation bases, properties | FOUND | Seen in the kept copy and in the pasted rows. `src/features/servermap/stamps/stampRows.ts:91` |
| Resolve destination asset table, create missing refs safely | FOUND | The name is looked up in the map written and added after the last when it is not there; run on map 1. `src/features/servermap/tools/useMapTools.ts:707`, `crates/studio-art/src/legacy/world_write/replaced.rs:98` |
| Never assume asset indices identical | FOUND | Rows carry file names, not numbers; a replace names `from` and `name`. `src/features/servermap/stamps/stampRows.ts:91`, `src/lib/legacy/mapEditApi.ts:25` |

Saved stamps (`src/features/servermap/stamps/useStamps.ts:1`) are a separate, stored copy feature. I did not verify whether they survive restarts; I read only the header comments.

## 12. Advanced terrain editor

| Requirement | State | Evidence |
|---|---|---|
| Raise | FOUND | Run. `src/features/servermap/terrain/brush.ts:68` |
| Lower | FOUND | Run. `src/features/servermap/terrain/brush.ts:68` |
| Smooth | FOUND | Run. `src/features/servermap/terrain/brush.ts:68` |
| Flatten | FOUND | Run. `src/features/servermap/terrain/brush.ts:68` |
| Set exact height | FOUND | Run. `src/features/servermap/terrain/sculpt.ts:79` |
| Noise | FOUND | Run. `src/features/servermap/terrain/sculpt.ts:37` |
| Erosion | FOUND | Run; a slide of too-steep ground, not water. `src/features/servermap/terrain/sculpt.ts:50` |
| Ramp | FOUND | Run. `src/features/servermap/terrain/brush.ts:92` |
| Terrace | FOUND | Run. `src/features/servermap/terrain/sculpt.ts:79` |
| Plateau | FOUND | Run. `src/features/servermap/terrain/sculpt.ts:79` |
| Slope | FOUND | Run. `src/features/servermap/terrain/sculpt.ts:102` |
| Sculpt along spline | FOUND | Run. `src/features/servermap/terrain/sculpt.ts:170`, `src/features/servermap/terrain/sculpt.ts:121` |
| Circular brush | FOUND | Run. `src/features/servermap/terrain/shape.ts:12` |
| Square brush | FOUND | Run. `src/features/servermap/terrain/shape.ts:54` |
| Rectangular brush | FOUND | Run. `src/features/servermap/terrain/shape.ts:54` |
| Custom brush masks | FOUND | Run. `src/features/servermap/terrain/shape.ts:86`, `src/features/servermap/terrain/shape.ts:45` |
| Adjustable strength | FOUND | Run. `src/features/servermap/terrain/brush.ts:34` |
| Adjustable radius | FOUND | Run. `src/features/servermap/terrain/shape.ts:64` |
| Adjustable falloff | FOUND | Run. `src/features/servermap/terrain/brush.ts:39` |
| Brush preview | FOUND | Run. `src/features/servermap/terrain/overlay.ts:65` |
| Terrain height sampling | FOUND | Run. `src/features/servermap/terrain/measure.ts:15` |
| Terrain measurement | FOUND | Run. `src/features/servermap/terrain/measure.ts:43` |
| Undoable brush strokes | FOUND | Run. `src/features/servermap/terrain/brush.ts:121` |
| Calculate terrain height from the actual triangle surface for ground placement and visual consistency | FOUND | `crates/studio-art/src/legacy/world_write/ground.rs`, `height_at`; `src/features/servermap/terrain/measure.ts:7` |
| Recalculate affected normals, terrain bounds, and GPU buffers only for changed regions | FOUND | Run. `src/features/servermap/terrain/live.ts:54` |
| The terrain palette supports eight slots, indexed 0 through 7 | FOUND | Run. `crates/studio-art/src/legacy/world_write/layers.rs:33`, `src/lib/legacy/coverApi.ts:10` |
| The WLD palette stores the detail texture and tiling information | FOUND | Run. `crates/studio-art/src/legacy/world_write/layers.rs:33` |
| The WLD terrain texture grid identifies participating layers | FOUND | Run. `src/features/servermap/terrain/cover.ts:43` |
| Even/even texture-grid samples are significant for patch selection | FOUND | Run. `src/features/servermap/terrain/cover.ts:43`, `src/features/servermap/terrain/cover.ts:262` |
| External DDS coverage textures control blending through alpha | FOUND | Run. `src/features/servermap/coverGround.ts:168` |
| Terrain detail textures are expected under Terrain/Detail | FOUND | Run. `src/features/servermap/terrain/LayerPalette.tsx:84`, `src-tauri/src/commands/legacy_map_draw.rs:179` |
| Known coverage file naming pattern world/Field/<map>/<map>_<rowZ><colX>_A<slot>.dds | FOUND | Run. `crates/studio-art/src/legacy/coverage.rs:378` |
| Verify the tile mapping and orientation from supplied assets | FOUND | Run. `crates/studio-art/src/legacy/coverage_real_tests.rs:50` |
| Support DXT3 and DXT5 coverage masks | FOUND | Run on both forms. `crates/studio-art/src/legacy/coverage.rs:331` |
| Preserve RGB blocks, lightmaps, unrelated tiles, and appropriate mip levels when painting coverage | FOUND | Run; the levels by tests. `crates/studio-art/src/legacy/coverage.rs:309` |
| Use each terrain layer's actual tile size | FOUND | Run. `src/features/servermap/coverGround.ts:19` |
| Layer palette | FOUND | Run. `src/features/servermap/terrain/LayerPalette.tsx:171` |
| Layer thumbnails | FOUND | Run. `src/features/servermap/terrain/LayerPalette.tsx:32` |
| Add layer | FOUND | Run. `crates/studio-art/src/legacy/world_write/layers.rs:33` |
| Replace layer | FOUND | Run. `src/features/servermap/terrain/LayerPalette.tsx:225` |
| Remove layer with reference validation | FOUND | Run. `crates/studio-art/src/legacy/world_write/layers.rs:84` |
| Paint layer | FOUND | Run. `src/features/servermap/terrain/cover.ts:196`, `src-tauri/src/legacy/map_edit_cover.rs:234` |
| Erase coverage | FOUND | Run. `src/features/servermap/terrain/cover.ts:157` |
| Smooth coverage | FOUND | Run. `src/features/servermap/terrain/cover.ts:141` |
| Sample texture | FOUND | Run. `src/features/servermap/terrain/cover.ts:91` |
| Brush opacity | FOUND | Run. `src/features/servermap/terrain/cover.ts:157` |
| Layer visibility | FOUND | Run. `src/features/servermap/coverGround.ts:45` |
| Layer locking | FOUND | Run. `src/features/servermap/terrain/useTerrain.ts:431` |
| Automatic slope-based painting | FOUND | Run. `src/features/servermap/terrain/cover.ts:206`, `src/features/servermap/terrain/cover.ts:203` |
| Automatic elevation-based painting | FOUND | Run. `src/features/servermap/terrain/cover.ts:206` |
| Terrain texture baking | PARTIAL | Run: a PNG of the blended ground. Not a texture the client reads. `src/features/servermap/terrain/cover.ts:341`, `src-tauri/src/legacy/map_edit_cover.rs:361` |
| Coverage visualization | FOUND | Run. `src/features/servermap/coverGround.ts:45` |
| A 60 percent brush with full center influence should produce a target alpha of approximately 153/255, subject to compression | FOUND | Run on both forms. `src/features/servermap/terrain/cover.ts:157` |
| Reopen the files and verify the result | FOUND | Run. `src-tauri/src/legacy/map_edit_cover.rs:234` |
| Missing coverage masks on a tile must not incorrectly reduce the palette's eight-slot capacity | FOUND | Run. `src/features/servermap/terrain/LayerPalette.tsx:171` |
| Do not offer a ninth layer for the verified eight-slot client | FOUND | Run. `src/features/servermap/terrain/LayerPalette.tsx:222` |
| When proper coverage templates are absent, provide supported WLD index painting and explain the limitation | FOUND | Run on both pages. `src/features/servermap/terrain/LayerPalette.tsx:257`, `src/features/servermap/terrain/brush.ts:111` |

## 13. Dungeon editing

| Requirement | State | Evidence |
|---|---|---|
| .dg loading (WLD references layout) | FOUND | Run. `src/features/servermap/dungeon/useDungeonFloors.ts:76`; the reader, `crates/studio-art/src/legacy/dungeon.rs:1` |
| Implement actual dungeon geometry loading | FOUND | Run. `src/features/servermap/clientScene.ts:227` |
| Traverse dungeon node hierarchy | FOUND | Run. `crates/studio-art/src/legacy/dungeon_pieces.rs:192` |
| Load visible meshes and collision meshes | FOUND | Run. `crates/studio-art/src/legacy/dungeon_floor.rs:141`, `crates/studio-art/src/legacy/dungeon_floor.rs:155` |
| Spatial acceleration structures for floor picking | FOUND | Run. `src/features/servermap/dungeon/floors.ts:63` |
| Collision first, visible geometry as fallback | FOUND | Run. `crates/studio-art/src/legacy/dungeon_floor.rs:271` |
| Multilevel dungeon floors | FOUND | Run. `crates/studio-art/src/legacy/dungeon_floor.rs:188` |
| Staircases | FOUND | Run. `src/features/servermap/dungeon/floors.ts:108`; `crates/studio-art/src/legacy/dungeon_floor_tests.rs:117` |
| Bridges | FOUND | Run. `src/features/servermap/dungeon/floors.ts:180` |
| Ramps | FOUND | Run. `src/features/servermap/MapStage.tsx:57` |
| Platforms | FOUND | Run. `src/features/servermap/legacyGround.ts:113` |
| Balconies | FOUND | Run. `src/features/servermap/dungeon/floors.ts:115` |
| Underground rooms | FOUND | Run. `crates/studio-art/src/legacy/dungeon_floor_tests.rs:67` |
| Floor-aware object placement | FOUND | Run. `src/features/servermap/legacyGround.ts:116`, `src/features/servermap/tools/groundHit.ts:9` |
| Floor-aware camera navigation | FOUND | Run. `src/features/servermap/MapStage.tsx:327`, `src/features/servermap/dungeon/floors.ts:186` |
| Dungeon minimap generation | FOUND | Run. `crates/studio-art/src/legacy/dungeon_floor.rs:376`, `src-tauri/src/legacy/map_edit_dungeon_floor.rs:107` |
| Vertical floor isolation | FOUND | Run. `src/features/servermap/MapStage.tsx:322` |
| Selected-floor visibility | FOUND | Run. `src/features/servermap/legacyGround.ts:123`, `src/features/servermap/shapes.ts:266` |
| Ceiling hiding | FOUND | Run. `src/features/servermap/dungeon/floors.ts:240` |
| Collision visualization | FOUND | Run. `src/features/servermap/dungeon/useDungeonFloors.ts:53`, `src/features/servermap/dungeon/floors.ts:209` |
| Walkable face test normal.y > 0 and normal.y² >= 0.25*len² | FOUND | Run. `crates/studio-art/src/legacy/dungeon_floor.rs:76` |
| Validate winding on the target format | FOUND | Run. `crates/studio-art/src/legacy/dungeon_floor_real_tests.rs:168` |
| Distinguish floors above and below selection | FOUND | Run. `src/features/servermap/dungeon/floors.ts:180` |
| User chooses intended floor | FOUND | Run. `src/features/servermap/dungeon/FloorsPanel.tsx:246` |
| Placement edits preserve shared .dg geometry | FOUND | Run. `src-tauri/src/legacy/map_edit_dungeon_floor_tests.rs:181`, `crates/studio-art/src/legacy/dungeon_floor_tests.rs:329` |

Note: the Dungeon builder (move, turn, copy and delete pieces, with collision follow-along) goes beyond this section's list. `crates/studio-art/src/legacy/dungeon_write.rs`

## 14. Water and environment

| Requirement | State | Evidence |
|---|---|---|
| Water surface visualization | FOUND | Run. `src/features/servermap/water/useWater.ts:130`, `src/features/servermap/water/water.ts:23`; the Game picture, `crates/studio-worldview/src/scene.rs:659` |
| Supported water editing | FOUND | Run. `src-tauri/src/legacy/map_edit_water.rs:97`, `crates/studio-art/src/legacy/water_write.rs:48` |
| Field WLD references layout via LayoutName | FOUND | Run. `crates/studio-art/src/legacy/world_write/layout.rs:374`, `src-tauri/src/legacy/map_edit_water.rs:32` |
| Multiple maps may share one .wtr | FOUND | Run. `src-tauri/src/legacy/map_edit_water.rs:164`, `crates/studio-art/src/legacy/water_write_real_tests.rs:34` |
| Texture tile size is LE float32 at start of data | FOUND | Run. `crates/studio-art/src/legacy/water_write.rs:17`, `crates/studio-art/src/legacy/water_write_tests.rs:21` |
| Confirm the layout before editing | FOUND | Run. `crates/studio-art/src/legacy/water_write.rs:31`, `crates/studio-art/src/legacy/water_write_tests.rs:52` |
| 1. Read and validate the referenced WTR | FOUND | Run. `src-tauri/src/legacy/map_edit_water.rs:127`, `src-tauri/src/legacy/map_edit_water.rs:307` |
| 2. Create uniquely named private copy | FOUND | Run. `src-tauri/src/legacy/map_edit_water.rs:222`, `src-tauri/src/legacy/map_edit_water.rs:207` |
| 3. Modify only the verified parameter | FOUND | Run. `crates/studio-art/src/legacy/water_write.rs:48` |
| 4. Update that map's layout reference | FOUND | Run. `src-tauri/src/legacy/map_edit_water.rs:112` |
| 5. Save the map transactionally | FOUND | Run. `src-tauri/src/legacy/map_edit.rs:1083`, `src-tauri/src/legacy/tables.rs:525` |
| 6. Verify new reference after reopening | FOUND | Run. `src-tauri/src/legacy/map_edit_water.rs:362`, `src/features/servermap/water/useWater.ts:92` |
| 7. Preserve shared original | FOUND | Run. `src-tauri/src/legacy/map_edit_water_tests.rs:122` |
| 8. Roll back unpublished resources on failure | FOUND | Run. `src-tauri/src/legacy/tables.rs:540`, `src-tauri/src/legacy/map_edit_water_tests.rs:290` |
| Water height where verified | FOUND | Run. `src/features/servermap/water/water.ts:10`, `src/features/servermap/water/WaterPanel.tsx:147` |
| Water texture tiling | FOUND | Run. `src/features/servermap/water/water.ts:27`, `src/features/servermap/water/WaterPanel.tsx:119` |
| Water animation preview | FOUND | Run. `src/features/servermap/water/water.ts:39`, `src/features/servermap/water/useWater.ts:167` |
| Water visibility | FOUND | Run. `src/features/servermap/water/WaterPanel.tsx:218` |
| Fog distance | FOUND | Run. `src/features/servermap/water/WaterPanel.tsx:203`, `src/features/servermap/water/water.ts:50` |
| Fog color | FOUND | Run. `crates/studio-art/src/legacy/world_write/atmosphere.rs:38`, `src/features/servermap/water/WaterPanel.tsx:156` |
| Sky texture | FOUND | Run. `src/features/servermap/water/WaterPanel.tsx:196`, `src/features/servermap/water/useWater.ts:227` |
| Cloud textures | FOUND | Run. `src/features/servermap/water/water.ts:120`, `src-tauri/src/legacy/map_edit_water.rs:494` |
| Environment preview | FOUND | Run. `src/features/servermap/water/useWater.ts:65`; the Game picture's layout, `src-tauri/src/game_view/edits.rs:65`, `crates/studio-worldview/src/scene.rs:619` |
| Separate editor-only preview controls from game-loadable settings | FOUND | Run. `src/features/servermap/water/WaterPanel.tsx:214`, `src/features/servermap/water/WaterPanel.tsx:257` |

## 15. Monster, NPC, and SVMAP editor

| Requirement | State | Evidence |
|---|---|---|
| Monster spawn markers | FOUND | Run. `src/features/servermap/drawShapes.ts:254`, `src/features/servermap/shapes.ts:76` |
| Monster model previews | FOUND | Run. `src/features/servermap/crowd.ts:44`, `src/features/servermap/drawShapes.ts:265` |
| NPC markers | FOUND | Run. `src/features/servermap/shapes.ts:45` |
| Optional NPC model previews | FOUND | Run. `src/features/servermap/MapPage.tsx:273` |
| Named areas | FOUND | Run. `src/features/servermap/shapes.ts:55` |
| Portals | FOUND | Run. `src/features/servermap/tools/portals.ts` |
| Spawn zones | FOUND | Run. `src/features/servermap/shapes.ts:55` |
| Restricted zones | FOUND | Run. `src/features/servermap/useTacticsZones.ts:24` |
| Gameplay region overlays | FOUND | Run. `src/features/servermap/walls/overlay.ts:76`, `src/features/servermap/proof/heat.ts:33` |
| Distinguish client WLD from server SVMAP | FOUND | Run. `src/features/servermap/MapPage.tsx:887`, `src/features/servermap/tools/selection.ts:88` |
| Add monster spawn | FOUND | Run. `src/features/servermap/tools/serverRows.ts:94`, `src/features/servermap/tools/serverRows.ts:80` |
| Move monster spawn | FOUND | Run. `src/features/servermap/tools/serverRows.ts:33` |
| Duplicate monster spawn | FOUND | Run. `src/features/servermap/tools/serverRows.ts:41` |
| Delete monster spawn | FOUND | Run. `src/features/servermap/tools/serverRows.ts:52` |
| Edit verified spawn properties | FOUND | Run. `src/features/servermap/MapPanel.tsx:323`, `crates/studio-tables/src/tables/server_map.rs` |
| Edit spawn boundaries | FOUND | Run. `src/features/servermap/tools/gestures.ts` |
| Visualize spawn areas | FOUND | Run. `src/features/servermap/drawShapes.ts:230` |
| Multi-selection | FOUND | Run. `src/features/servermap/tools/useMapTools.ts` |
| Undo and redo | FOUND | Run. `src/features/servermap/tools/gestureLog.ts:48`, `tests/ui/mapGestureLog.test.ts` |
| Save and reopen | FOUND | Run. `src-tauri/src/legacy/client_map.rs:140` |
| Preserve unknown sections and unrelated data | FOUND | Run. `src-tauri/src/legacy/client_map_real_tests.rs:113` |
| Test new spawn records separately from existing | FOUND | Tests run. `crates/studio-tables/src/tables/server_map/tests.rs:608`, `src-tauri/src/legacy/client_map_tests.rs:235` |
| Truncated save candidate rejected | FOUND | Tests run. `crates/studio-tables/src/tables/server_map.rs:483`, `src-tauri/src/legacy/client_map_tests.rs:188` |
| Extended save candidate rejected | FOUND | Tests run. `src-tauri/src/server_maps.rs:76`, `crates/studio-tables/src/tables/server_map/tests.rs:569` |
| Corrupted save candidate rejected | FOUND | Tests run. `crates/studio-tables/src/tables/server_map.rs:483`, `src-tauri/src/commands/table_files.rs:594` |
| Do not guess IDs/respawn fields/offsets | PARTIAL | `FORMAT_SPEC.md`, section 21; `src-tauri/src/legacy/client_map_real_tests.rs:113` |

## 16. Effect and animation editor

| Requirement | State | Evidence |
|---|---|---|
| EFT file loading | FOUND | Run. `src/features/legacy/effects/EffectWorkspace.tsx:47`, `src/features/effectEdit/EffectEditor.tsx:50` |
| Effect browser | FOUND | Run: the Effects page lists the client's 2,514 effect files by kind and name. `src/features/legacy/effects/EffectWorkspace.tsx:117`, `src/features/legacy/effects/browse.ts:34` |
| Effect placement | PARTIAL | Run as a copy: Ctrl+D or Duplicate sets a copy down beside the row, and its card chooses the sequence. No tool sets a chosen sequence down at a pressed point of the 3D map page (gap 80). `src/features/servermap/tools/clientRows.ts:68`, `crates/studio-art/src/legacy/world_write/added.rs:56` |
| Effect replacement | FOUND | Run: one row by its card's list, and many at once from the Content Browser. `src/features/servermap/effects/PlacedEffect.tsx:70`, `src/features/servermap/effects/placed.ts:11` |
| Effect deletion | FOUND | Run: a row out of the middle, saved, the file less its 40 bytes. `crates/studio-art/src/legacy/world_write/added.rs:17` |
| Individual emitter inspection | FOUND | Run. `src/features/effectInspect/EffectInspect.tsx:144` |
| Particle preview | FOUND | Run. `src/features/effectMath.ts:227`, `src/features/EffectPlay.tsx:83` |
| Playback controls | FOUND | Run: Play, Pause, one frame back and on. `src/components/ClipBar.tsx:68` |
| Timeline scrubbing | FOUND | Run: the slider set to 4, 7.5 and 1 of 10 s. `src/components/ClipBar.tsx:71` |
| Texture inspection | FOUND | Run: size, clear parts, a close look, who uses it, Open. `src/features/effectInspect/EffectInspect.tsx:21` |
| Color parameters | FOUND | Run. `src/features/effectInspect/EffectInspect.tsx:144`, `src/features/effectEdit/Keys.tsx:16` |
| Particle size | FOUND | Run. `src/features/effectInspect/EffectInspect.tsx:170`, `src/features/effectEdit/Keys.tsx:17` |
| Lifetime | FOUND | Run. `src/features/effectInspect/EffectInspect.tsx:170`, `src/features/effectEdit/fields.ts:34` |
| Spawn behavior | FOUND | Run. `src/features/effectInspect/EffectInspect.tsx:170`, `src/features/effectEdit/fields.ts:30` |
| Blend mode | FOUND | Run. `src/features/effectInspect/inspect.ts:93`, `src/features/effectEdit/fields.ts:40` |
| Effect parameter editing | FOUND | Run: a rate from 30 to 45, saved into the change list. `src/features/effectEdit/EffectEditor.tsx:5` |
| Preserve unknown EFT fields | FOUND | Run: the saved file is the client's but for the 2 bytes of the one number. `crates/studio-art/src/effect/edit.rs:87`, `src/features/effectEdit/fields.ts:89` |
| Validate particle size vs game | FOUND | Run. The game's own number, read from Episode 6's `Game.exe`. `FORMAT_SPEC.md:448`, `crates/studio-worldview/src/effects.rs:28` |
| Verify 0.3 empty-size fallback for target | FOUND | Run, for the Episode 6 client: `9A 99 99 3E` at `0x748344`. Other clients' programs were not read. `FORMAT_SPEC.md:448`, `src/features/effectMath.ts:92` |
| Skeletal animation preview | FOUND | Run. `src/features/legacy/LegacyClip.tsx:1` |
| Vertex animation preview | FOUND | Run, in the viewer and on the map. `src/features/servermap/anim/frames.ts:27`, `src-tauri/src/commands/legacy_models.rs:292` |
| Rotating objects preview | FOUND | Run: a MANI row's building turns by its file's step and milliseconds. `src/features/servermap/anim/maniMotion.ts:62`, `src/features/servermap/anim/maniMotion.ts:149` |
| Windmills preview | FOUND | Run: `L_H2_Windmill01_Wing.SMOD` of map 1 turns. The game has no windmill of its own: it is a building with a MANI row. `src/features/servermap/clientModels.ts:109` |
| Waterwheels preview | FOUND | Run: `L_H2_WaterMill_Wing.SMOD` of map 1 turns. `src/features/servermap/clientModels.ts:109` |
| Flags preview | FOUND | Run: the flags and banners of map 18 are vertex models and play their frames. `src/features/servermap/clientScene.ts:274` |
| Animated water preview | FOUND | Run. `src/features/servermap/water/useWater.ts:154` |
| Monster/NPC idle animations | FOUND | Run: each look near the camera stands in its standing clip, 30 frames a second; one pose for all of a look (gap 76). `src/features/servermap/crowd.ts:162`, `src-tauri/src/commands/legacy_stage.rs:759` |
| Distinguish approximate from verified | FOUND | Run: the note of what moves and the effect inspector each list what is the game's rule and what is the studio's own. `src/features/servermap/anim/facts.ts:8`, `src/features/effectInspect/inspect.ts:147` |

## 17. Advanced world-building features

| Requirement | State | Evidence |
|---|---|---|
| Foliage: paint trees and grass groups | FOUND | Run: the Foliage tool paints an area and a rule places a group of up to 16 models over it, of any placement list (trees, grass, shapes). `src/features/servermap/terrain/FoliageFields.tsx:1`, `src/features/servermap/terrain/useTerrain.ts:371`, `src-tauri/src/legacy/map_edit_ground.rs:289` |
| Weighted asset selection | FOUND | Run: three models with weights 3, 1 and 0 gave 60, 20 and 0 places; the shares are exact, not by chance. `src/features/servermap/terrain/scatter.ts:70`, `src/features/servermap/terrain/scatter.ts:30` |
| Density controls | FOUND | Run: places per 100 by 100 units, held to 5,000 places a rule. `src/features/servermap/terrain/scatter.ts:109` |
| Random rotation | FOUND | Run: each place has its own turn, the same for the same seed. `src/features/servermap/terrain/scatter.ts:142` |
| Minimum spacing | FOUND | Run: no two places of a rule nearer than the spacing asked. `src/features/servermap/terrain/scatter.ts:109` |
| Slope restrictions | FOUND | Run: with "steepest 20" no place stood on ground steeper than 20 degrees. `src/features/servermap/terrain/useTerrain.ts:387`, `src/features/servermap/terrain/FoliageFields.tsx:73` |
| Height restrictions | FOUND | Run: places only between the lowest and highest ground asked. `src/features/servermap/terrain/useTerrain.ts:387`, `src/features/servermap/terrain/FoliageFields.tsx:78` |
| Erase brush | FOUND | Run: the Erase brush takes a rule's places under it away, one edit a stroke; places by hand stay. Not run on the older `.wld` page. `src/features/servermap/terrain/scatter.ts:62`, `src/features/servermap/terrain/useTerrain.ts:615` |
| Deterministic random seeds | FOUND | Run: the seed is a field; the same seed gave the same places twice, "New seed" others. `src/features/servermap/terrain/scatter.ts:91`, `src/features/servermap/terrain/FoliageFields.tsx:67` |
| Collision-aware placement | FOUND | Run: with "keep clear" no place stood within the distance asked of what stands on the map. `src/features/servermap/terrain/scatter.ts:48`, `src/features/servermap/terrain/useTerrain.ts:389` |
| Spline: roads | FOUND | Run: a road through clicked points, curved or straight, cut and painted into the ground; laid again and taken away by name. `src/features/servermap/terrain/along.ts:62`, `src/features/servermap/terrain/along.ts:143`, `src-tauri/src/legacy/map_edit_ground.rs:215` |
| Spline: paths | FOUND | Run: the kind "Path" with its own first width and name (path 1). `src/features/servermap/terrain/along.ts:143`, `src/features/servermap/terrain/TerrainPanel.tsx:273` |
| Spline: fences | FOUND | Run: fence pieces along a line, a step apart, turned along it, the ends placed. `src/features/servermap/terrain/along.ts:152`, `src/features/servermap/terrain/along.ts:109`, `src/features/servermap/terrain/AlongFields.tsx:30` |
| Spline: walls | FOUND | Run: 17 wall pieces on a four-point path, none off the line, 8 units apart. `src/features/servermap/terrain/along.ts:151`, `src/features/servermap/terrain/useTerrain.ts:328` |
| Spline: bridges | FOUND | Run: a deck of pieces straight from the height of the line's first point to its last, over the ground between. `src/features/servermap/terrain/along.ts:154`, `src/features/servermap/terrain/along.ts:30` |
| Spline: rivers | PARTIAL | Run: the kind "River" cuts a bed along the line and paints it. No water is laid along it: the map's water is one level, set with the Water tool (gap 85). `src/features/servermap/terrain/along.ts:143` |
| Spline: repeating decorations | FOUND | Run: a row on both sides of a path, two models in turn, 22 places. `src/features/servermap/terrain/along.ts:151`, `src/features/servermap/terrain/along.ts:109` |
| Spline: terrain alignment | PARTIAL | Run: each place stands on the ground under it and is turned along the line; lines and places follow later ground edits. A place is not tilted to the slope (gap 86). `src/features/servermap/terrain/along.ts:109`, `src-tauri/src/legacy/map_edit_ground.rs:289` |
| Bake spline results into placements and terrain | FOUND | Run: at Save the line is the file's ground and slots, and every place of a rule is a row of its placement list (9 of 9 found as rows). `crates/studio-art/src/legacy/world_write/ground.rs:217`, `src-tauri/src/legacy/map_edit_ground.rs:169` |
| Prefab: save groups of placements as assets | FOUND | Run: a group of 35 rows saved as a stamp with its kind, put down again elsewhere. `crates/studio-world/src/stamps.rs:160`, `src/features/servermap/stamps/StampsPanel.tsx:182` |
| Prefab examples (villages...marketplaces) | PARTIAL | Run: the seven kinds are offered and filter the list, and "Groups on this map" finds a real client's own villages and tree clusters to save (16 groups on map 18). No ready-made prefab ships: the public repository carries no game data (gap 87). `src/features/servermap/stamps/prefab.ts:9`, `src/features/servermap/stamps/prefab.ts:106`, `src/features/servermap/stamps/StampsPanel.tsx:273` |
| Prefab: preserve relative positions and rotations | FOUND | Run: all 35 rows of a stamp put down were offset by the same (-318.706, -208.480). `src/features/servermap/stamps/stampRows.ts:1` |
| Prefab: preserve asset dependencies | FOUND | Run: a stamp lists the files it needs by kind and says which of them this client lacks (10 of 10 there; two missing shown as a warning). `src/features/servermap/stamps/prefab.ts:22`, `src/features/servermap/stamps/prefab.ts:54`, `src/features/servermap/stamps/useStamps.ts:275` |
| Generator: forests | FOUND | Run: 33 trees within reach, off steep ground, clear of what stands there; the same seed the same forest. `src/features/servermap/generate/generate.ts:368` |
| Generator: mountains | FOUND | Run: ground raised by up to the height asked within the reach; preview the same as applied. `src/features/servermap/generate/generate.ts:371` |
| Generator: valleys | FOUND | Run: ground only lowered, deepest in the middle. Not run with a second place. `src/features/servermap/generate/generate.ts:375` |
| Generator: islands | FOUND | Run: an island with an uneven shore, the ground round it lowered for the water's bed; the water's level is the Water tool's. `src/features/servermap/generate/generate.ts:382` |
| Generator: villages | FOUND | Run: a street, houses on both its sides turned to it, things and trees off it; four edits, one Undo. `src/features/servermap/generate/generate.ts:441` |
| Generator: cities | FOUND | Run: levelled ground, a grid of streets, houses off every street; seven edits, one Undo; preview the same as applied. `src/features/servermap/generate/generate.ts:453` |
| Generator: roads | FOUND | Run: the way that climbs least between two places, 81 points, 765 units; refused in words without an end. `src/features/servermap/generate/generate.ts:399`, `src/features/servermap/generate/generate.ts:176` |
| Generator: rivers | PARTIAL | Run: a winding bed to the lowest ground on the circle round its start. Ground only, no water along it (gap 85); not run with an end given. `src/features/servermap/generate/generate.ts:419` |
| Generator: PvP arenas | FOUND | Run: a level floor, a rim, four gates a quarter turn apart, walls on the rim; applied and saved (Shapes 249 to 277). `src/features/servermap/generate/generate.ts:476` |
| Generator: monster camps | FOUND | Run: a ring of things turned to the middle with a way in, a fence, and a monster area of the server's map added over it (87 to 88). `src/features/servermap/generate/generate.ts:512`, `src/features/servermap/generate/GeneratePanel.tsx:153` |
| Generator: dungeon decoration | FOUND | Run on a dungeon map: 25 things on the floor by the walls, turned into the room, 445 to 470 rows, one Undo. `src/features/servermap/generate/generate.ts:535` |
| Generator uses real assets of the client | FOUND | Run: the models are the open client's own, by default the ones this map uses most for each part ("This map's own"). `src/features/servermap/generate/generate.ts:45`, `src/features/servermap/generate/GeneratePanel.tsx:284` |
| Generator preview before applying | FOUND | Run: Preview draws the plan's ground as the Rust side lays it and its models, and lists what it would do; nothing is an edit until Apply, and while it is looked at the tab takes no other edit. `src/features/servermap/generate/GeneratePanel.tsx:116`, `src/features/legacy/useMove3D.ts:236` |
| Repeatable seeds | FOUND | Run: the seed is a field of the foliage tool and of the generator; the same seed gave the same places. `src/features/servermap/generate/generate.ts:306`, `src/features/servermap/terrain/scatter.ts:91` |
| Placement constraints | FOUND | Run: spacing, clear of what stands there by a distance, by the walls only, house to house. `src/features/servermap/generate/generate.ts:326` |
| Terrain suitability | FOUND | Run: steepest slope and lowest and highest ground; a plan refused says how much of the place was too steep (1,462 of 2,821 samples). `src/features/servermap/generate/generate.ts:332` |
| Path clearance | FOUND | Run: no place nearer a road, path or river than asked; a road keeps its own width clear where it can go round. `src/features/servermap/generate/generate.ts:160`, `src/features/servermap/generate/generate.ts:83` |
| Undoable generation | FOUND | Run: every plan is one step, whatever it holds (seven edits of a city): one Undo takes it back, Redo makes it again. `src/features/servermap/generate/GeneratePanel.tsx:153`, `src/features/servermap/tools/clientRows.ts:14` |

## 18. Advanced editor features

| Requirement | State | Evidence |
|---|---|---|
| Before and after comparison | FOUND | Run: Build > Changes compares a saved copy of the map with the map now (or two copies), row by row, by the file each row names: "2 moved, 128 appeared, 2 went away" from the first copy of map 18 to now, drawn on the map. `src/features/servermap/proof/DiffPanel.tsx:28`, `crates/studio-world/src/moved.rs:204` |
| Map differences between two WLD versions | FOUND | Run: any two saved versions; a `.wld` picked from the disk against the map ("2 moved, 1 appeared, 124 went away"); the same map of another open client (Episode 5 against Episode 6: "2 moved, 129 appeared, 1 went away, 5 changed"). A file that is no world file is refused in words. `src-tauri/src/commands/world_proof.rs:205`, `src/features/servermap/proof/DiffPanel.tsx:88` |
| Highlight added and removed objects | FOUND | Run: the placed models themselves are drawn in the colour of how each changed (green appeared, red went away, drawn where it stood; blue moved), 124 models of 588 parts on map 18, beside the dots. At most 96 different files are drawn, the rest stay dots and are counted. `src/features/servermap/proof/diffDraw.ts:50`, `src-tauri/src/commands/world_proof.rs:67` |
| Search and replace across placements | FOUND | Run: Edit > Find and replace finds rows by the file they name (part, whole, or a pattern with * and ?), lists what would change with whether the client has the new file and its picture, and writes it as one Undo step (40 rows of three files renamed and taken back by one Undo). A file the client lacks is written only when asked for. `src/features/servermap/replace/findReplace.ts:53`, `src/features/servermap/library/replace.ts:47` |
| Asset dependency graph | FOUND | Run: Build > Dependencies of the models: map 18's 8,719 rows name 142 model files, which name 470 textures, 188 of them shared; a picture of the one chosen with what names it on the left (this map's rows, the client's other maps) and what it names on the right, each box a step to the next; what the client lacks is red. Models and their textures only: effects' textures, animation files and sounds are not followed (gap 96). `src/features/servermap/proof/depends.ts:56`, `src-tauri/src/commands/legacy_art_textures.rs:151`, `src/features/servermap/proof/DependsPanel.tsx:21` |
| Non-destructive editor layers | FOUND | Run: a folder of the outliner is a layer with an eye and a lock of its own, kept in the studio's `outline.json`: hidden, its four houses left the picture (8,456 triangles) and stayed hidden after the page was loaded again; locked, they could not be chosen or changed. Nothing of it is in the game's files ("All saved" throughout). `crates/studio-world/src/outline.rs:61`, `src/features/servermap/outline.ts:182`, `src/features/servermap/PlaceList.tsx:315` |
| Editor-only object collections | FOUND | Run: the outliner's folders hold any placed things of both halves by name; "Choose everything in the folder" chose its 4 things; a folder is renamed, emptied, hidden and locked as one. Kept in `outline.json`, outside the game's formats. `src/features/servermap/PlaceList.tsx:306`, `src/features/servermap/outline.ts:163` |
| Persistent bookmarks | FOUND | Run: View > Camera bookmarks: a view kept by name is in the map's `spots.json`, is listed again after the studio was closed and started, and a click flies back to it. `src/features/servermap/proof/SpotsPanel.tsx:10`, `crates/studio-world/src/spots.rs:1` |
| Map snapshots | FOUND | Run: World > Versions takes a snapshot of both halves by name ("Before the bridge"), listed in gold and in the History; a name taken is refused; it is compared with the map now and brought back like any version, and outlives the oldest saves (at most 100 a map). `crates/studio-world/src/store.rs:367`, `src/features/servermap/VersionsDialog.tsx:117` |
| Recovery after crashes | FOUND | Run: a map tab's unsaved edits of both halves are written to the studio's folder of the map a moment after each change. The studio was killed twice: the Maps page marked the map "Unsaved edits kept", and the map's page offered each half to bring back or drop; brought back they were the tab's unsaved edits again (Undo took them back). Saved, undone or discarded edits are kept no longer. Not kept: edits made in a `.wld`'s own tab, and what was edited in the last moment before the crash (a wait of 1.5 seconds, longer after a big write; gap 94). `crates/studio-world/src/unsaved.rs:128`, `src/features/servermap/unsaved/keeping.ts:113`, `src/features/servermap/unsaved/useUnsaved.ts:25`, `src-tauri/src/commands/world_unsaved.rs:142` |
| Automatic backup management | FOUND | Run: every Save keeps a copy of each half it changed (28 saves on map 18); past 300 saves the oldest go by themselves with their copies, snapshots stay (tests). Versions says what is kept ("28 saves and 0 snapshots, in 22 copies of 17.9 MiB") and "Keep only the last N saves" removed 8 older saves after a question: 22 files became 17 on the disk. A save left behind is still read against the copies it was made from: each half as it was just before the oldest save left is kept (run again after the review: the oldest of 20 still compares, and the newest save was taken back). The `.bak` and `.orig` a save leaves beside a file are not listed or pruned here (gap 95). `crates/studio-world/src/store.rs:582`, `crates/studio-world/src/store.rs:352`, `src/features/servermap/VersionsDialog.tsx:142` |
| Bulk editing | FOUND | Run: many things chosen take a typed X, Y, Z, yaw, pitch or roll together as one Undo (`TEST_RESULTS.md`, "Three buildings chosen"), move, copy and delete together, go into a folder together, and Find and replace renames the file of every found row in one step. The other values of a kind (a portal's destination, a sound's radius) are edited row by row in the Client map view (gap 14). `src/features/servermap/tools/manyValues.ts:50`, `src/features/servermap/replace/findReplace.ts:107` |
| Validation with clickable problem locations | FOUND | Run: Build > Check the map for problems lists each problem with its half and row; a click chose the row on the map and showed it in Details, and the list checks itself again after an edit. `src/features/servermap/ProblemsDialog.tsx:16`, `crates/studio-world/src/problems.rs:286` |
| Duplicate placement detection | FOUND | Run: the same model at the same point (within 0.02) facing the same way (within a degree) is a warning: map 18 as shipped has four such twins among its moving models. `crates/studio-world/src/placed.rs:194` |
| Floating object detection | FOUND | Run: a row lifted to 99.7 above the ground under it was reported with the distance used (60 for buildings, shapes and moving models, 6 for trees, 3 for grass: the studio's rulings, said in each line). A field only. `crates/studio-world/src/placed.rs:216` |
| Underground object detection | FOUND | Run: the same row typed 100.3 under the ground was reported ("more than 30 is said"). A field only. `crates/studio-world/src/placed.rs:227` |
| Invalid rotation detection | FOUND | Run: a building's up typed as 0, 0, 0 in the Client map view was reported: "its forward and up make no rotation ... so the game draws nothing of it", by the loader's own arithmetic; a click chose it. `crates/studio-world/src/placed.rs:170` |
| Asset reference repair with preview | FOUND | Run: Find and replace, "Repair missing files": the names the client has no file for, each with the client's files whose name is near ("one letter apart") and the proposed model's picture; which is right is chosen by the user, and "Repair 2 rows" wrote it as edits Undo takes back. A name with no near file is listed without a proposal. `src/features/servermap/replace/findReplace.ts:174`, `src/features/servermap/replace/FindReplacePanel.tsx:176` |
| Collision visualization | FOUND | Run: Build > Collision of the placed models draws the collision meshes the game collides with and never draws (map 18: 544 rows of 56 files, 21,079 triangles), and lists the files that have none. Checked against the drawn models: all 56 stand as their models do. A dungeon's collision is the Dungeon floors window's (section 13). `crates/studio-art/src/legacy/mod.rs:109`, `src/features/servermap/proof/CollisionPanel.tsx:43` |
| Terrain slope visualization | FOUND | Run: Build > Slope of the ground colours the field by its angle, red from an angle the user sets ("20.3% of the ground is 45° or steeper; the steepest is 88.4°"), with the steepest places to fly to. The angle a character can walk was not read from the game: the limit is the user's. `src/features/servermap/proof/slope.ts:23` |
| Heatmap of object density | FOUND | Run: Build > Load, "Placed models" (and Monsters, Effects): the ground coloured cell by cell by how many stand there, the busiest 5% marked (82 or more in 32 x 32 steps on map 18) and listed to fly to. `src/features/servermap/proof/load.ts:36` |
| Performance heatmap | FOUND | Run: Build > Load, "Drawing cost": the triangles of the placed models a cell draws (565,608 in all on map 18; the busiest cell 29,776), the busiest cells marked and listed to fly to. And measured from the picture itself (section 19, 2026-12-20): Build > Performance, "Measure the whole map" looks at each of 64 places of the map from the same height, times 16 pictures there and draws the longer of the page's and the card's time over the ground: map 1, 64 places in 7.2 s, 2.3 ms at the quickest, 4.4 ms at the middle one, 7.3 ms at the slowest (at 640, 896: 1,086 draw calls, 1,744,783 triangles), the slowest listed with a click to each; the camera comes back to where it was. `src/features/servermap/proof/load.ts:67`, `src/features/servermap/perf/mapHeat.ts:55`, `src/features/servermap/perf/WholeMap.tsx:16` |
| First-person walkthrough preview | FOUND | Run: View > Walk on the ground: the camera stands at eye height on the ground under it and walks with W, A, S, D over hills (`TEST_RESULTS.md`, "Walk on the ground"); a dungeon's floors are walked too. The pace is a ruling, and the camera does not stop at a wall or a model. `src/features/servermap/MapPage.tsx:871`, `src/features/gameview/flyCamera.ts:5` |
| Editor-only metadata outside game files | FOUND | Run: folders and layers (`outline.json`), bookmarks (`spots.json`), history, snapshots and copies, the walked mark and unsaved edits are all in the studio's own folder of the map; with a folder hidden, a snapshot taken and edits kept the map read "All saved" and no game file changed. `crates/studio-world/src/lib.rs:35` |

## 19. Rendering and performance

| Requirement | State | Evidence |
|---|---|---|
| Design for 100,000 placements | FOUND | Run (2026-12-20, this PC: RTX 5090 Laptop GPU, the page's production build). The format takes 100,000 placements at most and the writer refuses more in words ("The map would hold 104763 placements in its lists together: the most a map takes is 100000", nothing changed). Map 1 of the real Episode 6 client (65,909 instances) filled to 99,915 instances, 17.9 million triangles: from above 96.6 pictures a second, the page 6.8 ms a picture (95 of 100 under 10.6), the card 8.1 ms (9.2); a middle view 203 a second, a close one 318. A drag of one row there: each of 48 moves drawn, 10.3 ms from the move to its picture. A map saved with exactly 100,000 through the program's own commands and opened again (edit 1.2 s, save 1.2 s, open 1.0 s). `crates/studio-art/src/legacy/world_write.rs:412`, `TEST_RESULTS.md` "rendering and performance" |
| GPU instancing | FOUND | Run: Studio draws one instanced batch for each model file and part (1,833 draw calls for 63,496 instances in view on map 1); Game draws instanced runs (735 to 1,723 calls). `src/features/servermap/clientScene.ts:524`, `crates/studio-worldview/src/win.rs` |
| Frustum culling | FOUND | Run: Studio leaves out what a view does not see, by cells of 128 steps and then instance by instance (7,888 of 65,909 in a middle view, 1,090 in a close one); checked exact against a test of every instance, 0 wrongly left out of 43,485 in 12 views. Game culls each instance in its runs: its real-client test draws every view both ways and 0 pixels differ. `src/features/servermap/livePlaces.ts:185`, `src/features/servermap/clientScene.ts:432`, `crates/studio-worldview/src/cull.rs:48` |
| Spatial partitioning | FOUND | Run: Studio keeps the placed things in cells of 128 steps for what a view sees and in a grid for what a ray can meet (100,000 rows: 1,000 picks in 21 ms; one row moved and found again in 7 ms); Game picks through a grid of cells. `src/features/servermap/livePlaces.ts:24`, `src/features/servermap/modelPick.ts:170` |
| BVH-based picking | FOUND | Run: a tree of boxes over each model's triangles, built at its first pick. 49,928 triangles, 10,000 rays: 5,135 ms trying every triangle, 18.0 ms through the tree, the same hit and distance every time; a ray through a model's box that meets nothing tries at most 64 of 40,000 triangles. A click's pick in the program: 0.1 ms. Game: its own tree (`pick_tree.rs`), same nearest distance; a hit outside its triangle's own box is left out (QUESTIONS 14). `src/features/servermap/pickBvh.ts:108`, `crates/studio-worldview/src/pick_tree.rs:62` |
| Terrain chunking | FOUND | Run: Studio draws the ground in patches of 128 samples (64 on map 1), each left out when out of view, and a stroke writes only the patches it touches. The Game picture's ground is one buffer split by texture: not in patches (gap 103). `src/features/servermap/legacyGround.ts`, `src/features/servermap/terrain/live.ts:65` |
| Distance-based visibility | PARTIAL | Run: Studio draws grass within a distance the user sets (Build > Performance, "Draw grass within N steps", kept; 0 is however far) and monsters and NPCs within their reach; Game fades grass by distance. No other placement is hidden by distance: the game's own distances are not known (QUESTIONS 14). `src/features/servermap/perf/PerfPanel.tsx:153`, `src/features/servermap/crowd.ts` |
| Level of detail | NOT FOUND | Asked for "where supported": the client's model files hold one shape each and no smaller copies, and nothing in them names a distance. None is made up (QUESTIONS 14). |
| Texture caching | FOUND | Run: one texture for each file a map names, shared by every model that uses it: 1,019 textures, 326 MiB on map 1, said in Build > Performance. Game: its scene's cache (752 textures, 232 MiB). `src/features/servermap/clientScene.ts`, `crates/studio-worldview/src/scene.rs` |
| Mesh caching | FOUND | Run: each model file is read once and drawn wherever it is placed: 2,092 shapes, 52.4 MiB on map 1. Game: 65.6 MiB. `src/features/servermap/clientScene.ts:209`, `crates/studio-worldview/src/scene.rs` |
| Background asset decoding | FOUND | Run: model files are read and decoded in the Rust process, four at a time, off the page's thread: while map 1's 280 files came in, 1,623 frames were drawn and none of them took over 50 ms. The Game picture is a process of its own; it reads its map whole before its first frame. `src/features/servermap/clientScene.ts:107` |
| Progressive world loading | FOUND | Run: map 1 from the click on Open: first picture after 86 ms, the ground after 941 ms, the 280 model files over the next six seconds, each drawn as it is read. Studio only; the Game picture shows its map when all of it is read (gap 103). `src/features/servermap/clientScene.ts:209` |
| GPU upload budgeting | PARTIAL | Run: what is sent to the graphics card follows the files as they are read, four at a time, and no frame took over 50 ms while map 1's models came in (one did before them: the ground's own build, 223 ms). There is no budget counted in bytes a frame (QUESTIONS 14, gap 103). Game: only effects are budgeted, by corners. `src/features/servermap/clientScene.ts:107` |
| Dirty-region updates | FOUND | Run: a dab of a terrain brush writes and sends only its own samples (0.2 to 0.5 ms, said as "Last ground update"); a stroke's end draws again only the box that differs (it was 35.8 to 39.4 ms for the whole ground); a moved row rewrites one matrix of one batch. A patch out of view that waits to be sent whole is sent whole (a review's finding, fixed and tested). `src/features/servermap/terrain/live.ts:22`, `src/features/servermap/terrain/live.ts:140`, `src/features/servermap/clientScene.ts:524` |
| Efficient draw-call batching | FOUND | Run: 1,833 calls for 63,496 instances in view from above on map 1 (2,611 before this section's changes), 639 in a middle view, 284 in a close one (1,115 before the labels out of view stopped costing a call each). Game: 735 to 1,723 calls, runs of one model merged. `src/features/servermap/clientScene.ts:524`, `src/features/servermap/drawShapes.ts:158` |
| Memory-conscious resource eviction | PARTIAL | Run: the picture of the map last looked at is kept for coming back; another map frees it (the renderer's memory 817 to 581 MB on leaving), and its buffers on the card with it: reading map 1 again three times made 7,419 buffers and freed 7,419 each time (276 a time were left before a review's finding was fixed). Nothing is put away inside one open map, and there is no limit in bytes (QUESTIONS 14, gap 103). `src/features/servermap/MapStage.tsx:114`, `src/features/servermap/clientScene.ts:291` |
| Virtualized object lists | FOUND | Run: the World Outliner holds 14 rows in the page for 67,875 placed things on map 1. `src/features/servermap/PlaceList.tsx:14` |
| Render terrain early, assets stream in | FOUND | Run: as "Progressive world loading": the ground is on screen 941 ms after the click, the models come in behind it for six seconds, and the picture is flown through meanwhile (18 of 1,623 frames over 17 ms). Studio only. `src/features/servermap/legacyGround.ts` |
| No full-world rebuild when one object moves | FOUND | Run: a drag of one row with 99,915 instances drawn: each of 48 moves drawn, 10.3 ms from the move to its picture (95 of 100 under 11.7, longest 12.5); it was 48.3 ms of work a move before. One matrix is rewritten and the cells of that one row. `src/features/legacy/useMove3D.ts`, `src/features/servermap/livePlaces.ts` |
| No inspector rebuild during a drag | FOUND | Run: under the profiler React's share of a drag's move is about 2 ms of 16 ms; the Details panel takes the row's numbers and is not built again. `src/features/servermap/useClientPlaces.ts` |
| No per-frame temp collections | PARTIAL | Run: counted with the browser's sampling heap profiler, collected objects included, over 435 pictures of map 1 from above: 227 KB a picture, all but about 2 KB of it inside three.js's own renderer at 1,833 calls. Ours: the stage's loop 0.7 KB and the cull 0.7 KB a picture (map 1 has four moving buildings, so what a view sees is worked out for each picture), and one matrix for each moving building. Taken out in this section: the labels' sizing (about 20 KB a picture), the small map's camera mark (1.3 KB), the lists of the animation and the cull. three.js's part is not ours to change (gap 103). `src/features/servermap/MapStage.tsx:236`, `src/features/servermap/overlays/Minimap.tsx:71` |
| Counter: FPS | FOUND | Run: Build > Performance, "Pictures a second" (123 on screen in a close view of map 1), and the status bar's FPS; while the Game picture shows, both say the tool's own rate (28). `src/features/servermap/perf/PerfPanel.tsx:32`, `src/features/servermap/useStageStats.ts` |
| Counter: CPU frame time | FOUND | Run: "Page's time for a picture" (1.10 ms in that view), and the status bar's "Frame" cell ("6.9 ms + 7.7 ms" from above: the page's, then the card's). Game: "Tool's time for a picture" (0.77 ms). `src/features/servermap/MapStage.tsx:236`, `src/features/servermap/MapStatus.tsx:26` |
| Counter: GPU frame time | FOUND | Run: "Graphics card's time" (1.60 ms), from the card's own clock where the browser measures it (EXT_disjoint_timer_query_webgl2, measured here); a spoilt or lost answer says nothing, no number is made up. Game: the tool's own (0.16 ms). `src/features/servermap/perf/gpuTime.ts:35` |
| Counter: Draw calls | FOUND | Run: "Draw calls" (195 in that view, 1,833 from above). Game: 735. `src/features/servermap/perf/PerfPanel.tsx:32` |
| Counter: Visible instances | FOUND | Run: "Instances in view" (727 in that view; 63,496 from above). Game: 4,169. `src/features/servermap/clientScene.ts:432` |
| Counter: Total instances | FOUND | Run: "Instances in all" (65,909). Game: 65,905. `src/features/servermap/clientScene.ts:432` |
| Counter: Triangles | FOUND | Run: "Triangles" (1,019,255 in that view; 4,252,845 from above). Game: 878,915. `src/features/servermap/perf/PerfPanel.tsx:32` |
| Counter: Loaded textures | FOUND | Run: "Textures loaded" (803 on the card of 1,019 the map holds). Game: 752. `src/features/servermap/perf/held.ts:30` |
| Counter: Texture memory | FOUND | Run: "Texture memory" (326 MiB in 1,019), counted from the textures' own sizes with their smaller copies. Game: 232 MiB. `src/features/servermap/perf/held.ts:30` |
| Counter: Mesh memory | FOUND | Run: "Mesh memory" (52.4 MiB in 2,092 shapes), each array counted once however many meshes share it. Game: 65.6 MiB. `src/features/servermap/perf/held.ts:30` |
| Counter: Pending asset requests | FOUND | Run: "Asset requests waiting" (0 once a map is read; it counts down while the models come in). The Game picture's tool has no such count and says "not reported". `src/features/servermap/clientScene.ts` |
| Counter: Picking time | FOUND | Run: "Last pick" (0.1 ms for a click on map 1). Game: the tool's own, after a pick. `src/features/servermap/modelPick.ts`, `crates/studio-worldview/src/counters.rs:16` |
| Counter: Terrain update time | FOUND | Run: "Last ground update" (0.40 ms after one stroke of Raise on map 1; the stroke was then undone and the ground was as before). The Game picture does not edit the ground and says "not reported". `src/features/servermap/terrain/live.ts:65` |
| Target 60 FPS | FOUND | Run: every view measured holds 60 on this PC with room: map 1 as it is from above 107 to 154 pictures a second (the page 8.6 ms at most for 95 of 100 pictures, the card 8.2 ms, of the 16.7 ms a picture has), filled to the format's limit 96.6 a second; "Measure the whole map" on map 1: 7.3 ms at the slowest of its 64 places. Both measurements say in words whether what they measured holds 60. `src/features/servermap/perf/measure.ts:31`, `src/features/servermap/perf/mapHeat.ts:55` |
| Measure and report real performance | FOUND | Run: Build > Performance, "Measure this view" (three seconds: pictures a second, the page's and the card's time as middle, 95 of 100 and longest, calls, triangles, instances) and "Measure the whole map" (64 places, 16 pictures each, drawn over the ground, the slowest listed with a click to each; stopped part way it keeps the places timed in full and the camera comes back), each with Copy. The numbers of this PC are in `TEST_RESULTS.md`, "rendering and performance". `src/features/servermap/perf/PerfPanel.tsx:32`, `src/features/servermap/perf/WholeMap.tsx:16` |

## 20. Undo, redo, and document history

Three lists of steps exist, shown side by side in the History panel. The client `.wld` half is a list of edits the tab keeps (`src/lib/legacy/mapEditApi.ts:12`), with Undo, Redo and, past the tab's own edits, a step back over its last save (`src-tauri/src/legacy/map_edit_steps.rs`). The server `.svmap` half is a Rust session with undo and redo (`crates/studio-tables/src/tables/session.rs`). The list's folders and labels have steps of their own (`src/features/servermap/outline.ts:204`). A change of both halves is one step wherever Undo is asked (`src/features/servermap/tools/useMapTools.ts:328`). Every row below was run on 2026-12-20 in the test copy of the studio on map 18 of the real Episode 6 sample client, which was never written to; the runs and their numbers are in `TEST_RESULTS.md` ("undo, redo and the history"), what was left in `ROADMAP.md` gap 104, the choices in `QUESTIONS.md` 15.

| Requirement | State | Evidence |
|---|---|---|
| Command-based editing system | FOUND | Run: every edit is a named step with words of its own in History and on the Undo and Redo buttons ("Takes back: Row 3 of place0: x …"). Client edits are `MapOp`s, server edits steps of the session. `src/lib/legacy/mapEditApi.ts:12`, `crates/studio-tables/src/tables/session/step_words.rs:136` |
| Every operation undoable and redoable | FOUND | Run: sixteen kinds of edit of both halves and of the list were each made, taken back and made again (see the rows below). The client's list has Redo now (`redoStep`). `src/lib/legacy/mapEditApi.ts:208`, `:220` |
| Transform commands | FOUND | Run: X typed (744.72 to 745.56), a yaw turned; each one step, Undo and Redo. `src/lib/legacy/mapEditApi.ts:12` |
| Placement creation | FOUND | Run: Duplicate, 197 buildings to 198; Undo 197; Redo 198. `src/lib/legacy/mapEditApi.ts:18` |
| Placement deletion | FOUND | Run: Delete, then Undo and Redo; a portal deleted with its client half (Portals 4, 2, 4, 2). `src/lib/legacy/mapEditApi.ts:23` |
| Asset replacement | FOUND | Run: building file 2 `L_A1_Skycloth.SMOD` replaced by `F_V1_housest01.smod` in the Edit page (every place of it takes the new file), Undo, Redo, Undo; ground slot 6 given `A1_Grass_Road.tga`; the water layout's file. `src/lib/legacy/mapEditApi.ts:16`, `src/features/legacy/LegacyMapEdit.tsx:242` |
| Terrain strokes | FOUND | Run: a Raise stroke, the sum of the heights 9169259.08 to 9169494.6, Undo back to the first, Redo to the second. `src/lib/legacy/groundApi.ts:16` |
| Texture painting | FOUND | Run: a paint stroke, Undo, Redo; saved with its two coverage pictures and stepped back over (the pictures were the copies from before the save). `src/lib/legacy/groundApi.ts:18` |
| Layer changes | FOUND | Run: a ground slot's texture set, Undo, Redo; an editor folder hidden ("Folder "Village houses" hidden"), Undo, Redo, in the list's own steps. `src/features/servermap/outline.ts:204` |
| Spawn changes | FOUND | Run: a monster area's field ("Changed x0 of row 0 of monster_areas"), a row duplicated ("Added row 87 to monster_areas, and 4 more with it"), a row deleted ("Removed row 70 of monster_areas"); each Undo and Redo. `crates/studio-tables/src/tables/session.rs:2140` |
| Rotation repairs | FOUND | Run: a place with up 0,0,0 repaired to 0,1,0 as one edit; Undo gave 0,0,0 back, Redo the repair. `src/features/legacy/turn3d.ts:88`, `src/features/servermap/ClientCard.tsx:131` |
| Water changes | FOUND | Run: the water layout's frame time (120) and colour, each an edit; Undo and Redo; saved as one of five files and stepped back over. `src/lib/legacy/mapEditApi.ts:32` |
| Batch operations | FOUND | Run: three things put on the slope as one step and taken back by one Undo; five rows duplicated as one step. `src/lib/legacy/mapEditApi.ts:183` |
| At least 200 undo steps | FOUND | Run: 205 edits of the client's map, all taken back ("Undo every step", 79.9 s) and all made again; the cost of an edit grows with the edits kept (17 ms at 1, 675 ms at 205: gap 104). The server map keeps 500 and the list 200 (tests). `crates/studio-tables/src/tables/session.rs:416`, `src/features/servermap/outline.ts:204` |
| Configurable memory budgets | FOUND | Run: the history memory, typed in the History panel (256 MB unless set, 0 to 16,384): at 0 no save is kept and Undo stops at each save; at 1 a save that replaced 1.1 MB was not kept, in words; at 256 kept ("1 save …: 1.1 MB of 256 MB"). It bounds the copies kept for Undo over saves, which is where the memory goes; the step lists are bounded by their counts. `src-tauri/src/legacy/map_edit_steps.rs:26`, `src-tauri/src/commands/prefs.rs:34`, `src/features/servermap/HistoryMemorySetting.tsx:14` |
| Grouped commands | FOUND | Run: a change of both halves is one step ("Undone, both halves: 2 things deleted") from the toolbar, the keys, the table's Undo and each list in History, also after a save. `src/features/servermap/tools/useMapTools.ts:328`, `src/features/servermap/tools/gestureLog.ts:66` |
| Named history entries | FOUND | Run: History names every step of the three lists in words, the newest first, with "now" and "saved" lines; a click walks there. `src/features/servermap/historySteps.ts:101`, `src/features/servermap/HistoryPanel.tsx:55` |
| Saved-state tracking | FOUND | Run: "All saved" / "Not saved: 3 edits"; the line "saved" in each list moves with a save and with a step back over one. `crates/studio-tables/src/tables/session.rs:611`, `src/lib/legacy/mapEditApi.ts:238` |
| Canceling active edits | FOUND | Run: Escape in the middle of a stroke changed nothing and the edits kept stayed 12. `src/features/servermap/terrain/useTerrain.ts:670` |
| Undo after saving | FOUND | Run: Undo steps back over the tab's last save (the change list as before it, all eighteen copies with their first SHA-256), then goes on through that save's edits; two saves one at a time; refused in words, with nothing changed, when the map changed since or the save is no longer held. `src-tauri/src/legacy/map_edit_steps.rs:252`, `src-tauri/src/legacy/changes/swap.rs:156` |
| Redo after saving | FOUND | Run: what Undo took back before a save was made again after it, and what Undo took back over a save was made again ("Not saved: 3 edits"). `src/lib/legacy/mapEditApi.ts:220`, `:263` |
| Recovery of multi-file edits | FOUND | Run: a save of five files as one change (the server's map, the client's map, two coverage pictures, the water layout) stepped back: the client's four files were the copies from before it, all or nothing; the server's map goes back by its own steps and a save, after which every copy had its first hash. `src-tauri/src/legacy/tables.rs:538`, `src-tauri/src/legacy/changes/swap.rs:156` |
| Undo and save restores original bytes | FOUND | Run: after every run named here (205 edits saved and undone among them) all eighteen kept copies had the SHA-256 taken before the first run. Tests: a save stepped back over leaves the map and the list byte for byte; every edit undone and saved again gives the bytes the edits began on. `src-tauri/src/legacy/map_edit_steps_tests.rs:46` |

## 21. Quality assurance and regression testing

Audited again and built on 2026-12-20. Every run named here is in `TEST_RESULTS.md`, "the headless tests"; the choices are `QUESTIONS.md` 16 and what was left is `ROADMAP.md` gap 105. The starts are in `src-tauri/src/cli.rs` (`checks`, `USAGE`) and `src-tauri/src/cli/`.

| Requirement | State | Evidence |
|---|---|---|
| Headless diagnostic tool alongside the editor | FOUND | Run: `world-editor.exe`, a console program beside the studio's exe, starts it with the same arguments, hands it the console and ends with its exit code; every start below was run through it. One reader, writer and renderer: the studio's own. `src-tauri/src/bin/world-editor.rs` |
| `--inspect <map.wld>` | FOUND | Run: on a client (80 maps, exit 0) and on one map: what each holds, as JSON, "no trial was asked for, and no file was written". `STARTS` in `src-tauri/src/cli/map_check.rs` |
| `--validate <map.wld>` | FOUND | Run: exit 0 on a client whose maps read, 1 on a map the reader refuses with its words, 2 on a file that is not there. The same reading as `--inspect`. `src-tauri/src/cli/map_check.rs` |
| `--roundtrip <map.wld>` | FOUND | Run: on one map and on a client (80 of 80 ok): the map saved unchanged to a scratch file, read again by the client's reader, byte for byte the file. `src-tauri/src/cli/map_check.rs` |
| `--test-all <DataFolder>` | FOUND | Run on four clients: every map with every trial, every effect and every server map of the place in one report, with a count of each trial; 80, 91, 103 and 147 maps, no trial failed (Episode 8 ends with 1 for its two maps the client's reader refuses). `src-tauri/src/cli/test_all.rs` |
| `--test-structural <DataFolder>` | FOUND | Run: 400 buildings added, saved, read again, taken out, saved, byte for byte the file; 80 of 80 maps alone and 419 of 419 maps that read under `--test-all`. `src-tauri/src/cli/map_check.rs` |
| `--test-gizmos` | FOUND | Run: the program's own page, in a window that is not shown, runs 934 checks of its own functions (perspective 107, orthographic 114, handles 516, selection 19, surface picking 178), none failed, exit 0 in 1 s; the program refuses a report without those five groups or that does not add up. Each rule's check was tried against the fault it is for. `src-tauri/src/self_test.rs`, `src/features/selftest/viewChecks.ts` |
| `--test-terrain <map.wld>` | FOUND | Run: on one map and on a client (29 of 29 fields; 144 fields of four clients under `--test-all`): a layer added, a texture replaced, the ground sculpted and painted, coverage painted, each saved and read again, undone and redone. `src-tauri/src/cli/map_trials.rs` |
| `--test-dungeon <map.wld>` | FOUND | Run: on a client (51 of 51 dungeons; 274 dungeons of four clients under `--test-all`): the layout's file written back byte for byte and its storeys found; on a field it ends with 1, "ran on no map". `src-tauri/src/cli/map_trials.rs` |
| `--test-svmap <map.svmap>` | FOUND | Run: 18 server maps kept from a real server (save, edit and damaged each 18 ok) and the 56 and 98 a client holds: written back byte for byte; a row moved and copied, saved, opened again, undone, redone; cut, lengthened and changed by a byte, refused. `src-tauri/src/cli/svmap_check.rs` |
| `--test-effects <EffectFolder>` | FOUND | Run on four clients: 440, 535, 1,057 and 969 effects, each written back the same, values of the first, a middle and the last emitter changed and set back (7,818, 9,492, 18,420 and 16,878 values), none failed. `src-tauri/src/cli/effect_check.rs` |
| `--benchmark <map.wld>` | FOUND | Run on four clients, exit 0 in 2 to 3 s each: read, list, move, add, remove, save, in milliseconds, on the largest map as it is and on a field filled to 10,000, 50,000 and 100,000. `src-tauri/src/cli/bench.rs` |
| `--screenshot <map.wld> <png>` | FOUND | Run: six pictures of maps of four clients, drawn by the Game picture's renderer, each saved, read again and counted for colours; two looked at. It needs the map's client (`<client>\world\<N>.wld`, or a client and a number): a `.wld` alone has no models or textures (`QUESTIONS.md` 16). `src-tauri/src/cli/screenshot.rs` |
| Nonzero exit code on assertion failure | FOUND | Run: 0 when all held; 1 for a refused file or a failed trial (Episode 8's two refused maps; a start whose one trial ran on no map); 2 for wrong arguments, an unknown start or a file that is not there; `world-editor.exe` ends with 3, in words, when the studio stopped any other way. `src-tauri/src/cli.rs`, `src-tauri/src/bin/world-editor.rs` |
| Round-trip tests apart from intentional repairs | FOUND | Run: `--roundtrip` makes no edit and compares bytes; no start repairs anything. The program's repairs (a missing file put in, a name replaced) are actions the user takes, each an edit shown before it is written (section 18), and are tested apart. `src-tauri/src/cli/map_check.rs` `unedited` |
| Scratch copies for mutation tests | FOUND | Run: every step of a trial is written to a scratch folder of the run, flushed and read again from the disk; the folder is removed at the end; the reports of four clients say "no file of the client was written", and the clients were opened for reading only. `src-tauri/src/cli/map_check.rs` `Scratch` |
| A. No-edit save, every WLD, exact bytes | FOUND | Run: 419 of 419 maps that read, four clients, byte for byte, read again by the client's reader. `--roundtrip`, `--test-all` |
| B. Insert 400 buildings, reopen, remove, same bytes | FOUND | Run: 419 of 419 maps, each saved to disk and read again at both steps. `--test-structural`, `--test-all` |
| C. Move, rotate, tilt, duplicate, delete, undo, redo, reopen | FOUND | Run: 362 maps of four clients that have a place: "moved, turned, tilted, copied and removed; five edits undone and redone", each step saved and read again; the 57 others have no place. The page's Undo and Redo were run in section 20. `--test-edits`, `src-tauri/src/cli/map_trials.rs` |
| D. Dungeon detection: Login2.wld, multilevel dungeon | FOUND | Run: `Login2.wld` 1 storey at 16.5 from its collision triangles; `login.wld` 3 storeys, `login3.wld` 6, `login01.wld` 5; more than one storey in 33, 39, 46 and 62 dungeons of the four clients; each layout written back byte for byte. `--test-dungeon` |
| E. Terrain: layer, sculpt, paint, save, undo, bytes | FOUND | Run: 144 fields of four clients: a layer added (where there are fewer than eight), a texture replaced, sculpted, painted, coverage painted, each saved and read again, then undone down to the file and redone. `--test-terrain` |
| F. Water: shared resource, other maps unchanged | FOUND | Run: 134 maps of four clients that name a layout: the map is given a copy of the layout under its own name with another tile size; the shared file is not written, and the maps that name it are counted ("which 16 other map(s) name"); undone and redone. In the program: section 14's runs. `--test-water` |
| G. SVMAP: add, move, save, reopen, undo, reject damaged | FOUND | Run: 18 real server maps and 154 of two clients: a row moved and copied, saved, opened again, undone, redone, undone to the file; cut, lengthened and changed by a byte, refused. Five maps with nothing to move say so. `--test-svmap` |
| H. File safety: locked, failed replace, interrupted | FOUND | Under `cargo test`, where a fault is put in at one step: a locked file, a replacement that fails, staging data that is no map, an interrupted save, a second try; sixteen named tests, all passing (`TEST_RESULTS.md`). In the program: a folder's save read back, a kept version put back with its `.orig` and `.bak`, an archive's save and its kept index put back by hand. No start of its own (`QUESTIONS.md` 16). `crates/studio-sah/src/archive/folder_write.rs`, `src-tauri/src/legacy/pairs_tests.rs` |
| I. Rendering: ortho, perspective, bounds, gizmo, picking | FOUND | Run: `--test-gizmos`, 934 checks in the program's page: perspective and the six orthographic views, choosing by a rectangle, a line and a model's box, the handles under six cameras, the pointer's ray on a model and the ground. The arithmetic, not a drawn picture: `--screenshot` draws one. `src/features/selftest/viewChecks.ts` |
| J. Benchmark at 10k, 50k, 100k placements | FOUND | Run on four clients: a field filled to 10,000, 50,000 and 100,000 places and timed (at 100,000: read 7 ms, move 81 to 82, save 12 to 15); one more place refused in words; emptied, the file byte for byte. `--benchmark` |
| Never claim the historical tests passed | FOUND | `TEST_RESULTS.md` gives the counts these runs gave (419 maps read of 421, 3,001 effects, 52,608 effect values, 934 view checks) and says the historical ones were not reproduced. |

## 22. Development phases

Checked on 2026-12-20: each of the seven phases' 52 items against the program. An item is FOUND when a run that
`TEST_RESULTS.md` names shows the program doing it (the section's rows above have the numbers); PARTIAL says what
is missing. Items 21, 47, 51 and 52 were run or made for this check (`TEST_RESULTS.md`, "Sections 22 to 24").

| Phase and item | State | Evidence |
|---|---|---|
| 1. Inspect the existing Rust project | FOUND | A paper, not a run: the architecture found and kept (`ROADMAP.md`, "How it is built"; `QUESTIONS.md` 1, answered). |
| 1. Establish the Cargo workspace | FOUND | 16 crates; `cargo test --workspace` 46 suites, 3,059 passed on the final code. The crates' names are not the specification's (section 2; `QUESTIONS.md` 13, answered). |
| 1. Implement the document model | PARTIAL | The file's own bytes with a list of edits, each row with an identity, each edit proven at a save. Run: section 6. The edit list is kept by the tab, not by a document apart from the interface (section 2; `QUESTIONS.md` 13, answered: stays). |
| 1. Binary format detection | FOUND | Run: 421 maps of four clients told apart by their first bytes; a map under another name opens (sections 3, 5). |
| 1. WLD parsing | FOUND | Run: 419 of 421 maps read (Episode 8's 146 and 147 refused, as their client refuses them). Three parts kept and not decoded (section 5). |
| 1. Lossless no-edit serialization | FOUND | Run: an unedited save byte for byte on 419 of 419 maps (`--roundtrip`, section 21). |
| 1. Automated regression tests | FOUND | Final code: 3,059 Rust tests and 1,624 of the page pass; `--test-all` on four clients. Not every fixed fault has one (section 23, rule 7). |
| 1. The professional editor workspace | FOUND | Run on map 18: menus, toolbar, docked panels, layouts, keys (section 7, 21 of 31 lines met and 7 in part). A page in Tauri, not a native Rust interface (`QUESTIONS.md` 1). |
| 2. Asset indexing | FOUND | Run: Episode 6's 40,122 files indexed by folder; an Episode 5 client's index answered in 4 ms (section 4). |
| 2. Terrain geometry | FOUND | Run: map 1's ground (2,205,946 triangles) 941 ms after Open (sections 12, 19). A dungeon has none. |
| 2. Texture decoding | FOUND | Run: DXT3 and DXT5 read, painted and written back; 1,019 textures on map 1 (sections 12, 19). |
| 2. Static model loading | FOUND | Run: 9,276 `.smod` files through the reader and writer; 280 model files drawn on map 1 (sections 3, 19). |
| 2. Dungeon geometry | FOUND | Run: map 48, 583 meshes, six storeys; 234 `.DG` of four clients read by test (section 13). Only Episode 6's opened in the program. |
| 2. Camera controls | FOUND | Run: section 8 (36 found, 5 in part: the extra views are look only; minimap, coordinates and distance need a field). |
| 2. Spatial acceleration | FOUND | Run: 10,000 rays over 49,928 triangles in 18.0 ms through the tree, 5,135 ms without; cells cull both pictures (section 19). |
| 2. Progressive loading | FOUND | Run: map 1's first picture at 86 ms, models over 7 s with no frame over 50 ms (section 19). Studio picture only; the Game picture reads a map whole. |
| 3. Picking | FOUND | Run: a click on a wall chooses its building; a pick on map 1 in 0.1 ms (sections 9, 19). Thinned grass and a dungeon's layout model are not clicked. |
| 3. Selection | FOUND | Run: Ctrl, Shift, box, lasso, by name, by kind, within a distance, invert, hide, isolate, lock (section 9). |
| 3. Transform gizmos | FOUND | Run: arrows, squares, rings, local and world, snap, pivots, align; 934 checks of their arithmetic (sections 9, 21). |
| 3. Numeric inspector | FOUND | Run: X, Y, Z, yaw, pitch and roll typed in Details, one undo step each (sections 9, 10). |
| 3. Outliner | FOUND | Run on 2026-12-20 on a map of 100,000 placements: 16 lines in the page, a search in 6 to 21 ms, a scroll's longest frame 13.8 ms; a Shift range chooses at most 20,000 and says so (section 10; `TEST_RESULTS.md`, "The World Outliner at 100,000 placements"). |
| 3. Duplicate and delete | FOUND | Run: places, and NPCs with both halves; since 2026-12-20 an NPC from the middle of its list with its server row (sections 9, 15; `TEST_RESULTS.md`, "An NPC taken out of the middle of its list"). |
| 3. Asset placement | FOUND | Run: a model dragged from the Content Browser onto the ground and onto a dungeon floor (sections 11, 13). No tool places an effect at a point (gap 80). |
| 3. Undo and redo | FOUND | Run: 205 edits walked back and forward, sixteen kinds, over a save too (section 20). An edit costs more the more the tab keeps (gap 104). |
| 3. Structural saving | FOUND | Run: 400 buildings added, saved, read and taken out, byte for byte on 419 maps; the safe save's steps (sections 6, 21). No reorder of a list. |
| 3. Cross-map copy and paste | FOUND | Run: three trees and an NPC with both halves copied on map 18 and pasted on map 1 after a restart (section 11). |
| 4. Sculpting | FOUND | Run: twelve brushes, each with its count of changed samples, each undone (section 12). Erosion is a slide; no water. |
| 4. Layer painting | FOUND | Run: eight slots added, replaced, removed, painted, locked, hidden (section 12). No coverage file is made where a map has none (gap 44). |
| 4. DDS coverage blending | FOUND | Run: a 60% brush gives alpha 153 in DXT3 and DXT5 files; the colour and the light untouched (section 12). Not looked at in the game. |
| 4. Floor-aware dungeon placement | FOUND | Run on map 42: a model on the hall floor (0.95) and on the roof (11.34) by the storey shown (section 13). |
| 4. Advanced navigation | PARTIAL | Run: flight, orbit, walk, bookmarks, focus, storeys of a dungeon, the whole-map measure (sections 8, 13). The camera passes through walls (gap 54); minimap, coordinates and distance need a field's ground. |
| 5. SVMAP editing | FOUND | Run: areas, NPCs, portals added, copied, deleted, saved, opened again; 154 server maps byte for byte (section 15). The meaning of two numbers of a record is not known. |
| 5. Monster previews | FOUND | Run: monsters stand as their models, 87 spawn marks on map 18 (section 15). Studio picture only. |
| 5. NPC previews | FOUND | Run: NPCs as their models with their ways; a standing clip near the camera (sections 15, 16). |
| 5. Portals and zones | PARTIAL | Run: portals and spawn zones drawn, chosen and edited with both halves (section 15). Restricted zones are shown, not edited on this page (gap 66). |
| 5. Water | FOUND | Run: map 18's water drawn; tile size, colour and frames edited into a layout of the map's own (section 14). |
| 5. Fog | FOUND | Run: fog distances and colour typed, saved, there after a restart (section 14). The Game picture draws none. |
| 5. Effect editing | FOUND | Run: an emitter's rate changed and saved, the file the client's but for 2 bytes; 3,001 effects of four clients tried (sections 16, 21). |
| 5. Animation preview | FOUND | Run: moving buildings, vertex models and standing clips play; since 2026-12-20 by the game's rule at 60 or 30 frames a second, measured (section 16; `TEST_RESULTS.md`, "Animations as at 60 or 30 frames a second"). Nothing moves in the Game picture. |
| 6. Foliage painting | FOUND | Run: weights 3, 1, 0 gave 25, 8 and 0 places; density, spacing, slope, erase (section 17). |
| 6. Splines | FOUND | Run: roads, paths, fences, walls, bridge decks, a sculpt along a curve (section 17). A river lays a bed and no water; places are not tilted to the slope (gaps 85, 86). |
| 6. Prefabs | FOUND | Run: 35 rows saved as a stamp and put down elsewhere, the files it needs listed (section 17). No ready-made stamp ships (gap 87). |
| 6. Procedural generation | FOUND | Run: eleven kinds, each previewed and applied as one undo step (section 17). |
| 6. Comparison tools | FOUND | Run: two versions, a `.wld` from disk and another episode's map compared and drawn in colour (section 18). |
| 6. Non-destructive editor layers | FOUND | Run: a folder of the outliner as a layer with an eye and a lock, kept across a restart; the map "All saved" throughout (section 18). |
| 7. Performance profiling | FOUND | Run: Build > Performance, thirteen counters, a view and the whole map measured (section 19). |
| 7. Large-map stress testing | FOUND | Run: map 1 filled to 99,915 drawn instances at 96.6 pictures a second; a map of 100,000 saved and opened; `--benchmark` at 10,000, 50,000 and 100,000 on four clients; the Outliner at 100,000 (sections 19, 21, and this section's item above). The 100,000 scratch map has no models, so its own picture was not measured. |
| 7. Memory optimization | PARTIAL | Memory is counted (326 MiB of textures, 52.4 MiB of meshes on map 1) and given back at a tab's close (817 to 581 MB); buffers are freed on re-read. Nothing is put away inside one open map, there is no limit in bytes and no level of detail (section 19; gap 103; `QUESTIONS.md` 14). |
| 7. Crash recovery | FOUND | Run: the studio killed four times; each half's unsaved edits offered back at the next open (section 18). Not for a `.wld`'s own tab (gap 94). |
| 7. Validation | FOUND | Run: Build > Check the map for problems, a click to each row; the save's own read-back (sections 6, 18). |
| 7. Release packaging | PARTIAL | Made on 2026-12-20: `cargo tauri build` from a clean copy of the source gave `data-studio.exe`, an NSIS and an MSI installer; the release exe ran `--test-all` on four clients and the first milestone's steps (`BUILD.md`; `TEST_RESULTS.md`, "Sections 22 to 24"). Not signed, not installed, not tried on a second machine; `world-editor.exe` is not in the installers (`QUESTIONS.md` 16, 17). |
| 7. User documentation | FOUND | `docs/WORLD_EDITOR.md`: a guide from opening a client to saving, each control by its own words, checked line by line against the source by a second reader (14 corrections made). Not followed by a new user yet. |

## 23. Development rules

Audited on 2026-12-20 in the code and the papers (`TEST_RESULTS.md`, "Sections 22 to 24"). The root papers are
`ROADMAP.md`, `FORMAT_SPEC.md`, `TEST_RESULTS.md`, `BUILD.md`, `QUESTIONS.md`, this one and `docs/WORLD_EDITOR.md`.

| Requirement | State | Evidence |
|---|---|---|
| 1. Never claim works without testing | FOUND | Every section was closed by runs in the program, recorded with their numbers; the papers say apart what was run, what was read and what was not run (each section's "Not run" list). `TEST_RESULTS.md` |
| 2. No fabricated data in place of format support | FOUND | Audited 2026-12-20: the page has no mock data (a browser preview shows nothing that asks the program); a missing model or texture is listed, never stood in for; unknown parts of a file are kept, not guessed. The studio's own values are each said where they are used: the Game picture's sun, day and seasons (the controls' tips, seen in the release build), an imported model's missing normals, colours and texture places and its collision (the import's notes, with a test), a new sound or music zone's first size (`QUESTIONS.md` 17). |
| 3. Never silently discard unknown bytes | FOUND | Run: an unedited save byte for byte on 419 maps; an edit changes only its own bytes and each is proven at the save; a map with bytes after its last list opens read only with the reason. Sections 5, 6 |
| 4. Never auto-remove unresolved assets | FOUND | Audited 2026-12-20: every removal in the code is a user's own act (Delete, Take out, a row removed in the Edit view); no clean-up or purge exists. Run: a client with no model files (the scratch client of this section) saved three times and kept every row whose file is "NOT in the client". |
| 5. Never modify originals in automated tests | FOUND | Run 2026-12-20: the whole suite on the four sample clients, then `--test-all` of the release exe on each; before and after, the SHA-256 of each `data.sah` and the size and time of each `data.saf` are the same. The tests also compare each client folder's listing themselves. Edits made in the program stayed in scratch clients. |
| 6. Don't break working features | FOUND | On the final code: 3,059 Rust tests and 1,624 of the page pass; with the samples, the same six real-data tests fail as before this work (`STATE.md`); the release exe's `--test-all` gives section 21's results again (419 of 421 maps read, no trial failed). What no test holds is rule 7's. |
| 7. Every fixed bug has a regression test | PARTIAL | Audited 2026-12-20 against `TEST_RESULTS.md`: of about 172 faults recorded as fixed, about 75 have a test that would fail again (17 read, the rest matched by name), 39 are unsure and 58 have none, most of them page behaviour that the test runner cannot load (`ROADMAP.md`, gap 106). This section's own fixes each have one. |
| 8. Save changes pass round-trip tests | FOUND | Run: `--roundtrip`, `--test-structural`, `--test-edits`, `--test-terrain`, `--test-dungeon`, `--test-water` on every map of four clients, each ending byte for byte as the file; every save in the program is read back before it is kept. Section 21 |
| 9. ROADMAP.md: implemented, partial, blocked, planned | FOUND | `ROADMAP.md`, "Where it stands: implemented, partial, blocked, planned" (2026-12-20), over the numbered gaps. |
| 10. FORMAT_SPEC.md of verified layouts | FOUND | Each statement with its `path:line`; what the code does not establish is listed as unknown; the NPC list's middle removal added 2026-12-20. `FORMAT_SPEC.md` |
| 11. TEST_RESULTS.md of real outcomes | FOUND | One dated part for each section's runs, with the numbers seen and what was not run. `TEST_RESULTS.md` |
| 12. BUILD.md clean-machine instructions | PARTIAL | Followed on 2026-12-20 from a clean copy of the source (no `target`, `node_modules` or `dist`): `npm ci`, `cargo tauri build`, 6 minutes 8 seconds, the exe and both installers made. The PC already had Rust, Node, the Tauri CLI, NSIS and WiX: not tried on a machine without them. `BUILD.md` |
| 13. cargo fmt, clippy, test, release builds | FOUND | All run on the final code 2026-12-20 (`TEST_RESULTS.md`, "Sections 22 to 24"); the release build made from the clean copy, started, and the first milestone run in it. |
| 14. Commit milestones separately | PARTIAL | Sections 1 to 8 are separate commits (`3dc2384` to `daff02a`). Sections 9 to 24 were one uncommitted tree, the owner's rule being to commit only when told; on the owner's word of 2026-12-20 they are five commits by layer (formats, commands, headless starts, page, papers), since the sections changed the same files in turn (`STATE.md`, "The commits"). |
| 15. Original visual assets and icons | PARTIAL | Audited 2026-12-20: the interface's icons are `lucide-react` (ISC), the fonts Geist, IBM Plex Sans and JetBrains Mono (OFL 1.1), named in `README.md`. Where the Welcome page's knight (`src/assets/hero/knight.json`) and the brand pictures come from is not recorded. The owner, 2026-12-20: "leave it"; they stay, and the row stays partly met until their origin is written down (`QUESTIONS.md` 17). |
| 16. Compatible with real Shaiya clients | PARTIAL | Read, edited and saved on real clients of Episodes 4, 5, 6 and 8 (421 maps, 3,001 effects, 154 server maps), by readers written after the game's code. No saved map was loaded in the game itself. |
| 17. Synthetic fixtures labelled accurately | FOUND | Audited 2026-12-20: made-up files are built in the tests and named as such; real-data tests are named `real_tests` and read the samples only. Since the owner's answer of 2026-12-20 the 144 tests that read the sample clients are `#[ignore]`: a plain run counts them as ignored, not as passed, and asked for without the folder they fail (`BUILD.md`, "Checks"). Tests of other real folders are not all marked so (`ROADMAP.md`, gap 106). |

## 24. First milestone

| Requirement | State | Evidence |
|---|---|---|
| Inspect workspace, assessment and roadmap | FOUND | `ROADMAP.md`, "How it is built" and "Where it stands". |
| Professional native Rust editor interface | PARTIAL | A professional editor interface, run in every section; it is a page in a Rust program (Tauri 2), not a native Rust interface. Not met as written, by the owner's answer (`QUESTIONS.md` 1: keep and extend what exists). |
| Functional 3D viewport | FOUND | Run in the release build: the Studio picture of map 18 (535,842 triangles) and the Game picture (Direct3D 11) beside it. |
| Selection of a Shaiya Data directory | FOUND | Run: a client folder opened from Home and remembered ("app · cn"); an archive opened by its `data.sah`. The folder dialog itself is Windows' own and was answered by hand in earlier runs, by the page's command in this one. |
| Opening a real WLD file | FOUND | Run in the release build: Episode 6's `world\18.wld` (a copy in a scratch client), 8,874 things listed; `--test-all` of the release exe read 419 of 421 maps of four clients. |
| Field and dungeon detection | FOUND | Run: the release exe's `--inspect` says "field" for map 18 and tells 51 dungeons from 29 fields in one client; `Login2.wld` a dungeon. Sections 3, 21 |
| Terrain rendering where supported | FOUND | Run in the release build: map 18's ground drawn in both pictures; a dungeon has none. |
| A searchable object list | FOUND | The World Outliner. Run in the release build: "house" typed, "262 of 8,874 placed"; at 100,000 placements a search takes 6 to 21 ms (section 22's Outliner item). |
| Object selection | FOUND | Run in the release build: a row of the list chosen ("1 chosen"), Details names it; by click, box, lasso and rule in section 9. |
| A working transform inspector | FOUND | Run in the release build: X typed 789.09 to 790.5 and yaw −128.8 to −120 in Details, one undo step each, the step named by its values. |
| Moving and rotating a placement | FOUND | Run in the release build: Move by 2, 0, −3 (X 792.5, Z 863.22) and Turn by 15 degrees (yaw −105), one undo step each. The handles' drags and the keys were run in section 9; the keys did not take the test driver's key presses in this run. |
| Duplicating and deleting a placement | FOUND | Run in the release build: Duplicate (8,874 to 8,875, "1 thing added"), Delete (8,874, "1 thing deleted"). |
| Undo and redo | FOUND | Run in the release build: Undo brought the deleted row back (8,875), Redo took it out again (8,874), each button naming its step. Section 20 |
| Safe saving to a scratch copy | FOUND | Run in the release build: Save staged the scratch client's map ("All saved"); the staged copy is 1,187,171 bytes, 40 more than before (one building), opened again twice by the save, its `.bak` and `.orig` named. The scratch client's own files have their first SHA-256. "Save as…" was run in section 6. |
| Reopening and verifying saved changes | FOUND | Run: the release exe's `--inspect` of the staged copy: a field, 199 buildings, failed 0. The release build stopped and started again: map 18 opens with 199 buildings, row 2 at 792.5, 1.99, 863.22, yaw −105 and the copy as row 198. |
| Name missing inputs, continue other work | FOUND | `ROADMAP.md`, "Blocked", names what each blocked item needs; `QUESTIONS.md` holds the owner's choices; work went on around both. |
| Compilable source and runnable application | FOUND | Run 2026-12-20: a clean copy of the source built by `npm ci` and `cargo tauri build` into `data-studio.exe` (68,033,536 bytes), `world-editor.exe` and two installers; the exe started and this section's steps were run in it. The installers were not installed (`BUILD.md`). |

## What the readers did not read

- The Rust side of the server map's picture, of the road and river carve, and of the Game picture's effects, beyond
  a search.
- `src/features/servermap/terrain/live.ts` and `src/features/table/useVirtualGrid.ts`; rows that name them go by
  their comments.
- Whether the Game picture loads its scene in the background.
- Line numbers in `move3d.ts` and `flyCamera.ts` may be off by one or two.
