# M7: every capability, its stage and its state

One row per capability the original brief names for 3D work (section 4; the IDs are those of `docs/M7_ROADMAP.md`).
States: *not built*; *there before M7*; *written*; *tested* (a named test passes); *partly* (the note says which
part is run in the window and which is missing); *tested, and run in the real window* (on a disposable copy of a
sample client; the note names the window scenario). Nothing is game-verified: the game checks are the owner's.
A capability counts for M7 only when it is at least tested and run in the window, or the owner has agreed to defer it.

## B1 Scene and selection

| Capability | Stage | State | Note |
|---|---|---|---|
| New scene | M7.2 | tested, and run in the real window | "New model" opens an empty scene: objects in a tree, each mesh a game file's bytes with steps (m8a) |
| Open a game model as a document | M7.1 | tested, and run in the real window | item and character meshes, clips and pictures, each a document with steps (m7a, m7c, m7p) |
| Open a source project | M7.1 | tested, and run in the real window | `.shmodel`, read and written by tests, and loaded in the window through the studio's own command (m7t); the Open dialog is the system's and is not driven |
| Save: change list, new file, source project | M7.1 | tested, and run in the real window | the change list for meshes, pictures and clips (m7a, m7c, m7p); a new file and a source project through the studio's own commands (m7t), since the file dialog is the system's and is not driven |
| Recover after a stop | M7.1 | tested, and run in the real window | a mesh's steps, a clip's steps and a picture's strokes are offered after the window was stopped hard, and brought back when asked (m7b, m7k); a studio that closes takes the files of documents with nothing unsaved along |
| Duplicate an object | M7.2 | tested, and run in the real window | a copy with a mesh of its own (m8a, m8e) |
| Link and instance objects | M7.2 | tested, and run in the real window | a linked copy shares its mesh: an edit of the mesh shows in the copy; "make independent" gives it its own (m8a, m8b, m8e). That an edit reaches no other mesh is held by a test |
| Collections and groups | M7.2 | tested, and run in the real window | a collection is made, filled from the selection, selects its objects, loses one and is removed while its objects stay (m8y); an object with no mesh holds others as a group (m8a) |
| Hierarchy and reparenting that keeps the pose | M7.2 | tested, and run in the real window | hung by key with the place in the world kept; a cycle is refused (m8a, m8e). A pose that would shear is said: held by a test, not run in the window. Hanging by dragging a row is not driven in the window |
| Outliner with search | M7.2 | tested, and run in the real window | the tree with its levels; a search lists the object named so, says when none is, and is no step (m8a, m8y) |
| Hide, lock, isolate | M7.2 | tested, and run in the real window | hide by key (m8a); a locked object is not moved, not edited and Tab does not go into its mesh (m8y); "left out of the game's file" is said before the export (m8b); isolate is of the view only (m8a) |
| Move, turn, scale a selection | M7.1 | tested, and run in the real window | points, edges and faces; by handle and by numbers (m7a, m7d) |
| Pivot: selection centre, origin | M7.1 | tested, and run in the real window | a handle turns and scales about the middle of what is selected (m7d); typed ones about that middle or, ticked, about the file's origin (m7s) |
| Custom pivot and object origin | M7.2 | tested, and run in the real window | a pivot typed is a step and the object stays where it stands (m8a, m8e). Turns and scales about it, and the origin moved into the mesh, are held by tests |
| Local and world axes | M7.2 | tested, and run in the real window | switched by its key in the window (m8a); what each does to a move, a turn and a scale is held by tests (`scene/place_tests.rs`) |
| Snap to steps | M7.1 | tested, and run in the real window | typed steps, and Ctrl while dragging: a snapped drag is run in the window (m7v snap, M7.2) |
| Snap to vertices, edges, faces, grid | M7.3 | tested, and run in the real window | a moved selection is brought level with the point, the place on the edge or the face under the pointer, or to a multiple of a typed grid size; nothing under the pointer moves as dragged; of two points as near the lower number wins; what a nearer face hides is not snapped to (`tests/ui/edit3dSelect.test.ts`; m73c, also on an object that stands turned and mirrored; m73w) |
| Numbers typed for a transform | M7.1 | tested, and run in the real window | move, turn about an axis, scale (m7a, m7d) |
| Box selection | M7.1 | tested, and run in the real window | with 'only what is seen' (m7a) |
| Lasso selection | M7.3 | tested, and run in the real window | a drawn outline takes what lies wholly inside it; "Only what is seen" leaves out what a nearer face hides; Escape drops the outline (`tests/ui/edit3dSelect.test.ts`; m73c). On 124,500 triangles "only what is seen" takes 1 to 3 seconds (`docs/PERFORMANCE.md`) |
| Loop and ring selection | M7.3 | tested, and run in the real window | Alt+click and Ctrl+Alt+click on an edge; a loop ends where three or five edges meet and at a border follows it, a ring ends at a triangle, a hole or an edge of three faces; both close on a closed band (`tests/ui/edit3dSelect.test.ts`; m73c, m73w) |
| Grow, shrink, linked, invert, all | M7.1 | tested, and run in the real window | More, Less, Linked, All and None (m7s); Invert is tested |
| Orthographic views | M7.1 | tested, and run in the real window | a parallel view and looks from the six sides (m7d) |
| Keyboard controls that can be changed | M7.2 | tested, and run in the real window | a window of the keys: a clash is refused, typing is spared, the change holds after a restart; the mesh editor reads the same keys (m8k, m8z) |

