# Questions for the owner

Choices that were not the builder's to make. Each has the options, what was done meanwhile, and a recommendation.
Work goes on around them.

**Answered on 2026-12-20: "go with recommended".** The owner took every recommendation below. So:
- Question 1: A, the Data Studio is kept and extended; no new native editor.
- Question 13: an NPC is taken out of the middle of its list only in a save that changes the server map's rows
  with it (built and run on 2026-12-20: `TEST_RESULTS.md`, "An NPC taken out of the middle of its list"; the choices
  made in it are in section 17); no reorder of lists; no glam or rayon; the crates keep their names; the edit list stays in
  the tab; the four undecoded parts stay undecoded until one is needed.
- Question 5: no scaled copy of a model until the model tools are taken.
- Question 12: a choice beside "Play animations" between "as the game at 60 frames a second" (the default) and "as
  at 30" (built and run on 2026-12-20: `TEST_RESULTS.md`, "Animations as at 60 or 30 frames a second").
- Question 14 and question 4: the game's grass distances, walking height and speed are read from its exe when the
  Game picture or the walk is to match the game; until then the studio's own values stay.
- Every other choice stays as built.

**Answered on 2026-12-20, after the builder gave a recommendation for the two that had none (the owner: "yes"):**
- Question 3, the saves not covered: cover all three, "save the client" first. To do: read how "save the client"
  writes the client today (not looked at yet), then give it a backup to go back to and a read-back check; give a
  map put back from its kept versions its `.orig` and `.bak`; a label file's check by a reader waits until a
  reader of label files exists.
- Question 6, the outliner at 100,000: run it on a real map. The scratch client made for section 19 has map 18
  saved with exactly 100,000 placements (`HANDOFF.local.md`, "Added at the end of section 19"). Run on 2026-12-20
  (`TEST_RESULTS.md`, "The World Outliner at 100,000 placements"): every action stays under a quarter of a second
  but "By name" over 91,562 places (0.8 s); a Shift range stops at 20,000 and now says so.

**Answered on 2026-12-20, after the last section was closed** (the owner, to the seven choices of `STATE.md`):
- Settings without a project: "yes". Done: Settings is a row of the sidebar and opens with no project; only its
  "Old client" part waits for one (seen in the program; section 15 below).
- The Welcome page's knight and the brand pictures: "leave it". Nothing is changed and nothing is replaced. Where
  they come from is still not written anywhere (section 17).
- Real-data tests: "go with recommendation". Done: the 144 tests that read the sample clients are `#[ignore]`, and
  fail when asked for without the folder (section 17; `BUILD.md`, "Checks").
- Asked back by the owner, answered in words by the builder, and then answered by the owner on the same day:
  - The installers carry `world-editor.exe`: "go with recommendation so include it". Nothing had to be built:
    both installers made on that day already carry it (section 16, corrected there).
  - "Original" in the Game picture's light: "leave it". The name stays.
  - Committing: "yes do it". Sections 9 to 24 were committed on this PC in five commits, by layer. Not pushed.
  - A try of a saved map in the game: "understood". Still not run by anyone; it is the owner's to do.

## 1. Must the editor's interface be a native Rust one?

The specification's first milestone asks for "a professional native Rust editor interface", and section 2 recommends
wgpu, winit and egui with docking. The same specification says: "If a Rust project already exists, inspect its
architecture … Preserve working functionality and extend the existing architecture", and calls its technologies
"recommended, subject to existing project compatibility".

What exists: a Rust program (Tauri 2) whose interface is a web page (React), with two 3D pictures: "Studio"
(three.js, in the page) and "Game" (Direct3D 11, a Rust child process drawing as the client does).

- **A. Keep and extend what exists** (done meanwhile, and recommended). Every requirement is built into the Data
  Studio. The line "native Rust editor interface" then stays not met as written, and `ACCEPTANCE.md` says so.
- **B. A new native editor** (wgpu, winit, egui, the named crates, a `world-editor` command). The format readers and
  writers in `crates/` would be reused; every panel, tool, picture and test of the interface would be built again,
  and the two editors would have to be kept in step or the old one dropped.
- **C. Native where it shows most:** keep the Data Studio, and make the Game picture (already Rust and Direct3D)
  the editing viewport with its own Rust-drawn handles, leaving lists and panels in the page.

Why A: the specification's own rule for an existing project, and nothing that works is thrown away. B is the only
one that meets the line word for word; it is months of rebuilding before any new requirement is met.

## 2. May the list of a map's placed things be merged into this branch?

The searchable object list (first milestone; `ROADMAP.md`, gap 2) was built in its own session on the branch
`refs/heads/claude/magical-matsumoto-c280a9` (commits `170453a` and `c97f7a9`), not pushed. It is not in this
branch's build and has not been run or checked here. It also changed `ROADMAP.md` and `MapPage.tsx`, which this
branch changed too, so the merge needs both sets of changes put together by hand.

- **Merge it here** (recommended), then run it on a real client and review the joined result.
- Leave it apart.

**Answered on 2026-12-18: merge it.** The owner chose "Merge it"; it is in this branch as commit `2c628e7`, the two
sets of changes put together by hand, and the list is now the workspace's World Outliner (run in `TEST_RESULTS.md`).

## 3. The choices made for the safe save of a map

