# M7: modelling, animation and effects inside the studio

Approved by the owner 2026-12-23 for local building, stage by stage. This document is the roadmap the owner asked
for before any code: the thirteen stages, where every requirement of the original brief lands, the architecture all
stages share, and what M6 still owed. The list of single capabilities and their state is `docs/M7_CAPABILITIES.md`.

Nothing here is committed, released or tried in the game. The game's own program is never changed: what the game
cannot hold stays in the studio's source project, and what goes to the game is a checked export.

## What the scope is

The owner's words: "The complete original master prompt, particularly sections 4A, 4B, 4C and 4D, remains the
authoritative scope for M7." The owner named the four headings on 2026-12-23 and confirmed that the four blocks
read here are the ones meant. The requirement IDs stay as they were:

| Label | The owner's heading | Block of section 4 it was read as | Requirement IDs here |
|---|---|---|---|
| 4A | Preserve and unify the working tools | "Full native 3D modeling, animation and effects" | A1 to A9 |
| 4B | Author original assets at professional depth | "Authoring capabilities and future acceptance evidence" (ten areas, each with its evidence) | B1 to B10 |
| 4C | Make the game conversion inspectable | "Shaiya-specific conversion and performance" (nine points) | C1 to C9 |
| 4D | Run three end-to-end production exercises | "Three production exercises": the original weapon, the animated creature, the costume variant | D1 to D3 |

### 4A, in short

| ID | Requirement | Stage |
|---|---|---|
| A1 | From an empty asset to a game-ready Shaiya asset inside the studio; Blender and 3ds Max stay a parallel way, never the only one | M7.2 to M7.13 |
| A2 | The way from the first empty scene through an editable source project, a game-compatible output and a linked record | M7.1 (source project, output), M7.2 (empty scene, linked record) |
| A3 | Both viewer entries (the file, the row) on one undoable document | M6, kept; M7.1 adds one editing view for both |
| A4 | Part, face, vertex, material, bone and clip identities survive edits | M7.1 (vertex, face), M7.2 (part), M7.6 (material), M7.7 (bone), M7.8 (clip) |
| A5 | A `.3DO` transform and UV change from either entry through preview, cancel, undo, redo, Save As, staging, reopening | M6 for the whole mesh; M7.1 for a selection |
| A6 | For each game and exchange format, both ways: what survives, what is converted, what is refused | M7.12; what exists today is in `docs/FORMAT_MATRIX.md` |
| A7 | Viewers, record previews, converters and editors agree; live update, shared unsaved state, undo and a lost graphics context across all entries | M7.1 (documents, context), M7.2 (record previews) |
| A8 | Source apart from game output; where the game cannot hold an edit: keep the source, show the loss, offer an export that fits | M7.1 (the rule and its first cases), every later stage |
| A9 | Name the general modelling features of little worth for Shaiya, each with a reason and a place | "Proposed for deferral" below; none is decided |

### 4B, 4C and 4D

Each area of 4B and each point of 4C is broken into its single capabilities in `docs/M7_CAPABILITIES.md`, one row
each, with its stage and its state. The areas map to stages like this:

| ID | Area or point | Stages |
|---|---|---|
| B1 | Scene and selection | M7.1 (selection, transforms, numbers, views), M7.2 (scene, outliner, objects) |
| B2 | Polygon modelling | M7.1 (modes, extrude, cut, delete, weld, flip), M7.2 (primitives), M7.3 (the rest) |
| B3 | Non-destructive modelling | M7.3 (modifier stack), M7.10 (procedural) |
| B4 | Sculpting and topology | M7.4 |
| B5 | UV and surface painting | M7.1 (UV view, a brush), M7.5 (the rest) |
| B6 | Materials and baking | M7.5 (baking), M7.6 (materials) |
| B7 | Rigging and deformation | M7.1 (weights seen and set), M7.7 (the rest) |
| B8 | Animation | M7.1 (trim, retime, one key), M7.8 (the rest) |
| B9 | Effects and simulation | M7.9 (effects), M7.10 (simulation) |
| B10 | Procedural tools and rendering | M7.1 (an icon from the model), M7.10, M7.11 |
| C1 | The workspace: outliner, viewport, inspector, timeline, previews | M7.1 (viewport, inspector, tool settings), M7.2, M7.8, M7.11 |
| C2 | Parts, budgets, topology review | M7.1 (budgets, nothing dropped unseen), M7.2, M7.3 |
| C3 | Material flags, pictures, masks, icons | M7.1 (icon cell with its neighbours untouched), M7.5, M7.6, M7.11 |
| C4 | Bind pose, sockets, weights, clips by their real formats | M7.1 (weights, trim), M7.7, M7.8 |
| C5 | Effects by format | M7.9 |
| C6 | Game formats to GLB, glTF, OBJ, FBX and back | M7.12 (import and export exist today, see the matrix) |
| C7 | Fidelity by channel, with tolerances and outside readers | M7.12 |
| C8 | 16-bit indices, 333 and 444, a fourth influence, bone numbers above 255 | M7.1 (refused in words, the elements named), M7.7 (shown and repaired in the view) |
| C9 | Version migration, references, history, recovery, one gesture one step, bounded memory, a lost context | M7.1 (all but references and relinking), M7.2 |
| D1 | A blade from an empty scene to a linked item with its icon | M7.13 |
| D2 | An articulated creature with clips, an effect and a monster record | M7.13 |
| D3 | A costume across bodies, with its mask and a second variant, checked through every exchange format | M7.13 |