## B2 Polygon modelling

| Capability | Stage | State | Note |
|---|---|---|---|
| Planes, boxes, cylinders, spheres with settings | M7.2 | tested, and run in the real window | sizes and counts typed; each is written as a game file at once; a setting the file cannot hold is refused (m8a) |
| Curves | M7.3 | tested, and run in the real window | a curve is an object of its own: points, radius, sides and steps typed, looked at before they are made, refused in words; it stays a curve through save, close and reopen and is changed in numbers after; a modifier builds on it; "turn into a mesh" is a looked-at step with the same game file before and after (`edit/curve_tests.rs`, `scene/stack_kinds_tests.rs`; m73f, m73w). A tube wider than its tightest bend crosses itself: not checked |
| Object mode | M7.2 | tested, and run in the real window | whole objects are moved by the handle (a preview, one step on release, along one axis, snapped, Escape) and placed by numbers (m8a); Tab goes into the object's mesh and back (m8b). Turning and scaling by the handle are not driven in the window |
| Vertex, edge and face modes | M7.1 | tested, and run in the real window | keys 1, 2, 3 (m7a, m7d) |
| Extrude | M7.1 | tested, and run in the real window | faces, by a typed distance (m7a) |
| Inset | M7.3 | tested, and run in the real window | faces together or each alone, with a depth; shown before it is made, one step, refused in words (`edit/ops_fill_tests.rs`; m73a; on real item, vertex-frame and character meshes m73g) |
| Bevel | M7.3 | tested, and run in the real window | edges by a width and segments; UVs, normals, weights and frames of the new points come from the old by their shares; a width the faces cannot hold is refused with the number (`edit/ops_cut_tests.rs`, `edit/unsafe_tests.rs`; m73a, m73g, m73w). Along a UV seam the band closes the seam: the review of the step says so |
| Bridge | M7.3 | tested, and run in the real window | two open edges, or two rows of them, joined by faces, with a twist (`edit/ops_fill_tests.rs`; m73b) |
| Subdivide | M7.3 | tested, and run in the real window | faces of three or four corners cut into smaller ones, the faces beside them kept whole (`edit/ops_cut_tests.rs`; m73a, m73g) |
| Slide | M7.3 | tested, and run in the real window | points along an edge each, by a share; corners whose picture was joined across an edge at the point stay joined (the faces are walked round the point, so the same UV beyond a seam is not followed), a seam stays a seam, and a seam that ended at the slid point is said to run on (`edit/ops_cut_tests.rs`, `edit/unsafe_tests.rs`; m73b, m73g). On a mesh of triangles only it is refused in words |
| Loop cut | M7.3 | tested, and run in the real window | one or more cuts round a ring of four-cornered faces, at a place along the edge; ends at a border or a triangle and says where (`edit/ops_cut_tests.rs`; m73a, m73c, m73g, m73w) |
| Cut an edge (at any point of it) | M7.1 | tested, and run in the real window | at a typed place along it (m7d) |
| Knife across faces | M7.3 | tested, and run in the real window | places clicked on points, edges and the middle of an edge; Backspace takes the last place back, Escape drops the cut first and the tool second, Enter cuts as one step (`edit/ops_cut_tests.rs`, `tests/ui/edit3d.test.ts`; m73b, m73w) |
| Fill | M7.3 | tested, and run in the real window | a hole's border becomes one face, or a face is made through chosen points; edges that close no hole are refused (`edit/ops_fill_tests.rs`; m73b) |
| Weld and merge | M7.1 | tested, and run in the real window | points welded at their middle or at the first (m7d) |
| Dissolve | M7.3 | tested, and run in the real window | points, edges and faces taken out with what is beside them joined; refused in words where the join would be no face (`edit/ops_fill_tests.rs`; m73a, m73g) |
| Split and detach | M7.3 | tested, and run in the real window | faces split off with points of their own (m73a, m73g); in a scene a selection becomes an object of its own in one step (m73c) |
| Delete | M7.1 | tested, and run in the real window | faces (m7d) |
| Flip a face | M7.1 | tested, and run in the real window | m7d |
| Mirror | M7.3 | tested, and run in the real window | a selection mirrored in a plane, as a copy or in place, welded at the plane; winding is turned so the faces look outward; a point drawn onto the plane in a vertex frame is named (`edit/ops_fill_tests.rs`, `edit/unsafe_tests.rs`; m73a, m73g) |
| Proportional (soft) editing | M7.3 | tested, and run in the real window | a move, turn or scale takes its surroundings along, less the farther, within a typed radius; by numbers and by a dragged handle with a preview; one step (`edit/ops_soft_tests.rs`; m73b, m73g). The frame normals after it are recalculated, not carried |
| Smooth and hard edges | M7.3 | tested, and run in the real window | an edge made hard parts its normals, made soft gives one normal across; what is already so is refused with its reason (`edit/ops_cut_tests.rs`; m73b, m73g) |
| Check: winding, open and non-manifold edges, flat faces, seam splits, triangle count | M7.3 | tested, and run in the real window | "Check the mesh" lists each finding with its count, and a finding selects its points, edges or faces; it is no step (`edit/check_tests.rs`; m73b, m73c, m73g) |

