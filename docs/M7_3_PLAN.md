# M7.3: the plan, in the order it is built

The owner approved M7.3 on 2026-12-23: all 25 rows of `docs/M7_CAPABILITIES.md` marked M7.3, the scene and
recovery fixes M7.2 left, and four verification gaps. This file is the order of the work and the decisions it
stands on. Results go to `docs/ACCEPTANCE.md` ("M7.3"), measurements to `docs/PERFORMANCE.md`, and the state of the
run to `STATE.md` (record `m7-3`). M7.4 is not started.

Starting point: branch `claude/shaiya-studio-public-roadmap-66a785`, revision `b42631c`, with the whole of M7.1 and
M7.2 as local changes (332 files changed, 1 removed before this work, 331 new). Nothing is committed by this plan.

## Limits that hold throughout

- The only dependency change is `serde_json`'s `float_roundtrip` feature, at the version it has.
- No game runs, no live database, no original sample written. Window runs use disposable clients and profiles.
- M2 and the World Editor are not touched.
- Every confirmed defect gets a test that fails first and stays.
- Rows are marked from what was run: tested, run in the real window, partly, or blocked, each tool of a grouped
  row on its own line.

## Stage A: existing projects are protected first (section 1)

A0. **Fixtures frozen before any change.** The four layout 1 fixtures stay. Layout 2 had none on disk: the
current writer makes them now (`crates/studio-art/tests/fixtures/shmodel-v2/`), each with the bytes it exports, so
every later change is held to what M7.2 wrote: a scene of primitives with a join, linked and independent copies
with an undo and a branch, checkpoints with a restore and a drop, a mesh edited with difficult numbers, a torn end.

A1. **Numbers.** `float_roundtrip` is not resolved today (`cargo tree -e features`). A test reads back many
17-digit numbers through the step text and compares their bits (fails today); then the feature is enabled where
the project reader lives. Further tests: every `f32` and `f64` field of a step at its real width (small steps,
negative places, turns, repeated transforms), whole-number identities at their limits (`u32` ids, the `u64`
values that cross to the page stay under 2^53), a number that does not fit refused before the document changes,
and a project reopened and saved over and over giving the same log and the same exported bytes. The other readers
that share the dependency are covered by the workspace suite, run before and after.

A2. **Recovery.** Four ways a project stops reading are told apart and said in words: an end that is no whole
record; a whole record whose content does not read; a step of a kind this studio does not know; a step that reads
but can no longer be made. In each, the original file is never written, the step and the reason are shown, and
what stood before it opens as a recovered copy that saves only to a new file, with every checkpoint made before
the stop. No later step is made past a stop. A file of a later layout is refused whole.

A3. **Identities.** Undo takes the numbering back, so a number can name a second object (reproduced: box, box,
undo, sphere). From layout 3 on the history remembers the highest numbers ever given; a step made after an undo
writes them down (record `F`) so the same numbers come back on reopening. Layout 2 files read as they were made.
Checked for objects, meshes, collections, pictures, linked copies, checkpoints and modifier targets. A refused
step leaves history, selection, names and Redo as they were.

A4. **Save and close.** Save holds the project file against other writers from the check to the last byte and
compares what it reads back with what it wrote. A failed Save As leaves names and history as they were. Closing
waits for a step still being made; typed names, numbers and snap values count as unsaved and are asked about; a
refusal is shown when its tab is hidden; when steps cannot be kept on disk, every place that speaks of recovery
says so.

A5. **Large projects.** Each scene gets its own lock, so slow disk work on one does not hold another. Sizes are
checked before a file or a step record is built. Tests: a scene near the limit, a request over it, a second scene
answering while the first writes.

## Stage B: the mesh tools (rows 1-3, 5-18, 24, 25)

Core rules for every tool (`crates/studio-art/src/edit/`): one operation is one step; it works on a copy and is
refused whole; new points and corners carry UVs, normals, three weights and every vertex frame, blended from what
they came from; what cannot be carried is refused with the elements named. Each tool has a preview that is no
step, exact typed values, Escape, and tests for: it works, a border or bad input, undo and redo, reopening.