## The thirteen stages

Each stage ends with its tests green, its checks run in the real window on disposable copies, a review, and a
report. The owner approved M7.1 on 2026-12-23, M7.2 later that day and M7.3 after it, each to be built without
stopping; M7.4 and every later stage is put to the owner as the next plan and is not started before the answer. M7 as a whole is not called done until every row of the capability list is fulfilled or the owner
has agreed to defer it.

| Stage | What a user gets | Needs | Goes to the game as |
|---|---|---|---|
| **M7.1** Core mesh editing and the M6 foundations | Open an item or character model, pick points, edges and faces, move, turn and scale them, extrude, cut, delete, weld, flip; a UV view; a brush on the texture; weights seen and set; a clip trimmed, retimed, one key changed; an icon from the model. History that survives a restart, a source project file | M6 | the mesh, picture and clip files the game already reads, through the existing checked writers |
| **M7.2** A model from an empty scene | New scene, boxes, planes, cylinders, spheres; several objects with an outliner, hiding, locking, duplicates and instances; a custom pivot; the asset linked to its item or monster row and its list file | M7.1 | one mesh per game file; objects are joined at export, the source keeps them apart |
| **M7.3** Advanced polygon tools and modifiers | Inset, bevel, bridge, loop cut, knife, slide, fill, dissolve, detach, mirror, soft selection, hard and soft edges; a modifier stack that can be reordered and baked | M7.2 | the baked mesh; the stack stays in the source |
| **M7.4** Sculpting, retopology, levels of detail | Brushes with masks and symmetry, remesh, retopology, detail projected onto a low mesh, levels of detail | M7.3 | the low mesh; the sculpt stays in the source |
| **M7.5** UV, painting and baking in full | Seams, unwrap, pin, relax, pack, texel density, overlap and stretch views; layers, masks, clone, symmetry, seam bleed; baking | M7.1 | one flattened picture per texture the game reads |
| **M7.6** Materials and material graphs | A graph of pictures, UV transforms and colour operations, game material presets, blend and alpha, masks | M7.5 | what the game's material holds; the rest is baked into the picture or stays preview-only, each said |
| **M7.7** Skeletons, rigging, IK and FK, skinning | Bones made and mirrored, bind pose, sockets, constraints, automatic and painted weights, transfer | M7.1 | three influences per vertex and 256 bones at most; more is reduced only with a review |
| **M7.8** Animation in full | Timeline, dope sheet, curves, layers, pose library, onion skin, root motion, retargeting | M7.7 | keys per bone as the clip format holds them, sampled where it holds no curve |
| **M7.9** Effects and particles | Emitters, trails, meshes, animated pictures, curves, attachment to sockets | M7.8 | each of EFT, EF2, EF3, 3DE and SEFF by what it alone holds |
| **M7.10** Procedural modelling and simulation | Node groups for geometry and materials, cloth and secondary motion previews, baking | M7.3, M7.6 | baked meshes and clips |
| **M7.11** Rendering and icons in full | Cameras, lights, presets, turntables, transparent renders, icon templates, batches | M7.6 | pictures and atlas cells |
| **M7.12** Exchange formats both ways | `.3DC`, `.3DO`, `.SMOD` to and from GLB, glTF, OBJ and FBX with a report per channel; the lookup files | M7.7, M7.8 | n/a |
| **M7.13** Production checks | The three exercises D1 to D3, run from start to end, and the owner's game checks | all | n/a |