## B3 Non-destructive modelling

| Capability | Stage | State | Note |
|---|---|---|---|
| A modifier stack that can be reordered, with view and export switches | M7.3 | tested, and run in the real window | per object, kept in the source; add, set in numbers with a look that makes no step, reorder, switch off for the view or for the export, copy, remove, each one step that Undo takes back; there again after save, close and reopen, a checkpoint and a studio that stopped (`scene/stack_tests.rs`, `scene/stack_kinds_tests.rs`; m73d, m73e, m73w) |
| Mirror, array, bevel, subdivision, solidify | M7.3 | tested, and run in the real window | each added, set, refused in words, undone and made again; the view and the export build the same mesh (`edit/stack_shape_tests.rs`, `scene/stack_kinds_tests.rs`; m73d mirror and subdivision, m73e the others). Moving a mesh's origin takes a Mirror's plane along, so the same is built; an origin step an earlier studio wrote is made again as it was made then (`scene/stack_tests.rs`) |
| Boolean, deform, shrinkwrap | M7.3 | tested, and run in the real window | a Boolean of two closed meshes in its three ways, following the other object as it moves; twist, taper and bend; points drawn onto another object within a reach (`edit/stack_bool_tests.rs`, `edit/stack_bend_tests.rs`; m73e deform, m73f the others). A Boolean refuses a mesh that is not closed, and one with bone weights or vertex frames, by name; a shrinkwrap point as near to two faces takes one; a mesh's origin is not moved under a Deform, which bends about it |
| Triangulate, decimate | M7.3 | tested, and run in the real window | every face made triangles; triangles taken away to a share or within a distance (`edit/stack_shape_tests.rs`; m73e) |
| Curve and procedural construction | M7.10 | not built |  |
| Parameters used again | M7.10 | not built |  |
| Explicit baking, the same every time | M7.3 | tested, and run in the real window | "Bake" is looked at first and is one step that makes the stack the mesh; refused while a modifier is off for the export or cannot be built; the game file is the same bytes before and after the bake, twice in a row and after a reopen (`scene/stack_kinds_tests.rs`; m73d, m73f, m73w) |