The specification's save steps (section 6) are built for both ways a client's map is saved (`ACCEPTANCE.md`, "The
safe save"). Five choices in them were not the builder's to make; each is in the build as recommended and can be
changed without touching a saved file.

- **Where a save into the change list keeps its `.orig` and `.bak`.** That save replaces no file: it puts a copy in
  the studio's own work folder for the client, and the client is written only by "save the client". So there is no
  file to keep the two beside. Done, and recommended: in that work folder, as `map-backups\<8 hex>-<map>.wld.orig`
  and `.bak` (the client's own file the first time, and the map as it was before each save); the save's message
  names both. The other ways: beside `data.sah` in the client's folder (the studio would write into the client's
  folder at a save that is not "save the client"), or none (the list's Undo is then the only way back, and it goes
  back to the client's file, not to the save before).
- **One `.bak`, not a numbered row of them.** Each save moves the `.bak` on to the file it replaced, and only once
  the new file is written and has passed its check under its temporary name. A save that fails after that puts the
  `.bak` back as it was. A save the program does not live to end, stopped after its backups were kept and before the
  new file took its place (for a Save as, the moment of the rename and its tries), leaves the `.bak` holding the file
  as it is: the `.bak` before it is gone, as it would be after a save that ended. The `.orig` is never touched. The
  other way: `.bak`, `.2.bak` and so on, as the table files keep them; nothing is ever lost and the folder fills.
- **A map with the kept edits of a stopped save is not saved again with other edits until they are brought back or
  dropped** (in its Edit view). Done, and recommended: the kept edits are never written over by a later save. The
  same edits saved again are that save's, and it runs. The other way: any later save takes their place without a
  word.
- **Five tries, 150 ms apart**, when another program holds a file that is to be put in its place (about 0.6 s
  before the save says so). Any other failure is said at once, as it is. This is in the one function every file the
  studio writes whole goes through, so it holds for all of them, not only maps. The other way: more tries or a
  longer wait, for a slower disk or a slower virus scanner.
- **The label files of a Save as are part of the save.** A named box taken out moves the lines of the map's label
  files, and a Save as writes those files beside the copy. Done, and recommended: they are written first, each as
  the map is (read again, compared, its own `.orig` and `.bak` kept), and when a later file of the save is not
  saved, the ones written before it are put back as they were, so the map and its label files never part. The other
  way: the map first and the label files as they come, which can leave a new map beside old labels.

Not covered, and waiting for a word that it should be: the copy of a map put back from its kept versions is staged
through the same checked write (written, read again, compared) but keeps no `.orig` or `.bak`; a label file is read
again and compared byte for byte, but no reader of label files opens it; and "save the client" itself (the change
list written into `data.saf`, or into a folder client) was not part of this work.

## 4. The choices made for the camera and the viewport

Section 8 of the specification is built (`ACCEPTANCE.md`, "The camera and the viewport"). These choices in it were
not the builder's to make; each is in the build as recommended and is one line to change.

- **Ctrl+Shift+S.** The specification gives it to Save as; the studio already had it for Save all, on every page.
  Done, and recommended: with the keys on the map it is the map's Save as, anywhere else it stays Save all (the
  specification says to settle such a clash by where the keys are). The other way: Save as everywhere on the map's
  tab, and another key for Save all.
- **What "Save as" saves on the map's page.** A map is two files there. Done, and recommended: both, the server's
  map and the client's world file, as new files in one chosen folder, the tab's own files and edits left as they
  are. Nothing is written when a file of either name (or a label file the save would write) is in the folder, or
  when edits of the client's map no longer apply. The other way: a file dialog for each of the two.
- **Walking: eyes 1.7 steps over the ground, 8 steps a second.** No game evidence was read for either; the numbers
  are the builder's (`EYE_HEIGHT` in `MapStage.tsx`, `WALK` in `flyCamera.ts`). The game's own run speed and camera
  height would be the honest values once read from a game exe.
- **The grid's lines: every 10 steps, a heavier one every 100.** The builder's choice (`overlays/grid.ts`). The
  other way: the ground's own sample spacing.
- **Alt over the body of a chosen thing copies it; Alt anywhere else orbits.** The specification gives Alt with the
  left button to both. Done, and recommended: a drag that starts on a chosen thing's body or handle is the copy; on
  empty ground, a corner block or the turn ring it never copies. So over a large chosen area Alt cannot orbit.
- **A camera bookmark keeps a place and a direction.** Gone to, it is shown in perspective and not walking: the
  size of an orthographic picture is not kept. The other way: keep the projection and the size too, which changes
  the kept file.
- **After Duplicate, Paste or an Alt copy of one thing, the copy is the one chosen** (it was nothing before). With
  several, the copies are the chosen ones, as before.
- **A copy of a server row is the last row of its list.** It was put under the row it copied, and the map's
  gestures then chose and showed another row. The table's own "Duplicate row" still puts its copy under the row.

## 5. The choices made for moving, turning and choosing

Section 9 of the specification is built on the server map's 3D page (`ACCEPTANCE.md`, "Moving, turning and
choosing placed things"). These choices in it were not the builder's to make; each is in the build as recommended.

- **The middle handle is the free move**, in the plane facing the camera. The other way: no free move, only axes
  and planes.
- **Inside a plane square the square is meant**, unless the pointer is within 3 pixels of an arrow; outside the
  squares an arrow has 8 pixels. The handles are 0.18 of the distance to the camera long.
- **Pitch and roll as numbers:** pitch is positive with the nose up; roll is a turn about the thing's own forward,
  counted the way the yaw is counted about the vertical. The client's files store no angles, only forward and up,
  so the signs are the studio's.
- **The repair** keeps the stored forward where it has a direction (else it writes 0, 0, 1) and writes an up of
  0, 1, 0 (0, 0, 1 for a forward that stands upright). It is never done unasked. The other way: make the up from
  the stored up's part across the forward where there is one; the game's own loader does that already for a basis
  it can make, so a row it can make needs no repair.
- **A row of the server's map under a group's handles** moves over the ground in whole steps and turns about the
  vertical (an NPC's angle); a lift or a tilt asked of it leaves it where it is, and the page says so. A portal or
  a ladder among the things chosen refuses a turn of the group. An area is carried round a pivot and not turned.
  The other way: refuse the whole change when any server row is among the things chosen.
- **Many chosen snap the step they take**, not each its own place, so they keep their places to one another. One
  place alone snaps its place to the grid.
- **A pivot set by hand stays** until "Clear" or Escape, also when other things are chosen.
- **Hidden and locked things are kept for the session only**, by row number, and are all shown and unlocked again
  when rows are added or taken out, with a message. The other way: keep them in the project; that needs rows with
  an identity of their own (`ROADMAP.md`, gap 14).
- **A locked thing cannot be the row selected** by any way (the picture, the list of everything placed, Find), and
  locking one half of an NPC, a portal or a ladder locks the other. The other way: let it be selected and looked
  at, with every field greyed.
- **A click on a model's body chooses it**, before an area of the server's map drawn around it, and after a
  server row's own mark under the pointer. In the Select tool a box or a line may begin on a model.
- **The Select and Size tools show no move or turn handles** on a client place; Move shows the arrows and squares,
  Rotate the rings.
- **A scaled copy of a model** (the specification: "may create a scaled copy of a supported asset after
  confirmation") is not built. Recommended: leave it until the model tools (section 16 and after) are taken, since
  it writes a new model file into the client; say if it is wanted sooner.

## 6. The choices made for the World Outliner and the Details panel

Section 10 of the specification is built on the server map's 3D page (`ACCEPTANCE.md`, "The World Outliner and the
Details panel"). These choices in it were not the builder's to make; each is in the build as recommended.

- **What goes under which heading.** Music zones, ambient sounds and sound zones are all "Sound zones". Both lists
  of swaying models and the moving buildings are "Animated objects". The server's ladders have a heading of their
  own, and a list the studio does not know goes under "Other lists". The other way: a heading for each list.
- **"Restricted zones" holds every zone of the client's zone file that lies on the map**, whatever its restricted
  value is (the value is shown in its card). The other way: only the zones whose value is not 0.
- **Zones and a dungeon's pieces are listed, shown and looked at, and not edited here.** A zone is edited on the
  zone file's page and a piece in the dungeon builder. A piece has no eye: the dungeon is drawn as one model.
- **A row with no place of numbers is not listed**; its heading says how many there are.
- **The eyes are for the session.** What is hidden comes back when the map is opened again, as section 9's Hide.
  The other way: keep it in the outline's file.
- **A hidden thing cannot be chosen from the list** (it says so); a Shift range takes at most 20,000 rows.
- **A model that is drawn can be clicked** whether or not the marks of its list are switched on.
- **Every group is open while a search is typed**, and closes again as it was when the text is cleared.
- **Folders and labels are the editor's own**, kept in `outline.json` in the studio's folder of the map, with the
  grouping and the closed groups. Nothing of them is written into the client's or the server's files, so another
  PC does not have them. The other way: a file beside the map in the client, to travel with it.
- **How a kept thing is found again.** A map's files know a thing only by its list and row, and rows shift. Each
  kept thing also says its name, its place and how many rows its list had. It is its own row while that row has
  its name and place; else the row with that name at that place; else its own row with that name, but only while
  the list has as many rows as before (it was moved). Otherwise it is not guessed: it is kept, marked as gone, and
  counted in the list with "Forget them". So a label never goes to another thing of the same file, and at times a
  label is shown as gone though its thing is still there (moved and a row taken out before the outline was kept).
  The lasting answer is a row identity of its own (`ROADMAP.md`, gap 14).
- **Two things of one file on one spot** cannot be told apart; a label of one may be shown on the other after
  rows shift.
- **A value typed for many is the same number for each** (not a step from where each is). Yaw, pitch and roll are
  given to the client's places only; a row of the server's map among them moves in whole steps over the ground.
- **Putting a value back:** X, Y and Z each, and the rotation as one (the files hold a forward and an up, not three
  angles). It is one edit, undone like any other. It is not offered after a row was added or taken out before the
  save, since the file's row is then not known by its number. A server row's field goes back by the table's own
  list of changes.
- **The 100,000 placements were made-up rows** in the real list in the program's window, since no map at hand has
  that many. Say if a real map of that size should be made for the test (a scratch copy of a field with its grass
  multiplied).

## 7. The choices made for the Content Browser

Section 11 of the specification is built in the dock under the server map's 3D page (`ACCEPTANCE.md`, "The Content
Browser"). These choices in it were not the builder's to make; each is in the build as recommended.

- **A replace is one edit that names two files**: the file the rows name now and the file they are to name. If one
  of the rows names another file by the time it is written (rows were added or taken out since), the whole edit is
  refused and nothing changes. The other way: replace by row numbers alone, which could give a new file to the
  wrong thing.
- **The new file is looked up by its name in the list of the map written**, whatever the case of its letters, and
  added after the last name when it is not there. A number of one map is never used on another.
- **A name no row uses any more stays in the map's list** (`ROADMAP.md`, gap 42). Taking it out would move the
  number of every later name and every row that uses one. The other way: a separate, asked-for "clean the list".
- **A new name is not added when its number is one that a row the client passes over already names.** Such a row
  would be shown from then on; the replace is refused with the reason, and a file the list holds can be used
  instead.
- **The studio keeps one copy, the last one**, in its own folder (`world\clip.json`), for every client and map. It
  holds file names, places from the middle of the copy, the forward and up of each row and its other values.
  Read back, it is checked row by row, and anything that is not a whole copy (or has more than 20,000 rows) is not
  pasted. The other way: a copy for each client, or a list of the last few.
- **A kept copy is pasted as a copy of another map is**: the same question before it is written, the same refusal
  when it would stand off the map or name a file the client lacks.
- **What was placed lately, the favourites and the grid or list are the studio's own**, kept on this PC; nothing of
  them is written into a client.
- **A label stays on a thing whose file was replaced**: it is the same row at the same place. (Before this, a
  thing whose name changed was shown as gone.)
- **"Keep it in view" is on** in the preview: a moving model's frames carry its travel over the map, and without
  it a bird leaves the view in a second. Off shows the frames as the file has them.
- **The side shows the preview on the left and the facts and actions on the right**, so the play bar and the
  buttons are seen without scrolling in a dock of the usual height.
- **The report lists; it repairs nothing.** A line's rows can be chosen, and the report copied as text.
- **Importing a model of a name that already waits in the change list replaces the waiting one**, and says so.
- **The ghost is a see-through copy tinted yellow**, standing as a placement would be written (facing +z,
  upright). It is the studio's own drawing, in the Studio picture and on top of the Game picture.

## 8. The choices made for the terrain editor

Section 12 of the specification is built in the Terrain panel of the server map's 3D page (`ACCEPTANCE.md`, "The
terrain editor"). These choices in it were not the builder's to make; each is in the build as recommended.

- **One stroke of coverage is one edit that carries the alpha it left**, slot by slot, and the samples of the slot
  grid that make the game draw the slot there (one even sample in each patch reached, taken from the slot the patch
  names most). Without the grid's part the game would not draw a slot painted where it was never used. The other
  way: paint the alpha only and leave the grid to a second tool.
- **A stroke does not add up**: the alpha it leaves is the opacity times the strongest touch of the brush, so 60%
  gives 153 however often the stroke passes. The other way: each pass adds, as some painters do.
- **"Clear the slots above" is on by default**: the game draws higher slots over lower ones, so a paint of slot 3
  under an opaque slot 4 would not be seen. It lowers the slots above by the same share, in the same edit.
- **The studio makes no coverage texture** (`ROADMAP.md`, gap 44). A slot without one is painted through the slot
  grid, and the panel says what the game then draws. The other way: copy another slot's file and clear its alpha;
  its colour blocks, which the game adds to the detail texture, would then be another slot's.
- **A patch's fringe slot is drawn always.** Game.exe draws a neighbour's slot in a patch only while a value of the
  scene node is under 200, which was not followed further; the studio draws it at any distance. A coverage texture
  that is missing is drawn opaque and dark, as a null texture reads.
- **The ground is lit by the field's light texture alone**, as the game lights it; "Shade by shape" adds the
  studio's own shading, and it is on by itself while a shaping brush is chosen, so a rise can be seen.
- **Baking saves a PNG** of the whole ground as blended, rows from the map's low z (`ROADMAP.md`, gap 46). The other
  way: bake into a texture the client reads, which needs a decision on which one.
- **A new slot's texture is named as the map names its others** (`.tga` on these maps; the client reads the `.dds`
  of the same name from `Terrain\detail`).
- **Sampling is Ctrl+click** (the slot on top under the pointer; with Set height, the ground's height): Alt is the
  camera's.
- **Erosion is a slide**: ground steeper than the brush allows moves down to its lowest neighbour. No water or
  sediment is modelled.
- **Plateau raises only**: ground under the height of the first click comes up to it, higher ground stays; Flatten
  does both. **Slope** rises the way the drag first went, by the angle typed. **Noise** gives the same bumps for one
  seed and feature size, so a stroke can be repeated.
- **The curve is a Catmull-Rom line through the points clicked**, and "a bed" takes its height from the points'
  own heights along it.
- **A mask is any picture**: its brightness is the brush's strength there, stretched over the brush's square and
  turned with it. At most 256 pixels a side are kept.
- **A stroke that would touch more than 1,200,000 alphas is taken back** with a note, as its edit would be too
  large to keep; a fill of a whole 2048 map is under it.

## 9. The choices made for the dungeon floors

Section 13 of the specification is built in the "Dungeon floors" window of the server map's 3D page (`ACCEPTANCE.md`,
"The dungeon floors"). These choices in it were not the builder's to make; each is in the build as recommended.

- **A layout's floors are its collision when any of it can be stood on, else what is drawn**, file by file (224 and
  10 of the 234 layouts measured). The window can be told otherwise: the collision, what is drawn, or both, which
  adds what is drawn in the nodes that have no collision (41 layouts gain a storey so). The other way: mix the two
  triangle by triangle, which needs a rule for a drawn floor lying just over its collision (`ROADMAP.md`, gap 50).
- **A drawn triangle is a floor only where its stored normals bear out its winding** (99.4% do). The rest are
  never floors, and the window says how many there are.
- **The slope that can be walked is the specification's**: facing up and no steeper than 60 degrees. The game's own
  limit was not read from Game.exe (`ROADMAP.md`, gap 51).
- **A storey is where level floor lies**: floor within 15 degrees of level, gathered by height in steps of 0.5; two
  storeys are at least 4.0 apart, each holds at least 2% of the level floor, and at most 12 are listed. A storey's
  band runs from 1.0 under its floor to 1.0 under the next. The other way: storeys by room, which the file does not
  name.
- **A storey shown alone cuts the picture at its band** and limits the pointer, the Place tool, "To ground" and
  clicks to it. Changing where the floors are read from shows every floor again.
- **"Hide the ceilings" hides whatever leans over by more than 10 degrees**, so a dome's sides go with its top. The
  collision's own "ceiling" is stricter: facing down within 60 degrees of straight down.
- **The collision's picture is lifted 0.04** along each triangle's facing so that it shows on a drawn floor at the
  same height, with a switch to see it through what is drawn.
- **"Go" keeps the camera under the floor above** when every floor is shown, and "Camera up a floor" steps from the
  storey the camera was last sent to, or else from the height of what it looks at.
- **"Put here" changes the height alone**, as one edit of the map's `.wld`; nothing in this window writes a `.dg`.
- **The small map is drawn from above, floors grey by height and slopes amber**, 256 pixels in the window and 1,024
  saved, as a PNG where the save dialog says (`ROADMAP.md`, gap 53).
- **What each triangle is, the storeys and the small map are worked out in Rust; the pointer's floor is found on
  the page**, in a grid of cells over the floors' triangles, so that it follows the mouse without a call.

## 10. The choices made for the water and the environment

Section 14 of the specification is built in the "Water and environment" window of the server map's 3D page
(`ACCEPTANCE.md`, "Water and environment"). These choices in it were not the builder's to make; each is in the
build as recommended.

- **A map's own layout is always a copy, named `<map>_water.wtr`** (then `<map>_water2.wtr` and so on, the first
  name no file has), kept beside the layout it was copied from. A copy is made even when no other map names the
  layout: a layout with any other name is never written. The other way: write a layout in place when the map is
  the only one naming it, which would change a file of the original client.