| Order | Tools | Notes |
|---|---|---|
| B1 | Check (18), normals and winding seen (24) | wrong-way faces, open edges, edges of three faces, flat faces, seam splits, triangles; offending elements selectable in the view; open borders are a note, limits a stop |
| B2 | Lasso (2), loop, ring (3) | lasso respects "only what is seen"; a loop passes a point with an even number of edges, a ring a four-cornered face; both end at borders and poles |
| B3 | Snap to vertex, edge, face, grid (1) | a moved point lands on the target under the pointer; ties go to the lowest id |
| B4 | Inset (5), fill (12), bridge (7), dissolve points, edges, faces (13), split, detach (14) | |
| B5 | Loop cut (10), knife (11), slide points, edges (9), subdivide (8) | knife cuts from edge to edge along a drawn line |
| B6 | Bevel (6), mirror (15), soft editing (16), hard and soft edges (17) | hard edges are kept as corner normals, which the game file holds |
| B7 | Review of topology changes (25) | every step that changes joins says what it did to seams, weights and frames before and after |

## Stage C: the modifier stack (rows 19, 20, 22, 23)

- An object holds a stack of modifiers in the source project: kind, values, view and export switches, and the
  objects it names. Steps add, change, move, switch, duplicate, remove and bake them.
- One function evaluates an object for the view and for the export; the export is that result written by the
  checked writer. The stack never goes into a game file.
- C1 the stack, its steps, evaluation, cache, limits before building, stale results dropped, failures shown.
- C2 mirror, array, solidify, triangulate. C3 subdivision, bevel, decimate (tolerance stated beforehand).
- C4 bake: twice, and after reopening, the same bytes; what survives as geometry, what stays in the studio.

## Stage D: last within M7.3 (rows 4, 21)

D1 curves (editable after reopening, turned into a mesh with a review). D2 deform, shrinkwrap. D3 Boolean.
Tests: orders that do not commute, linked and independent copies, a removed operand, a cycle, bad Boolean input,
no shrinkwrap target, mirrored scales, results over the memory or game limits.

## Stage E: the verification gaps (section 3)

E1 the UV click that chose another corner: reproduced with everything recorded, every failed run kept.
E2 M7.2 in the window: monster link, drag to another parent, shear refusal, handle turn and scale, object origin,
local and world results, Save As into another folder; native dialogs and answered ones told apart.
E3 memory: 120 open, edit, close rounds with an idle control, page, studio, WebView and GPU apart, debug and
release apart.
E4 code pages: the risks M7.2 left, and the reported `Cash.SData` on a copy (271 rows, the four names, the
search, the first description, the original's bytes).

## Stage F: proof and report (section 4)

The weapon reworked in the real editor and staged into a disposable client; a skinned and a vertex-animated
fixture that catch unsafe topology changes; each remaining tool run in the window; independent review; all suites,
a debug and a production build, the final window runs on that code; documents; the report with the M7.4 plan.

## After M7.3

The owner's order of 2026-12-23, given while this plan was running: once M7.3 has its report and the proposed
M7.4 plan, the M2 redesign (Direction D v31) starts in this same worktree, with no further start message. Until
then nothing of M2 is touched: not its source, not `docs/REDESIGN.md` or `docs/PROGRESS.md`, not the world
editor. M7.4 still waits for its own approval. Where the order is kept is in the task record (`STATE.md`, m7-3).

## Decisions

1. **Layout 3.** A step record can now be preceded by the numbering it starts from, and steps of new kinds exist,
   so the layout number goes up, as `scene/project.rs` rules. Layout 1 and 2 are read for good and never written:
   a project of either opens with every step it had and saves to a new layout 3 file, the old file left as it is.
   The one-mesh reader of layout 1 (`edit/project.rs`) stops at a whole record that does not read and names which
   kind of wrong it is, as the scene reader does; what stood before the stop opens.
   *As built, after the reviews:* the numbering is also written when steps are taken back, so it is in the file
   even when no step is made after the undo, and a log read to a stop keeps a numbering at its end. A step is made
   again as it was made then: a rule added later is asked only of new steps, or switched on by a field the step
   carries (`stays` on an origin, `mixed` on a weld), which older files lack (`docs/ARCHITECTURE.md`, ADR-16).
2. **Mesh numbers** (points, faces) still go back with undo: nothing outside a mesh's own step names them.
3. **Modifiers work on the source mesh**, not on game bytes, so faces of more than three corners and ids reach
   every modifier; triangles are made once, at the end.
4. **Boolean** is refused on meshes with weights or vertex frames, in words: neither can be carried through it.