## B4 Sculpting and topology

| Capability | Stage | State | Note |
|---|---|---|---|
| Brush radius, strength, falloff, pressure | M7.4 | not built |  |
| Masks and symmetry | M7.4 | not built |  |
| Grab, draw, smooth, crease, flatten | M7.4 | not built |  |
| Remesh | M7.4 | not built |  |
| Retopology | M7.4 | not built |  |
| Project detail | M7.4 | not built |  |
| Levels of detail | M7.4 | not built |  |
| Transfer attributes with a review | M7.4 | not built |  |

## B5 UV and surface painting

| Capability | Stage | State | Note |
|---|---|---|---|
| A UV view of the mesh over its picture | M7.1 | tested, and run in the real window | m7u |
| Select and move, turn, scale UV points and islands | M7.1 | tested, and run in the real window | the UVs of the selected faces are moved and flipped by numbers and dragged (m7u), and the whole island of a face is selected (m7t); turn and scale by numbers are tested; one corner is chosen and moved apart from its face, by numbers or by a drag, or together with the corners that share its place (m7v uv, M7.2) |
| Cut and stitch seams | M7.5 | not built |  |
| Unwrap and project | M7.5 | not built |  |
| Pin, relax, straighten | M7.5 | not built |  |
| Pack with padding | M7.5 | not built |  |
| Texel density | M7.5 | not built |  |
| Show overlaps and stretching | M7.5 | not built |  |
| Paint in 2D | M7.1 | tested, and run in the real window | on the picture in the UV view (m7p) |
| Paint in 3D | M7.1 | tested, and run in the real window | on the model (m7p) |
| Brush size, strength, hardness; pick a colour | M7.1 | tested, and run in the real window | size, strength, hardness, colour and alpha set in the panel (m7p); Alt+click takes a colour and is tested, not run in the window |
| Fill | M7.5 | not built |  |
| Layers and masks | M7.5 | not built |  |
| Clone | M7.5 | not built |  |
| Paint symmetry | M7.5 | not built |  |
| Seam bleed | M7.5 | not built |  |
| Mipmaps written with the picture | M7.1 | there before M7 | the picture writers make them |

## B6 Materials and baking

| Capability | Stage | State | Note |
|---|---|---|---|
| Material graph | M7.6 | not built |  |
| UV transforms, colour and mask operations | M7.6 | not built |  |
| Preview lighting | M7.6 | there before M7 | two fixed lights |
| Transparency | M7.6 | there before M7 | alpha cut and blend in the viewers |
| Game material presets | M7.6 | not built |  |
| Bake diffuse, normal, ambient occlusion, emissive, masks | M7.5 | not built |  |
| Game material mapping, said per channel | M7.6 | not built |  |

## B7 Rigging and deformation

| Capability | Stage | State | Note |
|---|---|---|---|
| Build, edit, mirror bone chains | M7.7 | not built |  |
| Bone names and roll | M7.7 | not built |  |
| Parents | M7.7 | not built |  |
| Bind pose | M7.7 | not built |  |
| Attachment points | M7.7 | not built |  |
| IK and FK | M7.7 | not built |  |
| Constraints | M7.7 | not built |  |
| Automatic skinning | M7.7 | not built |  |
| See weights as colours | M7.1 | tested, and run in the real window | m7u |
| Set weights of a selection by numbers | M7.1 | tested, and run in the real window | up to three bones; a fourth and a bone the file lacks are refused in words (m7u) |
| Paint weights | M7.7 | not built |  |
| Weight symmetry, locked groups, transfer | M7.7 | not built |  |
| Normalise weights | M7.1 | tested, and run in the real window | 'Make them add up to 1' when weights are set, and for weights already there: the ratios are kept, a point whose weights add up to nothing is refused, points already at 1 are left alone (m7v weights, M7.2) |
| Corrective shapes | M7.7 | not built |  |
| Find: no weight, bad bind matrix, cycles, too many influences | M7.7 | not built | M7.1 refuses a fourth influence and a bone the file cannot name, naming the vertices |

