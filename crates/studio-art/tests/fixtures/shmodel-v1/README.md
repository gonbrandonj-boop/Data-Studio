# Source projects in layout 1

Written on 2026-12-23 by the studio's layout 1 writer (`edit::project::whole` and, for the torn one, record by
record) as it stood before layout 2 existed. They are never written again: a test that reads them proves that a
later studio still opens what an earlier one saved.

The meshes are made up for the tests (a square of two triangles with one vertex frame, a triangle, a character
triangle of two bones). No file here comes from a game client.

| File | What it holds |
|---|---|
| `item-edits.shmodel` | an item mesh: a whole-mesh reshape, a move of two points, an extrude, one corner's UV moved; all four in effect |
| `item-replaced-undone.shmodel` | an item mesh: a move, the mesh taken from a model file, a cut edge, and a turn that is undone (three of four in effect) |
| `character-weights.shmodel` | a character mesh: a point moved and its weights set |
| `item-journal-torn.shmodel` | as a stopped studio leaves it: steps written one by one, an undone step dropped by the next, and an end that is not whole |

Each `.out` beside a project is the game file the layout 1 document made of it (`mesh_doc::made`), byte for byte.