- **Once a map has its own layout, another tile size is written into that same file**, not into a new copy each
  time.
- **A tile size is taken from 0.01 to 100,000.** The game checks nothing; these bounds are the editor's own, to
  keep out 0 (the game divides by it), negative sizes and numbers that are not numbers.
- **The water has no height to set.** The game draws it at height 0, a constant in its code, and no file holds
  one. The window says so and offers no field. The other way: move the ground instead, with the terrain tools.
- **The file's two fog distances stay editable**, although Episode 6's game reads them and never uses them (its
  fog is the player's own option). The window says so beside the fields. They may matter to another episode's
  game, which was not read (`ROADMAP.md`, gap 57). The other way: show them and not edit them.
- **The fog's colour is the file's third colour**, the one the game hands to its fog. The first two are shown and
  not edited, since no use of them was found.
- **A dungeon whose file holds no sky names is not given any.** They would be 768 bytes added after its fog, and
  the editor adds nothing to a file that the original did not hold there. The other way: add them on request.
- **The preview draws what the game was read to do, and says where it does not**: the dome's shape, the clouds'
  blending, the clouds staying over the camera, and the empty picture taking the fog's colour are its own
  (`ROADMAP.md`, gap 61). The preview's fog offers the game's three distances and the file's own two.
- **The fog, sky and cloud settings moved** from the "Atmosphere" window to this one, which now holds everything
  of section 14; the Atmosphere window keeps the rest and points here.
- **The Game picture is handed a map's own layout as a file beside the map** in the studio's temporary folder,
  since the client does not hold it until the client is saved. Only a plain file name is written or read there,
  and both files go when the picture has read them.
- **An own layout no map names any more is left where it is** (`ROADMAP.md`, gap 59). The other way: take it out
  of the change list when the map stops naming it, which would need the same check of every other map.

## 11. The choices made for monsters, NPCs and the server's map file

Section 15 of the specification is built on the server map's 3D page (`ACCEPTANCE.md`, "Monsters, NPCs and the
server's map file"). These choices in it were not the builder's to make; each is in the build as recommended.

- **A server NPC and a client NPC are one when they are of the same type and id and stand within the same few
  steps**, the nearest winning, and a client row is one server NPC's only. Neither file names the other's row, so
  this is the editor's rule (`ROADMAP.md`, gap 62). Two rows that cannot be told apart are left unpaired: each is
  then moved or deleted alone, and nothing of another NPC is touched. The other way: pair by row number, which the
  real maps do not keep.
- **A monster area's name is its first monster and count, and how many more kinds it holds** ("Maneating Wolf x3
  +1 more"; "No monsters" for an empty one), hidden beyond 450 steps. The other way: every monster of the area in
  the name, which covers the ground on a crowded map.
- **Monster models and NPC models have a switch each**, both on at first, and a monster drawn with its model has no
  dot. The specification names the NPC models as optional; the monsters' switch is there because a map of several
  thousand models is slow on a weak machine.
- **A new monster area is as high as most of its map's** (2 where the map has none). The game reads the two heights
  and does not use them, and what the server does with them is not known (`ROADMAP.md`, gap 64), so the editor
  copies what the real maps do: of 29,991 areas measured, 24,826 are exactly 2 high. The other way: let the height
  be 0, as a drawn box on the ground is, which 133 real areas of one client are.
- **A file to save must be, byte for byte, what the edited map writes.** One that reads as a server map and differs
  is refused like one that does not read. The other way: only read it back, which would let through a file that
  reads and is another map.
- **A table file saved to disk is read again and put back as it was when it does not hold what was written**
  (`ROADMAP.md`, gap 72). This is for every table file the studio saves in place, not the server map alone.
- **Steps of both files made one right after another are undone and redone whole, one after another**; with any
  other edit between or after them each file is stepped apart, as before (`ROADMAP.md`, gap 70). The other way: one
  history for both files, which is the work of section 20.

## 12. The choices made for effects and animation

Section 16 of the specification is built on the Effects page, the effect inspector and the 3D map page
(`ACCEPTANCE.md`, "Effect and animation editor"). These choices in it were not the builder's to make; each is in the
build as recommended, and each can be changed later without touching a file of the client.

- **A placed effect plays again and again in the studio's pictures; the game plays it once**, unless one of its
  emitters goes on without end (`Game.exe` `0x45dd29` to `0x45ddfa`). An effect that played once and was gone would
  leave the editor with nothing to look at. The preview says so under "The studio's own". The other way: play it
  once and offer "Play again".
- **How fast a moving building or a vertex model moves depends on the frame rate, in the game as in the preview.**
  The game takes one step on a drawn frame once the frames' whole milliseconds reach the file's (33 ms in every
  motion file of the Episode 6 client): at 60 frames a second that is a step every 48 ms, about 20 a second; at 30
  frames a second, about 30 a second. The preview steps on the page's own frames, so on a fast screen it shows the
  faster of the two (a step every 33 to 35 ms was measured). Recommended next, and not done: a choice beside "Play
  animations" between "as the game at 60 frames a second" and "as at 30", the first by default, since no frame cap
  was found in the game's code. The other way, as now: the page's own frames, said under "The studio's own".
- **Nothing moves under the Game picture.** The studio's own renderer draws no moving building and stands every
  monster and NPC in one pose (`ROADMAP.md`, gap 73); the words under the switch say "Not played in the Game
  picture" there, whatever the switch says. The other way: hide the switch under the Game picture.
- **Every copy of a vertex model shows the same frame, and all who share a look stand in the same pose.** The game
  counts each copy and each creature alone. One count for each file and each look keeps a map of 2,500 copies of a
  grass model at one write a frame. The other way: a count for each copy, which is that many writes.
- **A map keeps at most 256 MiB of standing poses, 48 poses a look.** Looks past that stand still and are counted
  as "left still". The other way: no limit, which a map of several hundred looks would not fit into memory.
- **A moving building whose motion file is missing or does not read is not drawn**, as the game passes such a row
  over; one whose motion gives no number (a move of no length) is not drawn either, which is the studio's own choice:
  what the game draws then was not found. The page counts the rows it does not draw.
- **A frame is never counted longer than a tenth of a second, and nothing moves while the page is hidden.** A page
  that slept goes on where it was. The game counts a frame of over a second as a tenth (`0x40CA8E`).

## 13. The choices made for the file's own bytes, the formats and the libraries

Sections 2 to 6 of the specification (`ACCEPTANCE.md`, the first five tables). These were not the builder's to
make. Each is in the build as recommended.

- **An NPC is taken out only when it is the map's last one.** The server pairs a map's NPCs with its own rows by
  their order, as it does portals and ladders, so taking one from the middle moves every later NPC onto another
  server row. The writer for it is written and tested; the Edit view does not offer it. Recommended: offer it only
  together with the server map's rows changing in the same save (your rule: client and server change together or
  not at all). The other way: offer it with a warning.