## B8 Animation

| Capability | Stage | State | Note |
|---|---|---|---|
| Play, scrub, step a clip | M7.1 | there before M7 |  |
| Trim a clip | M7.1 | tested, and run in the real window | m7c |
| Scale a range in time | M7.1 | tested, and run in the real window | the whole clip is retimed (m7c), and a range inside it: the keys outside stay, keys that would fall on one frame are refused (m7v clip, M7.2) |
| Change one key of one bone | M7.1 | tested, and run in the real window | a turn and a move at one frame; bones have numbers only, a clip file holds no names (m7c) |
| Timeline and dope sheet | M7.8 | not built |  |
| Graph editor and curves | M7.8 | not built |  |
| Stepped, linear, smooth | M7.8 | not built |  |
| Clip library | M7.8 | not built |  |
| Blending and layers | M7.8 | not built |  |
| Pose library and mirroring | M7.8 | not built |  |
| Onion skin | M7.8 | not built |  |
| Root motion | M7.8 | not built |  |
| Retargeting | M7.8 | not built |  |
| Bake to the samples the game holds | M7.8 | not built |  |

## B9 Effects and simulation

| Capability | Stage | State | Note |
|---|---|---|---|
| Emitters, particles, trails from nothing | M7.9 | not built |  |
| Effect meshes and animated pictures | M7.9 | not built |  |
| Curves and attachments | M7.9 | not built |  |
| Change values of an existing effect | M7.9 | there before M7 | effect files' values are edited today |
| Cloth and secondary motion preview | M7.10 | not built |  |
| Collisions | M7.10 | not built |  |
| Bake a simulation | M7.10 | not built |  |

## B10 Procedural tools and rendering

| Capability | Stage | State | Note |
|---|---|---|---|
| Geometry node groups | M7.10 | not built |  |
| Material node groups | M7.10 | not built |  |
| Safe limits for evaluation | M7.10 | not built |  |
| Cameras and lights | M7.11 | not built |  |
| Shading presets and environment | M7.11 | not built |  |
| Turntables | M7.11 | not built |  |
| Transparent renders | M7.11 | not built |  |
| An icon from the model into one atlas cell, the others untouched | M7.1 | tested, and run in the real window | m7i |
| Icon templates and batches | M7.11 | not built |  |

## C1 The workspace

| Capability | Stage | State | Note |
|---|---|---|---|
| Main viewport with orbit, pan, zoom | M7.1 | there before M7 |  |
| Inspector for what is selected | M7.1 | tested, and run in the real window | what is selected is counted, with the size of the box around it; one point's place and one face's UVs (m7s, m7t); the bones and weights of its points (m7u) |
| Settings of the active tool | M7.1 | tested, and run in the real window | extrude distance, cut place, weld place, snap steps, brush (m7a, m7d, m7p) |
| Frame the selection | M7.1 | tested, and run in the real window | the F key (m7a, m7d) |
| Grid | M7.1 | there before M7 |  |
| Wireframe | M7.1 | there before M7 | in the row's viewer |
| Bounds | M7.1 | tested, and run in the real window | a box around what is selected, or around the whole mesh, and its size in words (m7s) |
| Bones drawn | M7.7 | there before M7 | for a clip alone |
| Sockets, hitboxes where known | M7.7 | not built |  |
| Alpha cut-outs, both sides | M7.1 | there before M7 |  |
| Dockable timeline | M7.8 | not built |  |
| Screenshot | M7.11 | not built |  |
| Original, Modern, Ultra and Game Camera previews, each labelled | M7.11 | not built |  |

## C2 Parts, budgets, topology

