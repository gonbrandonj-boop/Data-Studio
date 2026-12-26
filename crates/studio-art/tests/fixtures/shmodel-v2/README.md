# Source projects in layout 2

Written on 2026-12-23 by the studio's layout 2 writer (`scene::project::whole`), as it stood at the end of M7.2:
before layout 3, before the reader took numbers back to the bit, and before objects kept their numbers across an
undo. They are never written again: a test that reads them proves that a later studio still opens what that one
saved, makes the same scene of it, numbers its objects the same way, and exports the same game file.

Everything in them is made up for the tests (boxes, a plane, a cylinder, a sphere). No file here comes from a game
client, and none names a path of a real computer.

| File | What it holds |
|---|---|
| `scene-prims.shmodel` | three shapes moved, turned and scaled with numbers that are hard to write down, a group, a typed place, one object left out of the export, a large move and its opposite |
| `scene-linked.shmodel` | an undo followed by another step (the new object has the number the undone one had, as layout 2 numbered things), a linked copy, a mesh edited under both, a copy made independent and extruded, a collection, undo, redo and a branch |
| `scene-checkpoints.shmodel` | three checkpoints, one let go, two gone back to, a step undone at the end |
| `scene-numbers.shmodel` | one mesh edited with numbers of every width a step holds: a move with seventeen digits, a UV move, a cut, an extrude with very small and very large amounts |
| `scene-torn.shmodel` | `scene-prims` with one more step whose record is cut off halfway, as a studio that stopped while saving leaves it |

Each `.out` beside a project is the game file the layout 2 studio exported from the history in its memory (for the
torn one: from the steps that are whole), byte for byte. The histories are made by `prims`, `linked`, `checkpoints`
and `numbers` in `crates/studio-art/src/scene/kept_tests.rs`, which a test compares with what the files read as.