- **No list of a map can be reordered.** The specification asks that rows be inserted, deleted and reordered
  without losing bytes. Rows are added and taken out; a reorder is not built, because for no list is it proven
  that the game and the server do not read meaning into the order (for three lists it is proven that they do).
  Recommended: leave it. The other way: reorder the lists nothing pairs by order (buildings, trees, grass), at
  the cost of every later edit's row numbers.
- **A row's identity lives in the tab, not in the file.** A row the file held is known by its place in the file
  the edits began on; an added row by its edit. Nothing is written into the game's file for it, so two sessions
  number the same file the same way, and an identity does not outlive a save that changed the count. The other
  way: a file of the studio's own beside each map, with a number for every row, kept in step by every save.
- **A map with bytes after its last list is shown and never edited.** What the game does with such bytes is not
  known, and the studio writes no map whose every byte it cannot account for. Five of 132 maps of one private
  server's folder end this way. The other way needs the game's code read for that tail first.
- **Episodes 4, 5 and 6 are one format profile; Episode 8 is the other.** A client is one or the other by the
  number in its index, and the client's Inspector says which, with the four formats the two read differently.
  Tables are apart from this: an `.SData` has its own form in each of the four episodes, chosen table by table.
  A profile for a modified client is added when a difference is verified in its files; none was.
