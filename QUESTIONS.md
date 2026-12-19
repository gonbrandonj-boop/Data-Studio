# Questions for the owner

Choices that were not the builder's to make. Each has the options, what was done meanwhile, and a recommendation.
Work goes on around them.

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

