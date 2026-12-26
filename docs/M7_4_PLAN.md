# M7.4: sculpting, retopology, levels of detail (proposed)

**Proposed on 2026-12-24. Not approved, not started.** The owner decides; nothing below is built before the answer.
The stage is row M7.4 of `docs/M7_ROADMAP.md` and nine rows of `docs/M7_CAPABILITIES.md`: the eight of block B4
and "Error shown before decimation".

## What the owner gets

A model is shaped with brushes on a dense mesh, a low mesh for the game is drawn or made over it, and the low
mesh is what the game's file gets. The dense mesh stays in the project, editable, for as long as the project
lives. Up to three lighter versions of the low mesh are made and compared side by side with their error shown
before any is chosen.

## The nine rows, in the order they would be built

| # | Row | What it means here | What it stands on |
|---|---|---|---|
| 1 | Brush radius, strength, falloff, pressure | one brush engine: a radius in scene units or screen pixels, a strength, a falloff curve, a pen's pressure where the web view reports one (a mouse is full pressure) | the soft selection of M7.3 (a weight a point), the stroke buffering of M7.1's paint |
| 2 | Grab, draw, smooth, crease, flatten | five brushes on that engine; a stroke is one step of Undo, previewed while the button is down, dropped with Escape | 1 |
| 3 | Masks and symmetry | a mask painted a point that holds points still; symmetry in one, two or three planes of the object | 1, the Mirror plane of M7.3 |
| 4 | Remesh | an even mesh made over a sculpt at a typed cell size, as a modifier and as a bake; refused with a count when it would pass the scene's limits | the modifier stack of M7.3 |
| 5 | Retopology | a low mesh drawn over the dense one: new points snap to its surface (the face snap of M7.3), with the M7.3 tools (fill, bridge, loop cut, slide) working on it | 4 is not needed; M7.3 snap and tools |
| 6 | Project detail | the low mesh's points drawn onto the dense surface (the Shrinkwrap of M7.3), and the dense mesh's direction of surface baked into the low mesh's normals; a baked picture of that detail is M7.5's row and is named as such, not skipped silently | 5, Shrinkwrap |
| 7 | Levels of detail | up to three lighter meshes from Decimate at typed shares, kept in the project as meshes of the object; "What the game gets" names the one that is exported | Decimate of M7.3, the roadmap's "more source meshes per object; the bake picks one" |
| 8 | Error shown before decimation | before a Decimate or a level is made: the largest and the mean distance between the two surfaces, in scene units and as a share of the model's size, coloured on the mesh | 7 |
| 9 | Transfer attributes with a review | UVs, bone weights and vertex frames carried from one mesh onto another by nearest surface, with a review that names every point whose source was far or ambiguous before anything is written | the unsafe-change fixtures of M7.3 |

## What the game's file does with it

The game's file holds one mesh of triangles, three bones a point and one picture (`docs/M7_ROADMAP.md`, "The
thirteen stages", the last column of each row). So: the dense sculpt, the mask, the levels that are not chosen and the brush settings stay
in the project and are said so in the export's review; the exported mesh is the low one. The game's client has no
place for several levels of one model, so levels are an aid to choosing, until the owner says the game should
load them. Nothing is dropped from the editor for that reason.

## Protecting what exists (first, as in M7.3)

- A sculpt is many points: a stroke's step holds only the points it moved, with their places before and after
  packed, and a size check before the record is built. Projects of layouts 1 to 3 open unchanged; a layout 4 is
  taken only if a record of a new kind needs it, and then 1 to 3 are read for good.
- Every new rule follows ADR-16's rule 3: a step is made again as it was made then.
- Limits are said before work starts: the most points a sculpt may have, the most a remesh may make.

## How it would be proven

- Rust tests for each row: a successful result, a refused input, Undo and Redo, a reopened project, the same
  bytes from the same steps.
- Real-window runs for each row, each tool by itself, on the debug build and on the production build.
- One exercise: the M7.3 weapon's guard sculpted, a low mesh drawn over it, detail projected, three levels made
  with their error shown, the chosen one linked to the item row in a disposable client, the baseline project and
  every unrelated file unchanged.
- Numbers in `docs/PERFORMANCE.md`: a stroke's time to the first preview (median, 95th, worst) at 50,000,
  200,000 and 500,000 points, on the debug and the production build apart; memory over 120 rounds.
- An independent review, at most three rounds.

## What is open for the owner

1. **Pen pressure.** The web view reports it for some pens only. Proposal: built and tested with a made-up
   pointer; marked "not checked with a real pen" until the owner tries one.
2. **How dense a sculpt may be.** Proposal: 500,000 points a mesh, said in words when reached, raised later if
   the numbers allow.
3. **Dependencies.** None proposed. Remesh, the distance between two surfaces and the nearest-surface search are
   written in the studio's own code, on the nearest-surface search the Shrinkwrap of M7.3 has
   (`crates/studio-art/src/edit/stack_bend.rs`).

## Not in M7.4

Baked pictures of detail (normal and occlusion maps) are M7.5. Rigging is M7.7. Nothing in M7.5 to M7.13 is
begun. M2 and the World Editor are not touched by this stage.