- **wgpu, winit, egui, glam and rayon are not used** (question 1 for the first three). The studio's Game picture is
  Direct3D 11 and its own matrices; its parallel work is on threads of the standard library. Adding glam or rayon
  is a new dependency, which needs your yes, and nothing built so far is slower or less right for lacking them.
  Recommended: none of them. If you want them, say which.
- **The list of a map's edits is kept by its tab.** The specification asks for a world document that does not
  depend on the UI. The file's bytes are the document and every edit is made on them by Rust, proven by Rust and
  saved by Rust; what the tab keeps is the list of edits not yet saved (for Undo, for the save's proof, for
  recovery after a crash), which is what makes one map's two halves undo as one. Moving that list into Rust
  changes where it lives and nothing a user sees. Recommended: leave it.
- **Four parts of a map are kept and not decoded**: the twelve bytes after the effects, the 28-byte records after
  the monster areas, the 36-byte spawn groups, and whether a layer's second name is its walking sound. Their
  meaning is not in the files; it needs the game's code read for each. Every save proves they did not change.
  Recommended: leave them until one is needed, then read the game for that one.
- **A height that would leave the ground's range is refused, not stopped at the limit.** A stroke, a road or a
  river that would put the ground below -200 or above 1110.7 changes nothing and says where. The other way: stop
  at the limit, which changes the shape that was drawn without saying so.