| Capability | Stage | State | Note |
|---|---|---|---|
| Select, rename, order, hide, isolate, duplicate, merge, split, remove parts | M7.2 | tested, and run in the real window | the parts of a model are the scene's objects, and each of these is a step that Undo takes back: select, rename, hide, isolate, duplicate, remove (m8a), split (m8b), order and join (m8y) |
| Live vertex and triangle budgets | M7.1 | tested, and run in the real window | counts against what the game's file holds, in the editing view |
| Normals and winding seen | M7.3 | tested, and run in the real window | normals drawn as lines of a typed length; a face wound against the others stands out and the check names it (`tests/ui/edit3dSelect.test.ts`; m73c) |
| Tangents | M7.6 | not built |  |
| Error shown before decimation | M7.4 | not built |  |
| Topology changes reviewed against seams, weights, vertex frames | M7.3 | tested, and run in the real window | after each step "The last edit" says what changed in points, faces, the file's vertices and triangles, seams, hard edges, weights and frames, and never says "kept" when a vertex lost its place (`edit/check_tests.rs`); two fixtures whose weights and frames follow a law name every unsafe change, and every tool that changes joins passes on both; a weld at the middle mixes the bone weights, one at the first names whose weights and frames went, and a weld an earlier studio wrote into a project is made again with the weights it kept then (`edit/unsafe_tests.rs`); on real meshes m73g |
| Sources, stacks and settings that cannot be exported are kept | M7.1 | tested, and run in the real window | a mesh's steps are kept in its `.shmodel` project; a scene's objects, history and checkpoints are there again after a save, a close and a reopen, and after a studio that stopped (m8b, m8c, m8e; M7.2); there are no stacks or settings beyond steps yet |
| No influence dropped unseen | M7.1 | tested, and run in the real window | a fourth influence is refused, naming the points (m7u) |

## C3 Materials, pictures, icons