## M7.2: what is built, and where each row is proven

The owner's approval of 2026-12-23 sets the order: the recovery risks M7.1 left, the five rows M7.1 left partly
done, the scene workflow, one original weapon built from nothing, and beside them a check of the code-page work
(tracked in `docs/ACCEPTANCE.md`, not here). The capability list keeps its 199 rows: M7.2 splits none and adds none.
The results of the final build, the three review rounds and what is left are in `docs/ACCEPTANCE.md`, "M7.2".

### The scene, in short

- **A scene** (`crates/studio-art/src/scene/`) is objects in a tree. An object has a name, a place (move, turn,
  scale about its pivot), a parent, and either a source mesh or nothing (a group). Two objects that name one source
  mesh are linked instances; making one independent gives it a mesh of its own. Collections are named sets beside
  the tree. Every object, mesh and collection has an id that is never given twice.
- **A source mesh in a scene is what an M7.1 document holds**: the game file's bytes and the mesh with ids read from
  them, changed by the same three kinds of step (whole-mesh reshape, mesh taken from a model file, one edit of points
  and faces) through the same code. A primitive is made as a mesh and written as a game file at once, so every mesh
  in a scene is a file the game's reader takes.
- **A step** of a scene is a value that is written down and made again: add a primitive, add a file's mesh, edit a
  mesh, place objects, set a pivot, rename, order, reparent, hide, lock, leave out of the export, duplicate, link,
  make independent, merge, split, remove, and the collection steps. Undo and redo walk the steps; a checkpoint names
  one state of them.
- **The project file** (`.shmodel`, layout 2) is the scene's records in the order they were made, so a save adds only
  what is new. Layout 1 (one mesh and its steps) is read by turning it, in memory, into a scene of one object with the
  same steps; the old file is never written to.
- **Save As into another folder is no step.** A picture is named by its path from the project's folder. In another
  folder every step that names a picture is read anew with the new path (`History::retold`), also the steps that are
  undone and the scenes checkpoints hold, and the whole file is written. Nothing is added to Undo, and a checkpoint
  made before the Save As finds its pictures after it.
- **The bake** joins the objects that are exported into one mesh in the file's axes and writes it with the checked
  writer of M7.1. One object that stands where the file does gives its own bytes unchanged. What the game's file
  cannot hold is said before anything is written.
- **The document** (`src-tauri/src/legacy/scene_doc*.rs`) owns the scene while it is open: steps, kept history
  (`journal\scenes`), the project file, references to pictures, the link to a row, and what goes into a client's
  change list as one group.

### Recovery risks left by M7.1 (done first)