- **A water layout with no frame is not written.** The game's reader was not read for what it does with none.
- **Music is looked for in `Sound\Music` and sounds in `Sound\Back`.** On the evidence of the four sample clients
  (every music and sound name of maps 0, 1, 2, 18 and 45 of Episode 6 is there, and each episode has both
  folders), not of the game's code: its loader for them was not read.
- **A value that is refused goes back into its field.** In the Edit view and the Water window what was typed and
  not kept stays where it was typed, marked, until it is put right or Escape is pressed; the message that says why
  is not the only place that holds it.
- **The workspace's crates keep their names.** The specification's list (`editor_app`, `world_core`,
  `shaiya_formats`…) is "recommended"; each has its counterpart, named in `ACCEPTANCE.md`. Renaming 16 crates
  changes every import and no behaviour. Recommended: keep them.

## 14. The choices made for rendering and performance

Section 19 of the specification (`ACCEPTANCE.md`, "19. Rendering and performance"; the numbers are in
`TEST_RESULTS.md`, "rendering and performance"). Each can be changed later; each is in the build as recommended.

- **"At least 100,000" is the format's own limit, so it is exactly 100,000.** The studio's writer refuses a map
  that would hold more than 100,000 placements in its lists together (`world_write.rs` `MAX_PLACES`, the limit
  its reader has for the client's files), and now says so with the numbers. The pictures were measured at that
  limit (99,915 instances drawn). Nothing was measured beyond it, because no map can hold more. The other way:
  measure with made-up instances that no file can hold.
- **No level of detail.** The specification asks for it "where supported". The client's model files hold one
  shape each and no smaller copies, and nothing in the files names a distance at which a model changes. None is
  made up: a model is drawn as its file has it, or not at all. The other way: have the studio thin models far
  away, which would show the map differently from the game.
- **Nothing but grass is hidden by distance, and the grass's distance is the studio's own setting.** The game's
  own drawing distances are not in the files and its code was not read for them. Build > Performance has "Draw
  grass within N steps" (kept with the studio's settings; 0 means however far, which is how it starts). The
  Game picture fades its grass by distance as before. Recommended: read the game's exe for its distances when
  the Game picture is to match it for this.
- **All grass is drawn.** The Studio picture used to draw at most 20,000 grass rows and thin the rest; it now
  draws every one (the limit is the map's own 100,000), since the measured views hold 60 with all of it.
- **A label out of view is not drawn, and a label's size is worked out once.** The name labels over NPCs and
  portals cost a draw call each; the ones out of view no longer do (1,115 calls to 284 in a close view of map 1).
- **Uploads are spread by reading four files at a time, with no budget in bytes.** What is sent to the graphics
  card follows the files as they are read (four at once), and while map 1's 280 model files came in no frame took
  longer than 50 ms. A budget counted in bytes a frame was not built: nothing measured asked for it. Recommended:
  leave it until a map is found whose opening stutters.
- **What is freed, and when.** The picture of the map last looked at is kept, so coming back to its tab costs
  nothing; another map, project or client frees it, and its buffers on the graphics card with it (checked by
  counting them: as many are freed as were made). Inside one map nothing is put away to make room: a map's
  textures and shapes (326 MiB and 52 MiB on the largest sample) stay while it is open. The other way: a limit in
  bytes with the least recently seen textures dropped, which costs a read when they come back into view.
- **The Game picture's pick leaves out a hit that lies outside its triangle's own box.** Its new tree over a
  model's triangles names the same nearest distance as trying every triangle, for every hit that counts; a ray
  that only grazes an edge, where the arithmetic puts the point just outside the triangle's box, is now a miss
  (the writer of that change counted 12 to 25 such rays in about 75,000; not counted again here).
- **The Game picture reads its map whole before its first frame, and its ground is one buffer.** Progressive
  loading, the ground first, and ground in patches are done in the Studio picture, which is where a map is
  edited; the Game picture shows the map as the game would and opens in about a second on the largest sample.
  Recommended: leave it so until part 7 (the game's own renderer) replaces this tool.
- **"Measure the whole map" looks at each place from above and near.** 64 places, each looked at from the same
  height for 16 pictures, the longer of the page's and the card's time kept. It answers "where is this map
  heavy"; a view across the whole map is what "Measure this view" is for.

## 15. The choices made for undo, redo and the history

Section 20 of the specification (`ACCEPTANCE.md`, "20. Undo, redo, and document history"; what was run is in
`TEST_RESULTS.md`, "undo, redo and the history"). Each can be changed later; each is in the build as recommended.

- **Undo over a save takes that save out of the change list at once.** With no edit of its own left, a map's Undo
  steps back over the tab's last save of the client's map: the change list holds again what it held before that
  save, every file of it (the map, its label files, the coverage its paint changed, its water layout), and the
  save's edits are the tab's own again, not saved. So "undo, then save again" is not needed to get the old bytes
  back: they are back when Undo is (run: all eighteen copies of the test project's list had their first SHA-256
  again). The other way: leave the list as saved and only put the edits back in the tab, so the list changes at
  the next Save; then the list would hold for a while a map the tab no longer shows. Recommended: keep it as built.
- **The server's half of a save is not stepped back by Undo.** The server map's own Undo works on after its save
  (its session keeps its steps) and the next Save writes what is shown; the file as saved is not written by Undo.
  A change of both halves stepped back over a save is taken back whole on the screen: its client half leaves the
  change list at once, its server half waits for Save, and the save status says so. The other way, a kept copy of
  the server's file put back by Undo, would make Undo write a file of the project, which nothing else here does.
- **The history memory is held in memory for the run, 256 MB unless set** (0 to 16,384 MB; 0 keeps no save, and
  Undo then stops at each save; with less room the oldest saves go at once; a save larger than the whole is not
  kept, and its message says so). It is not kept across a restart: after one, Undo starts at the files as they
  are. The other way: keep the copies on disk beside the change list, so Undo over a save outlives a restart; it
  costs the disk and one more thing to keep in step with the list. Recommended: leave it until it is asked for.
- **The history memory is set in the History panel, and in Settings.** The Settings page opens only when the
  client was opened as one of the studio's "projects" (Home, "Keep as a project…"); a client opened straight from
  its archive or its extracted folder has no such page. The owner, 2026-12-20: "there is no projects, just
  extracted folders and archives". So the field is in the History panel itself, and the words of a save that was
  not kept point there. Open, and the owner's: whether Settings should open for every client (its parts that are
  the studio's own: the table editor, the text editor, undo after a save, opening from Windows, keys), and
  whether "project" should stay a word of the studio at all. Recommended: let Settings open always and show its
  "Old client" part only where there is one; not done here, since it is not section 20's.
  **The owner, 2026-12-20: yes.** Done on that day: "Settings" is a row of the sidebar, the map's Edit menu opens
  it with no reason against, the page is headed "Settings", and "Old client" is shown only with a project. Whether
  "project" stays a word of the studio is not decided.
- **A step back that is refused changes nothing; pressed again, the server's half goes alone.** When another tab,
  or the change list, changed the map after the save, Undo says "changed since that save … Nothing was changed"
  and keeps offering the step (it works again once the other change is taken back: run). For a change of both
  halves whose client half is behind such a save, the table's own Undo changes nothing either on the first press
  and says what the second will do; the second takes the server's half back alone, and says that its client half
  stays as it was saved (run). The other ways: never let the server's half go alone, which would hold every older
  step of the table behind a save that stays refused; or let it go at the first press, which is a refusal that
  changes something. Recommended: keep it as built.
- **The list's folders and labels have their own 200 steps, kept while the map's page is shown.** They are the
  editor's own record (`outline.json`), not the map's, so they are a third list in the History panel and are not
  saved with the map; closing the tab lets them go. The server map keeps its last 500 steps, the client's map
  every edit since its tab opened or since the oldest save the memory still holds.
- **History walks one step at a time.** A click on a step asks Undo or Redo for each step between, so a walk
  passes over saves and over changes of both halves exactly as the buttons do, and stops with words where a step
  is refused. It costs time on a long walk (the numbers are in `ROADMAP.md`, gap 104).

## 16. The choices made for the headless tests

Section 21 of the specification (`ACCEPTANCE.md`, "21. Quality assurance and regression testing"; what was run is
in `TEST_RESULTS.md`, "the headless tests"). Each can be changed later; each is in the build as recommended.

- **`world-editor.exe` is a small console program beside the studio's exe, not a second editor.** The
  specification names the tool `world-editor`. The studio's exe is a window program: started from a console it
  prints nothing there and the console does not wait for it. So `world-editor.exe` (429 KB in a debug build,
  `src-tauri/src/bin/world-editor.rs`, the standard library only) starts `data-studio.exe` beside it with the
  same arguments, hands it the console, waits and ends with its exit code. Every check is the studio's own code:
  there is one reader, one writer and one renderer, and a test of the tool is a test of the editor. The other
  way, a program of its own that links the formats, would test a second copy of the save path. Recommended:
  keep it as built. **Not decided: whether the installer ships it.** `cargo tauri build` builds it beside the
  studio's exe, and the installers (`bundle` in `tauri.conf.json`) do not carry it; to ship it, it goes into the
  bundle's `resources` or `externalBin`. Recommended: ship it, it is small and the commands are of no use
  without a console. Say if it should stay a developer's tool.
  **Corrected 2026-12-20, and the owner's answer ("include it"):** the sentence above was written from the
  configuration and is wrong. The bundler takes every exe of the package: the MSI built on that day lists
  `world-editor.exe` (422,912 bytes) beside the studio's exe, and the NSIS script copies it in and removes it on
  uninstall (`BUILD.md`). So it is included, with nothing set for it. Not seen: an installed copy.
- **`--test-gizmos` runs in the program's own page, in a window that is never shown.** The handles, the cameras,
  choosing by a rectangle and the pointer's ray are worked out in the page (TypeScript), not in Rust. A second
  copy of that arithmetic in Rust would test the copy. So the start opens the page the program was built with at
  its self-test's address, the page runs 774 checks of its own functions and tells the program, which prints the
  report and ends. It needs WebView2, as the studio does; a debug build reads its page from the page server. Its
  browser profile is a folder of its own in the temporary folder (about 11 MB), which stays after the run,
  because the browser holds it until the program ends; the next run uses it again. The same checks run under
  `npm run test:ui`. Recommended: keep it as built.
- **`--screenshot` draws with the Game picture's renderer and needs the map's client.** It takes
  `<client>\world\<N>.wld` (or a client and a map number), since a picture of a map is its models, textures and
  ground, which only its client has; a `.wld` alone is refused with those words. The camera looks at the map's
  first place from above and behind; there is no argument for the camera yet. An existing picture is never
  written over. Recommended: keep it; a camera argument can be added when a use for it is named.
- **`--test-all` tries every kind of file it knows and fails on any of them.** Maps with every trial, effects, and
  server maps, in one report. A kind the place holds none of is said ("none there") and is no failure. Of the
  sample clients, Episodes 4 and 5 hold no server maps and Episodes 6 and 8 hold 56 and 98; a server's own are
  tested with `--test-svmap` on its folder.
- **What ends with which code.** 0: everything asked for was tried and held. 1: a file was refused or a trial
  failed. 2: wrong arguments, or a place or file that is not there. Three rules follow from "a pass must have
  tried something", each in the build: a start that asks for one trial (`--test-terrain`, `--test-dungeon`,
  `--test-water`, `--test-edits`) and runs it on no map ends with 1, though every map says why it skipped it; a
  dungeon layout or a water layout the client holds and the reader refuses fails its trial (a damaged file and a
  damaged reader look the same); `world-editor.exe` ends with 3, and says so, when the studio ended with a code
  that is none of these (it stopped on an error, or was stopped). Recommended: keep them. The other way, a skip
  everywhere counting as a pass, lets a reader that stops reading go unseen.
- **`--test-effects` counts an effect no client reads and does not fail for it.** A sample client holds a few
  `.eft` files the game's own reader refuses; they are listed under "no client reads". The start fails when a file
  that reads does not come back byte for byte, or a changed value does not, or when no effect reads at all.
- **`--benchmark` asserts what is right, not how fast.** It prints milliseconds (the median of three) for reading,
  listing, moving, adding, removing and saving at 10,000, 50,000 and 100,000 places, and fails only when a count
  is wrong, a move changes other bytes, the 100,001st place is not refused, or the emptied map is not the file.
  No time is a failure: times differ from PC to PC and from run to run. On a client it times the largest map as
  it is and fills the smallest field to the three sizes, in memory and a scratch file. Recommended: keep it; a
  time limit can be added per PC once there is a number to hold.
- **File safety (case H) is tested under `cargo test`, not by a start of its own.** A locked file, a replacement
  that fails half way, staging data that is no map, a save interrupted between its files and a second try after
  a refusal each need a fault put in at one exact step, which the tests do through seams the program does not
  have in a release build. `TEST_RESULTS.md` names the test for each. The other way, a `--test-safety` start
  that locks real files in a scratch folder, would cover the locked file and the retry and none of the rest.
  Recommended: keep the tests; say if a start is wanted for the two it could cover.
- **A client's archive has no "go back to before this save" in the program.** A save of the client keeps
  `data.sah.before-<time>` beside the archive and checks what it wrote by reading it back; a save of a client
  kept as a folder now reads back every file it wrote as well, and takes all of them back when one differs.
  Going back to the kept index is done by hand (rename it over `data.sah`). An offer in the program is not
  built: it would have to say what else that index forgets (every later save). Recommended: build it with the
  change list's history, not as a button on its own.

## 17. The choices made in sections 22 to 24, and in the work owed from the answers

Each can be changed later; each is in the build as recommended. What was run is in `TEST_RESULTS.md`, "Sections 22
to 24".

- **An NPC from the middle of its list: how the save is held (answer 13).** The edit that takes the client's NPC
  out names the server map's NPC that went in the same step (its type, id and place). The writer refuses a row of
  another type or id. The page refuses the save of the client's map, and "Save as…", while the server's map is not
  saved or still holds that NPC. Three choices in it:
  - *The NPC is known again by type, id and place (within half a step).* A server NPC put back by an Undo of its
    half alone and then moved further than that is another NPC to the check, and the client's map would save.
    The other way, counting the server's NPCs of that type and id, refuses saves after an unrelated NPC of the
    same kind is added. Recommended: keep it; say if the count is wanted.
  - *A server NPC of that type and id with no place holds the save*, since it cannot be told from the one that
    went. It may be another NPC; the message says to give it a place or delete it.
  - *The Edit view's own Save does not write such an edit alone.* It asks for the tab's Save (Ctrl+S), which saves
    the server's map first.
- **A Shift range in the World Outliner chooses at most 20,000 things** (it did before; it now says so and names
  "By name" and "Choose all like this" for more). Recommended: keep the limit, a range of 90,000 rows took most of a
  second to draw as chosen in the run.
- **The frames choice is kept on this PC, not with the map**, and changing it starts the motions again from their
  first pose. The game was not found to fix its own frame rate (Episode 6's exe: a step is taken on a drawn frame).
- **An imported model's missing values.** A `.glb` or `.obj` with no normals, colours or texture coordinates is
  still imported: up, white and the picture's corner are written, and the model's collision is the drawn mesh.
  The import now says each of these. The other way is to refuse such a file. Recommended: keep it, with the words.
- **A new sound zone has a radius of 10 and a new music zone a box 64 wide, 50 below and 200 above its place**
  (`crates/studio-art/src/legacy/world_write/added.rs`): the studio's own first sizes, no file gives them. They are
  changed with the Size tool at once. Recommended: keep them.
- **The Game picture's sun, sky colour, day (sunrise 6:00, sunset 18:00), frost and snow are the studio's own**, in
  every light including "Original": an old client's map holds none of them, and how the game shows a season was
  not found. The tips of the controls now say so. Open: whether "Original" should be renamed, since it is not the
  game's own light. Recommended: keep the name until the game's light is read from its exe (question 14). The
  owner, 2026-12-20: "to what?". If it is renamed now: "Plain" (beside "Modern" and "Ultra"), which is what it
  is: the map's fog distances as they are and no change of colour, where the other two push the fog out three
  and six times and deepen the colours. One word in `GameViewBar.tsx`. The owner, on hearing that: "leave it".
  The name stays "Original".
- **Where the Welcome page's knight and the brand pictures come from is not recorded.** `src/assets/hero/knight.json`
  (a model with a painted armour texture) and `src/assets/brand/` came with the first public commit, with no source
  named. The specification asks for original visual assets and icons. The fonts and the icon set are named in
  `README.md` with their licences. **The owner's to say:** that these are original or licensed (then a line in
  `README.md` says so), or that they are replaced before a release. Nothing was changed.
  **The owner, 2026-12-20: "leave it".** They stay as they are; their origin is still not recorded.
- **Real-data tests that find no sample folder pass.** `cargo test` without `STUDIO_LEGACY_SAMPLES` reports them as
  passed; `STUDIO_REQUIRE_REAL_DATA=1` makes them fail instead. `README.md` and `BUILD.md` now say so. The other
  way, `#[ignore]` on each with a start that runs them, shows them as "ignored" in every run. Recommended: change
  to `#[ignore]` when the tests are next touched; it is eleven helpers and about 70 tests.
  **The owner, 2026-12-20: "go with recommendation".** Done on that day, and counted: it was 144 tests in 85
  files, not about 70 (138 that failed when the folder was demanded, and 6 of the Game picture's that returned
  without a word either way). Each is `#[ignore = "needs STUDIO_LEGACY_SAMPLES, …"]`, and each fails when asked
  for without the folder; `STUDIO_REQUIRE_REAL_DATA` is read by one test of another folder only. What it costs:
  the plain run no longer reads the samples even when the folder is named, so the run with real files is its own
  start (`BUILD.md`, "Checks"). What is left is in `ROADMAP.md`, gap 106.
- **Commits.** Sections 9 to 24 are one uncommitted tree by the owner's rule (commit only when told). A plan of
  commits by milestone is in `STATE.md`, "The program's final report".
  **The owner, 2026-12-20: "yes do it".** Committed on this PC in five commits by layer (`STATE.md`, "The
  commits"); not pushed.
- **The installers** (section 24's "runnable application", section 22's "release packaging") were built from a
  clean copy of the source on this PC and not installed, not signed and not tried on another machine. Still open
  from section 16: whether they carry `world-editor.exe` (they do, as built: section 16's correction). Recommended: sign and try them on a clean machine before
  anything is handed out; both are the owner's.