| Capability | Stage | State | Note |
|---|---|---|---|
| Material flags, blend, alpha, specular, two sides | M7.6 | not built |  |
| Replace a DDS, TGA or PNG | M7.5 | there before M7 | from the picture's own page |
| Live `_M.dds` masks | M7.6 | not built |  |
| UV seams and offsets | M7.5 | not built |  |
| Transparent PNG and DDS icon rendering | M7.1 | tested, and run in the real window | the model's picture, see-through around it, goes into the DDS sheet's cell (m7i, m8f) and is saved as a PNG from the model view in four sizes (m7v icon, M7.2; the save window is the system's and is answered by the run, not driven) |
| Cell mapping, crop, alignment | M7.11 | not built | M7.1 writes one chosen cell |
| The record's reference and the atlas change reviewed together | M7.11 | not built |  |

## C4 Bind pose, weights, clips by format

| Capability | Stage | State | Note |
|---|---|---|---|
| Bind-pose checks, hierarchy, sockets | M7.7 | not built |  |
| Clip selection, playback, scrub, frame steps | M7.1 | there before M7 |  |
| Trimming | M7.1 | tested, and run in the real window | m7c |
| Conversion between clip forms | M7.8 | not built |  |
| ANI, VANI, MAni, 3DE each by its real format | M7.12 | there before M7 | read; ANI written |
| Episode 8 ANI6 folders and ANIMATIONS=1 told apart from a byte format | M7.12 | not built |  |
| Fallback clips; equipment across races, genders, bodies, poses | M7.13 | not built |  |

## C5 Effects by format

| Capability | Stage | State | Note |
|---|---|---|---|
| EFT, EF2, EF3: emitters, lifetime, colour and blend curves | M7.9 | there before M7 | values edited |
| 3DE mesh animation | M7.9 | there before M7 | preview |
| SEFF | M7.9 | there before M7 | read |
| Effect and sound timing, attachment points, skill links | M7.9 | not built |  |
| Losses said per format | M7.9 | not built |  |

## C6 Exchange formats

| Capability | Stage | State | Note |
|---|---|---|---|
| `.3DO` and `.3DC` from GLB, glTF, OBJ, FBX | M7.12 | there before M7 |  |
| `.3DO` and `.3DC` to GLB, glTF, OBJ, FBX | M7.12 | there before M7 |  |
| `.SMOD` both ways | M7.12 | there before M7 | import to a building; export |
| MON, ITM, MLT, MLX, ALT, PC, CTL lookup files | M7.12 | there before M7 | ITM, MON, MLT, ALT edited; MLX read |
| Names, picture paths, sidecars, MTL options, spaces, duplicate materials, missing files | M7.12 | not built |  |
| Text and binary FBX, static and animated, told apart | M7.12 | not built |  |

## C7 Fidelity

| Capability | Stage | State | Note |
|---|---|---|---|
| A report per channel: axes, units, winding, transforms, topology, normals, tangents, UV sets, materials, pictures, bind matrices, influences, clips, morphs, timing, effects | M7.12 | not built |  |
| Tolerances and exact losses | M7.12 | not built |  |
| Checks by a reader that is not the studio's | M7.12 | not built |  |

## C8 The game files' limits

| Capability | Stage | State | Note |
|---|---|---|---|
| One mesh per file, 16-bit indices: refused in words | M7.1 | there before M7 | the writers refuse |
| 333 and 444 layouts | M7.1 | there before M7 | converted on the file's page |
| A fourth influence, a bone above 255 | M7.1 | there before M7 | the writers refuse |
| The affected vertices shown and selected; repair or remap offered with its error | M7.7 | not built |  |
| A baked export kept apart from the editable scene | M7.1 | tested, and run in the real window | the document keeps the first file and its steps; what goes into the change list or a new file is written from them |

## C9 History, recovery, memory

| Capability | Stage | State | Note |
|---|---|---|---|
| Version migration of saved sources | M7.1 | tested, and run in the real window | a project and a file of kept steps carry their layout number, and a later one is refused in words; a layout 1 project (one mesh and its steps) is read as a scene of one object with the same steps and the same output bytes, and the old file is never written to (m7g, M7.2) |
| Relative references and relinking of missing files | M7.2 | tested, and run in the real window | a picture is named by its path from the project's folder and is found again when the folder is moved; a missing or changed one is said, loses nothing and is found again by hand (m8b). Save As into another folder names every one anew and is no step: held by tests (`scene_doc_tests.rs`), the window saves beside the pictures |
| A source changed underneath is noticed | M7.1 | tested, and run in the real window | mesh, clip and picture documents say when the change list holds another file, also for a tab that is not shown |
| Checkpoints and incremental saves | M7.2 | tested, and run in the real window | a checkpoint names one state and is gone back to as a step that Undo takes back; a save by key only adds to the project file (m8b, m8e); what a stopped studio left is offered and brought back whole (m8c) |
| Bounded history | M7.1 | there before M7 | 200 steps |
| Recovery after a stop | M7.1 | tested, and run in the real window | m7b, m7k: stopped hard, started again, offered, brought back |
| One gesture, one undo step; Escape cancels | M7.1 | tested, and run in the real window | a drag is one step, Escape drops it (m7a, m7p) |
| Buffers bounded; nothing serialised on pointer movement | M7.1 | tested, and run in the real window | a drag previews in the page and sends one step when it ends; steps, strokes and kept pixels are bounded (tests); in the window 600 pointer moves of one drag sent nothing and its release sent one step (m7v memory, M7.2; numbers in `docs/PERFORMANCE.md`) |
| Replaced resources released | M7.1 | tested, and run in the real window | documents are let go with their tab (meshDoc.test.ts); the view disposes what it made; in the window 36 rounds of opening and closing a model and its picture left no canvas, no page node and no document behind (m7v memory, M7.2; the memory read is in `docs/PERFORMANCE.md`, with what did not level off) |
| A lost graphics context recovered | M7.1 | tested, and run in the real window | the editing view is made anew when the context comes back, and a step is still made (m7x) |
| Late preview work dropped | M7.1 | there before M7 |  |

## D The three exercises

| Capability | Stage | State | Note |
|---|---|---|---|
| D1: a blade from an empty scene to a linked item with its icon | M7.13 | not built |  |
| D2: a creature with skeleton, weights, clips, an effect and a monster record | M7.13 | not built |  |
| D3: a costume across bodies with its mask, a variant and every exchange format checked | M7.13 | not built |  |

## Count

199 capabilities: 61 tested, and run in the real window, 25 there before M7, 113 not built. (After M7.1: 37, 5 partly,
4 tested, 25 and 128. M7.2 built its 15 rows, finished the 5 that were partly done and ran the 4 that were only tested
in the window; the build and the runs are in `docs/ACCEPTANCE.md`, "M7.2".)