| # | Risk | Where | Test | Window |
|---|---|---|---|---|
| R1 | A kept file damaged in its middle was read up to the damage and then removed | `step_keep.rs` (`read`: what is damaged, where), `crates/studio-art/src/edit/project.rs` (the same for a mesh's kept project), `mesh_doc_keep.rs`, `clip_doc_keep.rs`, `paint_doc_keep.rs`: a file that is not whole is never removed by a bring-back | `step_keep_tests.rs`, `project_tests.rs`, `mesh_doc_keep_tests.rs`: an end cut off, a byte changed in the middle, a write that fails, a studio that stops during the bring-back | `m7r.mjs damage` |
| R2 | A crash, a close with everything saved, a close that keeps unfinished work and a discard were one thing | a closing record in the kept file (`step_keep.rs`, `project.rs`), `mesh_doc.rs` `close_saved` / `close_kept` / `discard_unsaved`, the quit question (`src/features/SaveAll.tsx` and what it calls) | `mesh_doc_keep_tests.rs`, `clip_doc_tests.rs`, `paint_doc_tests.rs`: cancel, discard, keep, a part brought back, three restarts | `m7r.mjs quit` |
| R3 | A failed look at the change list was only logged | `mesh_doc.rs`, `clip_doc.rs`, `paint_doc.rs` `open` and `look`: the document says it, offers "Look again", and refuses to stage until it has looked | the three `*_tests.rs`: a list that cannot be read, retry, staging refused; `mesh_doc_keep_tests.rs`: the failed-write flag and a part brought back, for a mesh | `m7r.mjs list` |
| R4 | A large stroke was written to disk under the lock all picture documents share | `paint_doc.rs`, `step_keep.rs`: the write happens outside the lock, in order, and a step is answered only when it is on disk | `paint_doc_tests.rs`: order, a second picture answering while the first writes; the timing in `docs/PERFORMANCE.md` | `m7r.mjs stroke` |

### Rows M7.1 left partly done

| Row | Where | Test | Window |
|---|---|---|---|
| One UV corner apart from its face (B5) | `edit3d/UvPane.tsx`, `edit3d/uv.ts`: corners are selected and moved one by one; the step is `Op::Uv`, which already names corners | `tests/ui/edit3d.test.ts`; `ops_tests.rs`: a seam where two corners share a place | `m7v.mjs uv` |
| Weights already there evened out (B7) | `crates/studio-art/src/edit/ops.rs` `Op::Normalize`, `edit3d/skin.ts`, `EditorAside.tsx` | `ops_tests.rs`: ratios kept, a sum of nothing refused, the file's layout held | `m7v.mjs weights` |
| A range of a clip retimed (B8) | `crates/studio-art/src/edit/clip.rs` `ClipOp::RetimeRange`, `ClipEdit.tsx`, `src/lib/legacy/clipSteps.ts` | `clip_tests.rs`: keys outside kept, the ends of the range, keys that would fall on one frame refused | `m7v.mjs clip` |
| The icon as a PNG from the model view (C3) | `IconFromModel.tsx`, `src/lib/legacy/iconPicture.ts`, a save command beside `icon_sheet.rs` | `tests/ui/iconPicture.test.ts`; `icon_sheet_tests.rs`: the sheet's other cells as they were | `m7v.mjs icon` |
| A converter between layouts (C9) | `crates/studio-art/src/scene/project.rs`: layout 1 read into a scene | `scene/project_tests.rs` on `tests/fixtures/shmodel-v1`: bytes, history, place, output; an unknown later layout; a damaged file | `m7g.mjs` |

Rows that were tested and not run in the window: snapping while dragging and Alt+click colour (`m7v.mjs snap`), source
state that is not exported kept (`m8c.mjs`), bounded buffers and resources released (`m7v.mjs memory`: numbers read in
the window, reported apart).

### The M7.2 rows

| Row (capability list) | Where | Test | Window |
|---|---|---|---|
| New scene (B1) | `scene/mod.rs`, `scene_doc.rs` `scene_new`; "New model" on the start page and a client's page | `scene/tests.rs`, `scene_doc_tests.rs` | `m8a.mjs` |
| Planes, boxes, cylinders, spheres with settings (B2) | `scene/prim.rs` | `scene/prim_tests.rs`: sizes, winding, normals, UVs, counts, refused settings | `m8a.mjs` |
| Object mode (B2) | `scene/ops.rs` place steps; `src/features/legacy/scene/` view and handle | `scene/ops_tests.rs`, `tests/ui/scene.test.ts` | `m8a.mjs` |
| Outliner with search (B1) | `scene/Outliner.tsx`, `scene/tree.ts` | `tests/ui/scene.test.ts` | `m8a.mjs`, `m8y.mjs` (the search) |
| Collections and groups (B1) | `scene/ops.rs` | `scene/ops_tests.rs` | `m8y.mjs` (collections), `m8a.mjs` (a group) |
| Hide, lock, isolate (B1) | `scene/ops.rs` (hide, lock, out of the export); isolate is of the view | `scene/ops_tests.rs`, `tests/ui/scene.test.ts` | `m8a.mjs` (hide, isolate), `m8y.mjs` (lock), `m8b.mjs` (left out of the export) |
| Duplicate an object (B1) | `scene/ops.rs` `Duplicate` | `scene/ops_tests.rs` | `m8a.mjs`, `m8e.mjs` |
| Link and instance objects (B1) | `scene/ops.rs` `Duplicate { linked }`, `Independent` | `scene/ops_tests.rs`: an edit reaches every instance and no other mesh | `m8a.mjs`, `m8b.mjs` (an edit shows in the linked copy) |
| Hierarchy and reparenting that keeps the pose (B1) | `scene/place.rs`, `scene/ops.rs` `Reparent` | `scene/place_tests.rs`: world pose kept, a cycle refused, a sheared pose said | `m8a.mjs`, `m8e.mjs` (by key; a sheared pose and a dragged row are not run in the window) |
| Custom pivot and object origin (B1) | `scene/place.rs`, `scene/ops.rs` `Pivot` | `scene/place_tests.rs` | `m8a.mjs`, `m8e.mjs` (a typed pivot; the origin is held by its test) |
| Local and world axes (B1) | `scene/place.rs`; the handle in `scene/SceneView.tsx` | `scene/place_tests.rs`, `tests/ui/scene.test.ts` | `m8a.mjs` (switched by its key; what each does is held by the tests) |
| Keyboard controls that can be changed (B1) | `src/lib/modelKeys.ts`, `scene/KeysDialog.tsx`; the mesh editor reads the same keys | `tests/ui/modelKeys.test.ts`: a clash refused, typing spared, Undo and Redo kept; a control that has the keyboard keeps Tab, Enter and Space | `m8k.mjs`, `m8z.mjs` |
| Select, rename, order, hide, isolate, duplicate, merge, split, remove parts (C2) | `scene/ops.rs` `Merge`, `Split`, `Remove`, `Rename`, `Order` | `scene/ops_tests.rs` | `m8a.mjs`, `m8b.mjs` (split), `m8y.mjs` (order, join) |
| Relative references and relinking of missing files (C9) | `scene/refs.rs`, `scene_doc_refs.rs` | `scene/refs_tests.rs`, `scene_doc_tests.rs`: a project folder moved, one reference broken, a Save As into another folder | `m8b.mjs` |
| Checkpoints and incremental saves (C9) | `scene/project.rs`, `scene_doc_save.rs` | `scene/project_tests.rs`, `scene_doc_tests.rs` | `m8b.mjs`, `m8e.mjs` (checkpoints, the save that only adds), `m8c.mjs` (a studio that stopped) |

### What M6 owed that M7.2 pays, the link to a row, and the bake

| Work | Where | Test | Window |
|---|---|---|---|
| The file's and the row's inspecting views on one viewer | `src/features/ModelViewer.tsx`, `src/features/legacy/LegacyModel.tsx`, `src/features/record/RecordStage.tsx`, `src/components/ModelViewport.tsx` | `tests/ui/modelViews.test.ts`; the pins both had | `m8d.mjs` |
| Unsaved steps the same in the editor, the row's view and the file's view | `mesh_doc::shown` is read by all three | `mesh_doc_tests.rs` | `m8d.mjs` |
| A lost graphics context in the inspecting viewer; late answers after a project switch | `ModelViewport.tsx`, `ModelViewer.tsx` | `tests/ui/modelViews.test.ts` | `m8d.mjs` |
| The model linked to an item or monster row and its list file | `scene_doc_link.rs`: the row is resolved by `looks::wanted`, the list is written by `raw_file::write`, everything is staged as one group | `scene_doc_link_tests.rs`: paths, ids, clashes, two clients with one name, a failure after staging began | `m8e.mjs` |
| The join into one mesh, said before it is written | `scene/join.rs` | `scene/join_tests.rs`: places baked in, normals, winding of a mirrored place, seams, limits, the same bytes twice, the same bytes as the M7.1 construction | `m8b.mjs` (what goes and what is left out, said first; the same bytes twice), `m8e.mjs make` |
| An original weapon from an empty scene | n/a | `scene_doc_tests.rs` builds the same weapon by steps | `m8e.mjs make` and `after`: blade, guard, grip; instance, independent copy, reparent, pivot, undo, checkpoint, close, reopen, join, link to a row, review, save into the client, reopen; `m8f.mjs`: its icon into the sheet's cell, on a fresh copy |

## M7.3: what is built, and where each row is proven

The owner's approval of 2026-12-23 covers the 25 rows marked M7.3, the protection of existing projects that came
first, and four verification gaps M7.2 left. The order it was built in and the decisions it stands on are
`docs/M7_3_PLAN.md`; the results of the final build, the review rounds and what is left are `docs/ACCEPTANCE.md`,
"M7.3". The capability list keeps its 199 rows. A window scenario is named by its file in the private test kit
(`m73a.mjs` and so on): each runs the debug studio in a window and a profile of its own, on disposable clients.

### Existing projects first

| Work | Where | Test |
|---|---|---|
| Numbers are written and read back as they are: `serde_json` with `float_roundtrip`; a number a file cannot hold is refused before the document changes, never rounded | `crates/studio-art/Cargo.toml`, `scene/project.rs` | `scene/numbers_tests.rs`, the layout 2 fixtures in `crates/studio-art/tests/fixtures/shmodel-v2/` |
| Layout 3 of the scene project: a step is preceded by the numbering it starts from, so an object, mesh, collection or reference number once given is never given to another thing, also after an undo, a save and a reopen, and after a save that stopped half way. Layouts 1 and 2 are read and never written | `scene/history.rs`, `scene/project.rs` | `scene/stops_tests.rs`, `scene/history_tests.rs`, `scene/project_tests.rs` |
| A project stops at the first record that does not read and says which; what stood before it opens | `scene/project.rs`, `edit/project.rs` | `scene/stops_tests.rs`, `edit/project_tests.rs` |
| Closing a tab, a project or the window never gives up a step unseen: the yes is given to the scene as it was when asked | `src/stores/app.ts`, `src/features/legacy/closeAssets.ts`, `src-tauri/src/legacy/scene_doc.rs` | `tests/ui/sceneRules.test.ts`, `tests/ui/keptWords.test.ts`, `scene_doc_tests.rs` |
| A folder of kept steps that cannot be listed is said, not shown as nothing left | `src-tauri/src/legacy/step_keep.rs`, `mesh_doc_keep.rs` | `step_keep_tests.rs`, `mesh_doc_keep_tests.rs` |
| Large projects: each scene has a lock of its own, so slow disk work on one does not hold another; sizes are checked before a file or a step record is built | `src-tauri/src/legacy/scene_doc.rs`, `scene_doc_built.rs` | `scene_doc_safe_tests.rs`, `scene_doc_built_tests.rs` |

### The 25 rows

| Rows | Where | Test | Window |
|---|---|---|---|
| Snap, lasso, loop and ring, normals and winding seen (1, 2, 3, 24) | `src/features/legacy/edit3d/select.ts`, `seen.ts`, `pick.ts`, `handles.ts` | `tests/ui/edit3dSelect.test.ts`, `tests/ui/edit3dSeen.test.ts` | `m73c.mjs` (also on an object turned and mirrored), `m73w.mjs` |
| Subdivide, loop cut, knife, slide, bevel, hard and soft edges (6, 8, 9, 10, 11, 17) | `crates/studio-art/src/edit/ops_cut.rs`, `src/features/legacy/edit3d/knife.ts` | `edit/ops_cut_tests.rs`, `tests/ui/edit3d.test.ts` | `m73a.mjs`, `m73b.mjs`, `m73g.mjs`, `m73w.mjs` |
| Inset, bridge, fill, dissolve, split and detach, mirror (5, 7, 12, 13, 14, 15) | `edit/ops_fill.rs`, `scene/ops_mesh.rs` (detach to an object) | `edit/ops_fill_tests.rs`, `scene/ops_tests.rs` | `m73a.mjs`, `m73b.mjs`, `m73c.mjs`, `m73g.mjs` |
| Proportional editing (16) | `edit/ops_soft.rs`, `src/features/legacy/edit3d/tools.ts` | `edit/ops_soft_tests.rs`, `tests/ui/edit3dTools.test.ts` | `m73b.mjs`, `m73g.mjs` |
| The check, and every change of joins reviewed (18, 25) | `edit/check.rs` | `edit/check_tests.rs`, `edit/unsafe_tests.rs` (a skinned and a vertex-animated fixture) | `m73b.mjs`, `m73c.mjs`, `m73g.mjs` (a real item, a vertex-frame mesh, a character) |
| The modifier stack; mirror, array, bevel, subdivision, solidify; triangulate, decimate; the bake (19, 20, 22, 23) | `scene/stack.rs`, `edit/stack_shape.rs`, `src/features/legacy/scene/StackPanel.tsx`, `stackRules.ts` | `scene/stack_tests.rs`, `scene/stack_kinds_tests.rs`, `edit/stack_shape_tests.rs`, `tests/ui/stackRules.test.ts` | `m73d.mjs`, `m73e.mjs`, `m73w.mjs` |
| Curves; Boolean, deform, shrinkwrap (4, 21) | `edit/curve.rs`, `edit/stack_bool.rs`, `edit/stack_bend.rs` | `edit/curve_tests.rs`, `edit/stack_bool_tests.rs`, `edit/stack_bend_tests.rs` | `m73e.mjs`, `m73f.mjs`, `m73w.mjs` |

### The gaps M7.2 left, and the weapon

| Work | Window |
|---|---|
| A value typed and not made a step, steps that could not be kept on disk, a close held while a step is made | `m73h.mjs` (three runs) |
| A project file cut inside its last step, with a changed byte in it, and with a record of a kind this studio does not know: the reason on the screen, the file never written, the copy saved as a new file | `m73r.mjs` |
| A monster row linked; a row hung by dragging; a pose that would shear refused; turning and scaling by the handle; the object origin; local against world axes; Save As into another folder | `m73i.mjs`, `m73j.mjs` |
| The UV corner click, three cold opens in a row, every failed run kept | `m7y.mjs` |
| Memory over 120 open, edit and close rounds, with an idle run of the same length beside it | `m73k.mjs`; `docs/PERFORMANCE.md` |
| The asymmetric weapon of M7.2 reworked with loops, snapping, a cut, a bevel, a curve and a stack of several modifiers, baked twice, staged into a disposable client | `m73w.mjs` |
| Code pages: a choice that could be lost silently, two studios at once, preferences that do not read, a failed save, Undo across a table opened since, equal bytes read as two texts | `m9p.mjs`, `m9q.mjs`, `m9r.mjs`, `m9s.mjs`; `page_of/kept_tests.rs` |

## The architecture every stage stands on

### Source and output are two things

- **The output** is a file the game reads: `.3DO`, `.3DC`, `.ANI`, `.DDS`. Its bytes are made only by the writers
  the studio already has, each of which reads its own output back with the client's reader before giving it.
- **The source** is what the artist edits. It can hold more than the game can: faces of more than three corners,
  identities that stay, and later objects, modifiers, layers and graphs. It lives in the studio (a document while
  open, a journal beside it, a source project file when saved) and never inside a game folder unless the user
  saves it there.
- **A bake** turns source into output. A bake that would lose something says what and how much before anything is
  written, and a bake the game's reader would refuse makes nothing.

### One document per game file, one history per asset

The M6 document (`src-tauri/src/legacy/mesh_doc.rs`) stays the owner of what every view draws and of what goes
into the change list. M7.1 widens it:

- **Kinds.** An item mesh, a character mesh, a clip and a texture each open as a document. Every kind has the same
  life: original bytes, steps, undo, redo, a preview that is never a step, "Add to change list", "Save as".
- **Steps.** A step is a value that can be written down (JSON) and made again: a whole-mesh reshape, a mesh taken
  from a model file, one edit operation on the source mesh, one clip operation, one brush stroke. Making the same
  steps on the same bytes gives the same bytes, always: undo is "make the earlier steps again", recovery is "make
  the written steps again", and a source project is "the bytes it began on and its steps".
- **The source mesh** (`crates/studio-art/src/edit/`): points with an id each, faces with an id each, and on every
  corner of a face its own UV and normal. Ids are never given twice in a document, so a selection, and later a
  modifier or a link, names the same thing after any edit. A point of a character mesh carries its three bones and
  weights; an item mesh's vertex frames ride on its points and corners, so they follow every edit.
- **Two ways to bake.** While no edit has changed how many vertices and triangles there are or how they are
  joined, the step writes only the numbers it changed into the bytes it began on: everything the client never
  reads, and every number not touched, keeps its bytes. Once the joining changes, the file is written whole by the
  checked writer, and the step says what that costs (bytes the client never reads are not carried; an item file
  gains its two frame words if it had none).
- **Several files, one asset.** A model's mesh, its picture and its clips are documents of their own; the editing
  view groups them. Undo in that view takes back the latest step among them (each step carries a number that only
  grows), and "Add to change list" stages every changed file of the group or none.

### History that survives

- **Journal.** Every step is appended to a journal file in the studio's own data folder as it is made: a head
  (format version, kind, the SHA-256 of the bytes the steps began on), then frames of length, CRC-32 and one record.
  A frame cut short ends the journal there. The journal goes when the document's steps are in the change list or a
  saved file, or when the user starts over.
- **Recovery.** A document opened on bytes whose hash matches a journal left by a studio that stopped is offered
  its steps back; nothing is applied unasked. Each step is made through the same checked path as when it was first
  made; the first that does not fit stops the replay and says so.
- **Source project** (`.shmodel`). One file: format version, kind, the bytes it began on, the steps and how many
  are in effect. Opening it gives the document back with its whole history. A file from a newer studio is refused
  in words, never half read; a file from an older one is brought forward by a chain of small, tested converters,
  one per version.
- **Clips and pictures.** Their steps are kept the same way in files of their own (`.shsteps`: a head, then one
  record a step or a count of the steps in effect, each with four bytes of its SHA-256). A record that did not go
  into a file whole is never followed by another in it: the next step writes a whole new file. Steps brought back
  only in part leave their file where it is until the user discards it.
- **A studio that closes** takes along the files of documents that have nothing the change list lacks. A document
  with steps the list does not have keeps its file, and the next studio offers them, as a table's unsaved edits are.
- **Bounds.** A document keeps 200 steps and a set amount of step data; the journal and the project hold the same.

### The view

- Three.js draws what Rust gives it and nothing else is kept there. An edit in progress (a drag) is drawn on the
  page and becomes a step when the mouse is let go; Escape drops it. No pointer movement sends the scene anywhere.
- Rust gives the editing view a mesh of its own: the source's points, corners and faces with their ids, in the
  file's axes, plus the triangles to draw. The inspecting viewers keep their own buffer.
- A lost graphics context is rebuilt from the document; replaced buffers and textures are released.
- The page asks for a fresh mesh once per document revision, and drops answers that arrive late.

### What a stage adds without changing the base

| Later stage | Where it plugs in |
|---|---|
| Objects, instances, an outliner (M7.2) | the source gains a list of objects, each with a source mesh; the bake joins them per game file |
| Modifiers (M7.3), node groups (M7.10) | a stack per object in the source; the bake evaluates it; steps edit the stack |
| Sculpt and levels of detail (M7.4) | more source meshes per object; the bake picks one |
| Layers and masks (M7.5), graphs (M7.6) | the texture document's source gains layers; the bake flattens them |
| Bones, constraints (M7.7), curves and layers (M7.8) | the clip and character documents gain a source skeleton and curves; the bake samples them |

## What M6 still owed, and when it is paid

| Owed | Paid in |
|---|---|
| A document for character meshes | M7.1, before weights |
| A document for clips | M7.1, before clip editing |
| A document for the picture, staged with its mesh | M7.1, before painting |
| One viewer for both entries | M7.1: one editing view opened from the file and from the row. The two inspecting viewers stay two; merging them is listed, with the tests that pin each, for M7.2 |
| A lost graphics context handled in the model views | M7.1, in the editing view: run in the window (the context taken away and given back, the view made anew, a step made after it). The two inspecting viewers are as they were |
| History that survives a stop | M7.1: a mesh's steps, a clip's steps and a picture's strokes, each run in the window (stopped hard, started again, offered, brought back when asked) |
| `.SMOD`, `.VANI` and `.MAni` writers reachable from the studio; a `.3DE` writer | M7.12 (buildings and vertex animation) and M7.9 (effect meshes); not needed by M7.1 |
| "Save as…" driven in the window; the owner's game checks G1 to G4 | a system dialog cannot be driven by the test scripts; the game checks are the owner's |

## Proposed for deferral or exclusion (the owner decides; nothing here is decided)

On 2026-12-23 the owner wrote that the approval of M7.2 "does not accept the exclusions or deferrals proposed" here:
every row below stays open for the owner's decision and stays in its stage.

The master prompt asks which general modelling features add little for Shaiya. These are proposals with their
reasons. Until the owner answers, each stays in its stage.

| Feature | Reason it adds little | Proposed place |
|---|---|---|
| Fluid, smoke and fire simulation | the game draws effects from its own effect files; nothing simulated can be played back but as a baked effect | excluded; M7.9 covers effects |
| Hair and fur grooming | no game format holds strands; hair in the game is a mesh with an alpha picture | excluded |
| NURBS and subdivision surfaces as an end format | the game reads triangles; curves are useful only as a way to build them | curves stay (M7.3, M7.10); surfaces as such excluded |
| Path-traced rendering | icons and previews need the look of the game, not of a film | deferred after M7.11 |
| Physically based materials beyond what a preview needs | which channels the game's material holds is to be shown first (M7.6); the rest could only be baked | decided in M7.6, with its evidence |
| Motion capture clean-up | no capture source is part of the work | excluded |
| Multi-resolution sculpting beyond what a bake needs | detail above what a baked picture holds at game size is never seen | bounded in M7.4 |
