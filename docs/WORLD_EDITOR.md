# World editor guide

This guide shows you how to open a map of an old Shaiya client (Episodes 4 to 8), look around in 3D, change it, and
save it safely. It covers the map editor built into Data Studio. You need no earlier knowledge of the program.

Names in **bold** are the words the program shows on its buttons, menus, switches and panels. Keys are written like
Ctrl+S. The program refuses rather than guesses. A refused change changes nothing, and the program says why. This
guide names the refusals you are likely to meet.

## What it is and what it needs

The world editor is the "map tab" of Data Studio. One tab holds one map, and a map is two files:

- The server's map, a `.svmap` file: monster areas, NPCs, portals, respawn areas, ladders and named areas.
- The client's map, `world\<n>.wld`: what a player's game draws and plays, such as buildings, trees, grass, objects,
  effects, sounds and the ground.

The tab shows both files in one picture, and one **Save** keeps both together.

What you need:

- Windows 10 or 11, 64-bit. The Game picture is drawn with Direct3D 11. The page runs in WebView2, which is part of
  Windows 11 and comes from Microsoft on Windows 10.
- `data-studio.exe`. It is one file and needs no other file beside it. To build it yourself, see `BUILD.md`.
- An old client: its `data.sah` and `data.saf`, or an extracted client folder. The editor reads old clients only.
- No project. You can open a client, look at a map, edit it and save it without one. **Settings** (in the sidebar,
  and **Settings…** in the map's **Edit** menu) opens without one too. Nothing in this guide needs a project.
- Optional: a server `Data` folder linked to the client. Its map `n` then opens before the client's own `.svmap`.
  Without one, or when it has no map `n`, the client's own `.svmap` opens.

Nothing is written to your client while you edit. See "Saving, backups and getting a file back".

## Opening a client and a map

1. On the start page choose **Open a client archive…** and pick the client's `data.sah` (or `data.saf`, or
   `data.spk`). For an unpacked client choose **Open an extracted folder…**. You can also start the program with the
   path: `data-studio.exe <data.sah>`. A double click on a `.sah` in Windows opens it once you turn that on with
   **Open .sah and .patch from Windows…**.
2. The client opens in its own tab. If it cannot be opened, a message says "… did not open: …" with the reason.
3. In the client's tree choose **Maps**. The page lists every map of the client (and of its linked server), one row
   per number, with the client's name for it. The box **Find by number or name** searches.
4. Each row has marks:
   - **.wld** or **No .wld**. "No .wld" means the client has no ground for this map.
   - **Server map**, **Client's .svmap** or **No .svmap**: which server file opens. **Server map** is the linked
     server's. **Client's .svmap** is the client's own, used when the server has no such map or none is linked.
   - **Walked** or **Not walked** (see "Checks, comparisons and notes"), or **Walked mark unread** when the mark
     could not be read.
   - **Unsaved edits kept** (see "Unsaved edits after a crash").
5. Choose **Open** on the row. The map opens on the server map's page when there is a `.svmap`, else on the client's
   `.wld` page. If the map has no files any more, a message says "Map N has no files any more".

The tab has three buttons at the top: **3D** (this guide), **Table** (the server map's rows as a table) and **Client
map** (the client's `.wld` on its own page, with this tab's edits; it appears only when the client has a `.wld`). The
choice is remembered. **3D** is greyed, with a reason, when the file's name does not start with a map's number, or
when its size is not the size of your client's map. A map opened without its client says "Open this map from its
client to see it in 3D".

### The two pictures: Studio and Game

Two buttons, **Studio** and **Game**, choose the picture. A map opens in Game when Game can run. If not, **Game** is
greyed and a note says why, for example "The 3D view did not start on this PC: the Output panel says why".

- **Studio** is the studio's own picture, drawn in the window with three.js. It has the handles, the overlays, the
  extra views and every tool.
- **Game** is the picture of the game itself, drawn by the studio's Direct3D 11 renderer in a process of its own. It
  draws your edits too, as **Save** would stage them.

In Game: **Orthographic** and the six axis views are greyed ("The game's own picture is a perspective one: choose the
studio's picture for this view"). **Two views** and **Four views** are greyed ("The game's own picture has one view
only: choose the studio's picture to see more"). Nothing moves: animations are not played ("Not played in the Game
picture"). A click on a building shows a read-only card.

**The game picture's light, time and season** (in **View**) opens the window **The game's picture**. It changes the
Game picture only, never the map. It has the light (**Original**, **Modern**, **Ultra**), a **Time** switch with a
**Time of day** slider (off: noon), the season (**No season**, **Before the season**, **In season**, **After the
season**), **Snow**, **As players see it**, **Monsters and NPCs** (off at first: it draws the server map's monsters
and NPCs where the server would place them) and **Save picture**.

The sun, the sky's colour, the hours of the day (sunrise at 6:00, sunset at 18:00), the frost and the snow in this
window are the studio's own. An old client's map holds none of them, and how the game shows a season was not found.
The tips of the controls say so.

## The page at a glance

### Menus

An item that does not apply is left out (the tools appear once the map is drawn), or greyed with its reason.

- **File**: **Save** (Ctrl+S), **Save as…** (Ctrl+Shift+S), **Save the game's picture…**,
  **Show the map as a table**, **Show the client's map file**.
- **Edit**: **Undo**, **Redo**, **Copy**, **Paste under the pointer**, **Duplicate**, **Delete**, **Find and
  replace**, the choosing, hiding and locking items, the put-on-ground items, **Snap**, the handle settings and
  **Settings…**. Each is named where it is used below.
- **View**: the picture (**The game's picture**, **The studio's picture**), **Look at what is chosen**, **From
  above**, **One view**, **Two views**, **Four views**; the camera; and what is shown: one **Show …** switch per
  kind, **Show the grass**, **Play animations**, **Animations as at 30 frames a second**, **Show a mark and a name
  over each monster area**, **Draw monsters with their models**, **Draw NPCs with their models** and **Hear the
  map**.
- **Tools**: **Select**, **Move**, **Rotate**, **Size**, **Draw a new monster area**, **Draw a new respawn area**,
  **Draw a new sound zone**, **Draw a new named box**; then the windows **Terrain**, **Stamps**, **Generator**,
  **Dungeon builder**, **Dungeon floors**, **Walls**, **Measure distance**.
- **World**: **Water and environment**, **Atmosphere and sound**, **Notes**, **History of the saves**, **Versions**,
  **Proposals**.
- **Build**: **Check the map for problems**, **Heat**, **Load**, **Slope of the ground**, **Collision of the placed
  models**, **Dependencies of the models**, **Performance**, **Changes between two versions**, **Camera spots**, **Say
  the map was walked in the game**.
- **Window**: each panel (opens or closes it), **Fullscreen viewport** (F11), **Save this layout as…**, **Use layout:
  …**, **Forget layout: …**, **Reset layout**.
- **Help**: **Keys of the 3D map**, **Keys of the table and the editor** (F1).

A tool's window opens from its menu item, floats over the picture, and the same item closes it. A right click on the
picture, without moving, chooses what is under the pointer and opens a menu: the **Edit** items (without Undo, Redo
and Snap), **Look at what is chosen** and **From above**.

### Toolbar and status bar

- Top row: **Save**, **Undo**, **Redo** (hover to see what is unsaved and which step each takes); the tools
  **Select**, **Move**, **Rotate**, **Size**; **New** with **Monster area**, **Respawn area**, **Sound zone**, **Named
  box**; how many things are chosen with buttons to choose all like this, copy, paste, duplicate, delete and **Let
  go**; **Snap**; at the right end the **3D**, **Table**, **Client map**, **Studio** and **Game** buttons.
- **Snap**, when on (or Ctrl held), ends a move of a client place on whole multiples of **Grid** (1 step at first) and
  a turn on whole multiples of **Angle** (15 degrees at first).
- A second row holds the handle settings and more ways to choose (see below).
- The status bar shows **FPS**, **Objects** (the client's places and the server's rows), **Frame**, **Triangles**,
  **View**, **Speed**, **Coordinates** (the ground under the pointer in the game's steps: x, height, z) and **Save
  status**. **Save status** says **All saved**, or "Not saved: the server map and N edits of the client's map".

### Panels

- **World Outliner** (left). At the top, **Layers** has the switches for what is shown. Under **Client's map** are
  **Client's places** and one switch per kind. Under **Server's map** are **Monster areas**, **NPCs**, **Portals**,
  **Respawn areas**, **Ladders**, **Named areas**, each with its count. At first the **Named areas** are off, because
  they lie over everything else. Under **The picture** are **Hear the map**, **Grass**, **Play animations**, **Spawn
  marks**, **Monster models**, **NPC models**. When the client lacks models, or more monsters stand on the map than
  are drawn, a line here says how many were found and drawn. Below Layers is the list of everything placed.
- **Details** (right): the thing you chose. A client place shows its kind, row, name, and its position and yaw as
  numbers you can type, a **Label** and a **Folder** of your own, and **Look at it**. A place the client turns also
  has pitch and roll. If the client can make no rotation of the stored directions, the card says why and offers
  **Repair rotation**; **Put the saved rotation back** writes back what the file holds. A server row shows its values,
  edited through the table editor. With many things chosen it shows the shared values, or "mixed", and a number you
  type goes to each; a small arrow puts the saved value back.
- **Content Browser** (bottom), with **Assets** (what this map uses), **Favorites** and **Recent**.
- **History**, **Validation** (the map's problems) and **Output** (the studio's log; look here first when something
  does not start).

### Keys

**Help** > **Keys of the 3D map** lists the keys in force and lets you change them. Choose **Change** on a command,
then press the new key (with Ctrl, Shift and Alt as you hold them). A key that another command has is refused. Escape
keeps the old key. Each command has a button that gives it the studio's own key back, and **Reset all** does so for
every command. The keys are kept on this PC. Defaults:

| Key | Does |
|---|---|
| Ctrl+Z | **Undo** |
| Ctrl+Y, Ctrl+Shift+Z | **Redo** |
| Q, W, E, R | **Select**, **Move**, **Rotate**, **Size** |
| Ctrl+C, Ctrl+V, Ctrl+D | **Copy**, **Paste under the pointer**, **Duplicate** |
| Delete | Delete what is chosen |
| F | Look at what is chosen |
| End | Put what is chosen on the ground |
| Arrow keys | Step what is chosen (Shift: by ten) |
| Page Up, Page Down | Move a client place up and down |
| [ and ] | Turn a client place by a degree (Ctrl: 15) |
| W A S D Q E, with the right button held | Fly forward, left, back, right, down, up |

These stay as they are: Escape lets go of what is chosen or stops a drawing or a drag. Shift makes a step key step by
ten. Ctrl snaps a move and a turn to the **Grid** and **Angle** steps. The right button looks around, and the middle
button slides the view. No command can have Escape, Enter or Tab, nor a key of the studio: Ctrl+S (Save),
Ctrl+Shift+S (Save all), Ctrl+K (Find), Ctrl+E (Quick edit), Ctrl+Shift+P (search the editor's commands), F1, F11
(the viewport alone, and back). On the map, Ctrl+Shift+S is the map's **Save as…**. A key does nothing while a dialog
is open.

## Moving around

- **Hold the right button** and move the mouse to look around. The fly keys then fly, and the wheel sets the speed.
  Without the right button the wheel goes forward. Steps grow with your height over the floor.
- **Hold the middle button** to slide the view.
- **Hold Alt and the left button** to turn the camera about what is chosen, or about what it looks at.
- **Double click** a thing, or press **F**, to fly to what is chosen.
- **Perspective**, **Orthographic**, and **Top view**, **Bottom view**, **Front view**, **Back view**, **Left view**,
  **Right view** are in **View**. North (the game's +z) is up in the Top view. In an orthographic view the picture is
  slid and made larger, where a perspective view is flown.
- **Walk on the ground** keeps the camera on its feet. It needs a ground or floors; otherwise it is refused with "This
  map has no ground or floor read to walk on". The eye height (1.7 steps) and speed (8 steps a second) are the
  program's own choice: no evidence from the game was read for them.
- **Camera faster**, **Camera slower**, **Camera speed as at first**: from 0.05 to 20 times. **View** and **Speed** in
  the status bar show where you are.
- **One view**, **Two views**, **Four views** split the picture. The first view is the one you edit. The others look
  at the same place from above, the front and the side, and are look only.
- **Show the small map**: a small picture of the map in a corner, north up, with the camera on it. A press or a drag
  on it takes the camera there. **Show the ground grid**: a fine line every 10 steps and a heavy one every 100 (twice
  as far apart on a map 2,560 steps wide or wider). **Show the axes**: a widget showing where the game's X (east), Y
  (up) and Z (north) point; each end jumps to the view from that end. The small map and the grid are not drawn again
  after a ground edit until you switch them off and on.
- **Camera bookmarks** (the same window as **Build** > **Camera spots**) keeps named views. **Keep this view** adds
  the camera's view under the name you type. One click on a spot flies there, in perspective and not walking. Spots
  are kept in the studio's own folder for the map.
- **Measure distance** (in **Tools**): click the ground to add points; the window gives each piece and the whole path
  in the game's steps. **Remove the last point** (Backspace) and **Clear** (Escape) take points away. It only reads:
  there is nothing to undo.

## Choosing things

- **Select** (Q): a click chooses what is under the pointer; a second click on the same spot chooses the next thing
  under it. A client place is chosen before the server's shapes. The client's boxes (portals, zones, named boxes) are
  taken where no server shape is under the pointer. A model is taken by its triangles, unless a mark of the server's
  is under the pointer.
- **Ctrl+click** adds a thing or takes it out. A drag on empty ground draws a box, and what it meets on the screen is
  chosen. With **Choose with a line drawn round things** (in **Edit**), or **Lasso** in the second row, the drag draws
  a line instead. **Box** goes back. Ctrl or Shift adds.
- The second row also has **By name** (every client place shown whose model's file name holds the text you typed),
  **All of a kind…**, **Within** (everything shown within a number of steps of what is chosen) and **Invert**.
  **Choose all like this** chooses every row of its kind, or every place of the same model.
- Escape, or **Let go**, lets go of the choice.
- **Hide** hides what is chosen: it is not drawn or picked, and the files do not change. **Isolate** hides everything
  else. **Show all** shows again. **Lock** keeps it drawn but not picked or changed until **Unlock all**. Hidden and
  locked things are never chosen by a box or a rule. What you hide or lock this way is not kept with the map, and is
  let go when rows are added or taken out.

### The World Outliner

The list holds everything on the map. **Search** takes a part of a name, a file or a label. **Category** is one of
Buildings, Shapes, Objects, Trees, Grass, Animated objects, Dungeon geometry, Effects, NPCs, Monsters, Portals, Spawn
zones, Named areas, Sound zones, Restricted zones, Ladders and Other lists. **State** is **Every state**, **Chosen**,
**Hidden**, **Locked**, **With a label** or **File not in the client**. **Group** is **By category**, **By kind**,
**By file or name** or **By my folders**. Buttons close and open every group.

- A click on a row chooses it as a click in the picture does. Ctrl adds or takes out one, and a double click or Enter
  flies there. The arrows, Home and End move the choice. F2 names the one chosen. The left arrow closes its group.
- Shift takes the rows from the last one clicked, at most 20,000 things at once. If the range holds more, the page
  says so and chooses the first 20,000 from the line you clicked before. **By name** in the toolbar and **Choose all
  like this** in **Edit** choose every shown place of a model, however many.
- The eye of a row or a heading hides or shows its things; the lock locks them.
- Your folders and labels are the editor's own, kept in the studio's folder for the map and in none of the game's
  files. A folder is a layer with an eye and a lock. **New folder** makes one, and "Put the N chosen in…" fills it. A
  kept label or folder place for a thing no longer on the map is offered with **Forget it** or **Forget them**.
- Restricted zones (the client's `TacticsZone.zon`) and the pieces of a dungeon are listed, shown and looked at, but
  they are not edited from this list.

## Moving, turning, copying and deleting

- **Move** (W): drag what is chosen by its handles. The arrow keys step it.
- **Rotate** (E): the ring turns an NPC or a client place. **Size** (R): drag a corner of an area or a client box, or
  a sound's ring. Models do not grow in the game, so they cannot be sized.
- The second row sets the handles. **World** puts them along the map's x, y and z. **Local** puts a client place's own
  handles along its own right, up and forward (many things, and server rows, keep the map's directions). **Grid** and
  **Angle** are the steps used when Snap is on or Ctrl is held. **On the ground** makes a client place dragged by its
  middle follow the ground. **Pivot** is **Shared** (many things turn about one point), **Each its own**, or **Set on
  the ground** (click the ground; **Clear** removes it).
- **By** with x, y, z and **Move**, and a number of degrees with **Turn** about y (yaw), x or z, move or turn what is
  chosen by numbers. The server's rows turn about y only. Each is one Undo. **Least**, **Middle**, **Most** line
  things up along x, y or z. **Spread** spaces three or more evenly. **To ground** puts each thing on the ground under
  it, and **To slope** also stands a client place on the slope.
- A server row moves in whole steps on the floor. A drag on a locked thing, or one the table cannot change, is
  refused: "Monster area 3 cannot be moved: …".
- **Copy** takes what is chosen with the other halves of portals, NPCs and ladders. **Paste under the pointer** puts
  the copy under the pointer on the ground. A copy made on another map is checked row by row (its files, maps,
  monsters, NPCs and the map's size). What is refused is said, the rest is pasted once you agree, as one undo step of
  both halves, and a refused row takes its other half with it. **Duplicate** puts a copy beside the original.
- **Alt** held as a drag starts on a chosen thing's body or handle leaves the thing where it is and puts a copy where
  the drag ends. After Duplicate, Paste or an Alt copy of one thing, the copy is the thing chosen. A copy of a server
  row is the last row of its list.
- **Delete** takes out what is chosen with its other half. Placements, effects, sound zones and named boxes go from
  anywhere in their lists. Portals and ladders go only from the end of their lists, because every later row would
  move up; otherwise the program refuses.
- A client NPC goes from anywhere in its list when it has a matching NPC on the server's map: both go in one step. An
  NPC with no server half goes only from the end of the list, and the program refuses with "Only the last NPCs of
  the client's map can be taken out…".
- The client's map is saved with such a removal only together with, or after, the server's map. If the server's map
  still holds the NPC (for example after you undo the server half alone in the **Table** view), the client's map is
  not saved, and the message says to undo until the NPC is back on both maps, or to delete it on the server's map
  again. **Save as…** is held the same way.

### Both halves and "pairs"

Some things exist twice, once in the server's file and once in the client's. The editor treats the two as a pair and
moves, copies and deletes them together, as one undo step.

- **Portals** pair by row: server portal 5 with the client's portal box 5. They pair only while both lists have as
  many rows. If not, the half you moved moves alone and the program says why, for example "the server's map has 12
  portals and the client's 11".
- **Ladders** pair the server's ladder with the client's `objects` row of the same place, also only while both lists
  have as many rows. A ladder placed from the Content Browser adds both rows.
- **NPCs** pair by type and id: the only one of its kind on each side, else the nearest within a short distance of the
  server's first point.

When you move one half and the other did not move, a note appears over the picture ("Its other half, …, did not move
with it.") with the button **Move it too**.

## Placing models from the Content Browser

1. Open the **Content Browser** from the **Window** menu. It needs the client's map file open and the map drawn;
   otherwise it says "Nothing can be placed here: the client's file of this map is not open, or the map is not drawn."
2. Choose a **Category**: **Buildings**, **Shapes**, **Trees**, **Grass**, **Moving models (type 3)**, **Moving models
   (type 0)**, **Dungeon pieces**, **Objects and ladders**, **Effects**, **Music** or **Sounds**.
3. Narrow the list with **Search**, with the switch **On this map**, or with **In at least N maps**. You can show a
   grid of pictures or a list, the figures of the category, and a preview of the item you clicked last. Folders below
   the category's folder can be walked.
4. Drag an item and let go over the picture, or choose it and click the ground (Shift keeps it chosen for more; Escape
   lets it go). Each placement is one edit of the client's map, the new row is chosen so the handles move it at once,
   and Undo takes it back. With no ground under the pointer, nothing is placed and a note says so.

More: a ladder placed from **Objects and ladders** adds the server's ladder row too when a server map is linked, and
says so when none is. A music zone is added around the spot; resize it with **Size**. **Assets**, **Favorites** and
**Recent** show what the map uses, what you starred and what you placed last. An item's side shows **Find all
references on this map**, **Find all references in the client**, and a batch replacement of the file by another, one
undo step. A report lists what the map names that the client does not have.

An icon imports a `.glb` or an `.obj` of your own as a model of the client (it goes into the client's change list).
The import says what it wrote that your file did not give: a normal pointing up, a white vertex colour or a place at
the picture's corner for each vertex that had none, and that the model's collision is the drawn mesh.

**Find and replace** (in **Edit**) renames files that rows name. Every change is listed before it is written, with
whether the client has the new file, and one button writes them as one step. It also proposes repairs for names the
client has no file for, from files with a near name. Which is right is yours to say.

## Terrain

Open **Terrain** from **Tools**. It is offered for a field whose ground is read from the client. Each stroke is one
edit of the client's map, kept in the tab and saved with it. Choose a tool (choose it again to put it down). The left
button shapes the ground; the right and middle buttons still move the camera. The panel has its own **Undo** and
**Redo** buttons.

| Tool | What it does |
|---|---|
| **Raise**, **Lower**, **Smooth** | Drag to raise, lower or smooth the ground. |
| **Flatten** | Brings the ground to the height under the first click. |
| **Set height** | Brings the ground to the height typed. Ctrl+click takes the height under the pointer. |
| **Plateau** | Raises the ground to the height under the first click; higher ground stays. |
| **Terrace** | Brings the ground to steps of the height typed. |
| **Noise** | Roughens the ground; one seed gives the same bumps. **New** gives another seed. |
| **Erode** | Lets ground that is too steep slide down to its lowest neighbour. |
| **Ramp** | Drag from one point to another: the ground between takes the slope. |
| **Slope** | Drag from a point: the ground takes the angle typed, rising the way the drag first went. |
| **Along a curve** | Click points, then **Finish**: the brush under **Lay** is laid along the curve, as one edit. |
| **Measure** | Click two points: the distance, the rise and the slope. |
| **Paint**, **Road**, **Foliage** | See below. |

Brush settings are **Size**, **Strength**, **Shape** (**Circle**, **Square**, **Rectangle**, **Mask (a picture)**),
**Length**, **Turned** and **Falloff**. For a mask, pick a picture: its brightness is the brush. **Places follow the
ground** makes the places on changed ground keep their height above it. The panel shows x, z, height and slope under
the pointer.

- **Paint**: the client draws ground slots 1 to 8 and no more, so no ninth is offered. A slot's eye hides it in the 3D
  view, and its lock stops strokes from changing it. A slot's texture comes from the client's `Terrain\detail` folder;
  slots are added in order; a texture is taken out only if no sample of the slot grid names the slot and it is not the
  field's only one. With coverage textures, **Paint**, **Erase** and **Smooth** change a slot's coverage at the
  **Opacity** you set, and **Slot grid** sets the map's own slot grid. Ctrl+click takes the slot under the pointer.
  **Fill the map where they fit** and **Bake to a picture…** (the whole ground as the game blends it, one PNG) are
  here.
- **Road**: choose **Road**, **Path** or **River**, click points, then **Finish**. **Curved** lays the curve through
  the points. A laid line is listed, with **Redo** (lay it again with the width, depth and slot above) and **Take
  away**. **Models along the line** places fence pieces, wall pieces, a bridge's deck or a row of decorations, with
  dots showing where before they are placed.
- **Foliage**: a rule places a group of models by their weights. **Density** is places per 100 by 100 units of the
  ground a rule may stand on, and **Spacing** is the least distance between two. Drag to paint the rule's area (Shift
  takes area away), then **Fill area**; **Clear area** clears it. Ctrl+click adds a place by hand.

The panel states what terrain does not do: "Not rebuilt: the game's lightmaps and the map's minimap. The studio has no
evidence of how the game makes them, so after Save they still show the old ground's light and picture."

### The generator

**Generator** (in **Tools**) makes a **Forest**, **Mountain**, **Valley**, **Island**, **Village**, **City**,
**Road**, **River**, **PvP arena**, **Monster camp** or **Dungeon decoration** from the client's own models.

1. Choose **What to make**, then where: click the button for the middle, then the map's ground. A road needs a second
   place that it runs to; a valley, a village or a river may take one.
2. Set the amounts, the **Seed** (the same seed always gives the same plan; **New seed** gives another), the models,
   and where a place may stand (slope, heights, clear of things).
3. **Preview** draws the plan on the map and says what it would do. Nothing is changed yet. **Apply** keeps it as one
   edit that one Undo takes back. **Throw away** takes the plan off the map.

While a plan is shown, the tab takes no other edit, Undo included. A monster camp can add a monster area to the
server's map, which is an edit of the server's half with its own Undo.

## Dungeons and floors

A dungeon has no ground, so **Terrain** is not offered. Its floors are those of its layout (`.dg`). If the floors are
not read, there is no ground at all: nothing can be measured or shown under the pointer, and the small map has no
picture.

- **Dungeon builder** lists the pieces of the client's `.DG`. Choose one, and buttons move it one grid step (**−x**
  west, **+x** east, **−z** south, **+z** north, **Down**, **Up**), put its low corner on the grid (**Snap**), turn it
  a quarter (**Turn left**, **Turn right**), choose it to copy from (**Copy**) or take it out (**Delete**). Under
  **Place a piece**, choose a piece of another dungeon of the client in **From** and press **Place**. Each button is
  one edit with its own **Undo**, and the program refuses what the client would not read.
- **Save** puts the dungeon into the client's change list, with the lightmaps pieces of other dungeons bring.
  **Discard** asks "Discard the dungeon's edits?". The edits are kept on the disk until then, so closing the tab or
  the studio loses none. If another tab or window changed them, you are told and can load theirs.
- **Dungeon floors** shows which triangles are floor and the storeys (one alone, the camera taken to one with **Camera
  up a floor** and **Camera down a floor**), **Hide the ceilings**, and the collision's picture. **Floors at the
  selection** puts a place on the floor meant. **Save the small map** writes the dungeon's small map as a picture.
  Nothing here writes the `.DG`: putting a place on a floor is an edit of the map's `.wld`. With no level floor found,
  a band of heights can still be shown alone.

## Water, fog, sky and sounds

**Water and environment** (in **World**) edits what the game loads from the map's files: the water layout with its
**Tile size**, **Colour**, **Frame time** and **Frames**; the fog's colour; the sky; the two cloud sheets; and **Fog
in the file** (its start and end). A setting of one map's water never changes a layout other maps name: the map gets a
layout of its own, written when the map is saved. **Show the water**, **Play the water's frames**, **Draw the sky and
clouds** and **Fog drawn** are previews of the studio's own, saved in no file.

The window states its limits. A dungeon's file names no water layout, so the game draws no water in one, and it holds
no sky names. A map that names no water layout has no water. "The game draws every map's water at height 0: no file
holds a height, so there is none to set." If the tab's edits began on another reading of the file, nothing is edited
until they are saved or taken back.

**Atmosphere and sound** (in **World**) edits the client's music zones and ambient sounds: the file, the radius and
the boxes. Each change is an edit of the client's map, saved with the server map. What no reader names is shown, not
edited. Time of day, weather and seasons are in the map's `.env`, which opens in its own tab. **Hear the map** plays
the music of the zone the camera is over and the sounds near it, from the client's own files, each fading with
distance. It counts the files the client lacks.

## Monsters, NPCs, portals and ladders

These are the server's rows. Choose one and edit it in **Details**. A row has values such as **X from**, **X to**, **Z
from**, **Z to**, **Angle**, **Type**, **Id**, **To map**, **Level from**, **Level to** and **For** (Light, Fury, or
Light and Fury).

- **Draw a new monster area** (or **New** > **Monster area**): draw it on the ground with the left button held; Escape
  stops. A new area is as high as most of its map's. A monster can be changed for another from the client's monster
  table.
- **Draw a new respawn area** copies the chosen respawn area, else the last.
- An NPC's ring turns it. Its way is a list of points: **Add point** adds one after the last, two steps on; **Take
  last point out** removes the last; the first stays where the NPC stands.
- A portal to map 200 leads to a room made for the one who goes in, and there is no file to open.
- **Draw a new sound zone** asks first for its sounds (1 to 4, split by commas). **Draw a new named box** asks for its
  name. Any named box can be deleted: the save re-points the label files that name a box by its place.
- **Walls** (in **Tools**) draws the server's walls, paints them with a brush (one stroke, one undo step of the
  table), asks "Can they get there?" between two clicked cells, and lists pockets of ground the main ground does not
  join (**Find pockets**). When the linked server has a folder of players' walls, a **Players' walls** switch shows
  them.
- **Show a mark and a name over each monster area** puts a mark over each area with its first monster and how many
  kinds it gives. The dots inside an area are places the editor picked: the server picks each monster's place itself.
- **Stamps** (in **Tools**) saves what is chosen as a stamp of both halves. Give it a name, say what it is
  (**Village**, **Castle**, **Camp**, **Forest cluster**, **Dungeon room**, **Marketplace**, **Defensive wall** or
  your own) and choose **Save as stamp**. It lists the files it needs and which the client lacks. Drag a stamp onto
  the map, or put it in the middle of the view. A linked copy follows the stamp when you **Save over** it, but keeps
  its own changes.

## Effects and animations

- A placed effect has a card in **Details**: the effect file, the sequence the row plays, and another sequence you can
  pick. **Play** plays it. It can be copied, replaced and deleted from anywhere in its list. The effect file opens in
  its own tab.
- The studio's pictures play a placed effect again and again. The game plays it once unless an emitter goes on without
  end.
- **Play animations** plays what moves in the Studio picture: moving buildings, vertex models, and the standing clips
  of monsters and NPCs near the camera. It stops while the page is hidden. A note says what plays, what is not drawn,
  and which of it follows the game's rule and which is the studio's approximation. Animations are not played in the
  Game picture.
- Under **Play animations** the list **Played** offers **As the game at 60 frames a second** (the first choice) and
  **As at 30 frames a second**; the same choice is in **View** as **Animations as at 30 frames a second**. It shows
  only while **Play animations** is on in the Studio picture. A moving building or a vertex model steps on a drawn
  frame, in the game as here, so how fast it moves depends on the frames a second: choose the one your players see.
  The standing clips of monsters and NPCs run the same at either. Changing the choice starts the motions again from
  their first pose.

## Checks, comparisons and notes

- **Check the map for problems** lists twins, floating and buried models, rotations that are none and places off the
  field. A click goes to the row. It also opens as the **Validation** panel.
- **Heat** draws monsters, their level, exp and drops an hour on the ground. **Load** draws monsters, placed models or
  effects per cell, or the triangles models cost, with the busiest cells in red. **Slope of the ground** colours the
  ground by steepness, red from an angle you set. **Collision of the placed models** draws the collision meshes and
  lists files that have none. **Dependencies of the models** shows what each model needs and what names each texture;
  what the client lacks is red.
- **Changes between two versions** compares two saved versions, a version and the map now, or a `.wld` from the disk,
  and draws what moved, appeared, went away or changed. A click flies there.
- **Say the map was walked in the game**: after a save that changes walls, areas, portals or ground, the map is marked
  **Not walked** (red) until you press **I walked it**.
- **Notes** pins short notes to places: where the chosen row is, or where you type x and z. **Show** looks at a note;
  **Done** and **Take out** change it at once.
- **Proposals** lists changes that another tool proposed as JSON files in the map's proposals folder; the panel shows
  where that folder is. It shows the plan and draws each result on the map as pending. **Approve**, **Approve all**,
  **Deny** and **Deny all** decide. A command the studio would refuse shows why and cannot be approved.
- Layers (the switches, and your outliner folders) change only what you see, never the files.

## Undo, redo and history

- **Undo** is Ctrl+Z. **Redo** is Ctrl+Y or Ctrl+Shift+Z. The buttons name the step they take.
- They step the half that changed last, first; then the client's half, the server's, and the outliner's folders and
  labels. A gesture that changed both halves is taken back whole.
- **Undo steps back over a save** of the client's map: when no edit of the tab's own is left, Undo takes the last save
  back, and its edits are the tab's again.
- The **History** panel lists the steps of the client's map and of the server map, newest first, with "now" between
  the steps Undo takes and the steps Redo makes again. A click on a step goes there by one Undo or Redo after another
  and stops at the first that changes nothing.
- The **history memory** holds the saves Undo can step back over: 256 MB at first, up to 16,384 MB. With 0, no save is
  kept and Undo stops at each save. When it is full, the oldest save goes first. It is set in the **History** panel.
  **Settings** has it too, under "Undo after a save".
- **World** > **History of the saves** lists each Save of the map with what it changed. **Take back** puts the halves
  that save changed back as they were before it: the server map as an edit to save, the client's map in the change
  list. It is refused while the client's map has edits not saved here.

## Saving, backups and getting a file back

### What Save does

**Save** (Ctrl+S, the **Save** button, or **File** > **Save**) saves the server map, then stages the client's edits in
the client's **change list**, a list of changes the studio keeps for the client. It does not write `data.sah` or
`data.saf`. If the server map's save is refused, the client's edits are not staged either; if only the client's map
has edits, they are staged alone.

The client's archive is written when you save the change list. On the client's page, the **Unsaved changes** panel has
a **Save…** button, and the Client root's menu has **Save changes…**. The dialog says how many changes go into
`data.sah` and `data.saf`, how much `data.saf` grows, and that `data.sah` is written anew with the one from before
kept beside it as `data.sah.before-<date and time>`. Close the game and the old tools on this client first. A save is
refused while a file of the client is open in the studio. For an extracted folder, each file Save replaces or removes
is first kept in the studio's own folder, under **Kept files…**.

### How a map is checked on every save

The editor changes only the bytes of what you changed, on a copy, and reads the copy by the client's own rules before
it keeps it. A file the client would refuse is refused with nothing changed.

- The edited map is written under a temporary name, flushed, opened again and read.
- What was there goes to a `.bak`, and to an `.orig` the first time. The `.orig` is never touched afterwards. The
  `.bak` moves on to the file each save replaced. A save into the change list keeps both in the studio's own work
  folder for the client, as `map-backups\<8 hex>-<map>.wld.orig` and `.bak`. The message after a save names them.
- A rename puts the file in place. If another program holds it, the program tries five times, 150 ms apart.
- The file is then opened and read once more where it is.
- If a save is refused or fails, every edit stays in the tab: "<file> was not saved. Its edits are still in this tab."
- A server `.svmap` saved over itself gets a backup first: `.bak`, then `.2.bak`, and so on, because a backup is never
  replaced by different bytes. For an old server linked to a client, the backup is kept in that client's place. The
  save is refused if the file changed on disk since it was opened, and the message says to use Save a copy, or to
  close the table and open the file again.

### Save as, versions and getting a file back

- **Save as…** writes the server map and the client's `.wld` as new files into a folder you choose, and the tab keeps
  editing the files it opened. Nothing is written if a file of that name (or a label file the save would write) is
  already in the folder, or if the client's edits no longer apply.
- Every save, and the opening of a map, is kept as a version in the studio's own folder for the map, never in the
  client's or the server's files. **World** > **Versions** lists them. Choose one to compare it with the map now, half
  by half; tick the halves and press **Bring back**. The server map comes back as an edit to save, the client's map in
  the change list. A map put back this way keeps no `.orig` or `.bak` of its own.
- **A snapshot of the map as saved now**: type a name and press **Take**. A snapshot holds both halves and stays when
  the oldest saves' copies go. Edits not saved yet are not in it. **Keep only the last** a number of saves with
  **Remove the older**.
- Each change in the client's change list has its own **Undo**, which takes that change out before the client is
  saved.

## Unsaved edits after a crash

While you edit, the tab's edits are also written to the studio's own folder for the map, shortly after each edit (1.5
to 30 seconds, longer for a big record), so a studio that stops before a Save does not take them with it. They are
never written into the game's files.

When the map opens again, a box over the picture says, for each half, that the edits "were not saved when the studio
stopped". The Maps page marks the map **Unsaved edits kept**. For each half you can choose:

- **Bring them back**: they are the tab's edits again, not saved. **Save** writes them and **Undo** takes them back.
  If the client's map is not the file they were made on any more, they are not drawn, and the map's Edit view offers
  to apply them to the file as it is now.
- **Drop them**: after the question "Drop the client's map edits that were not saved?", they are removed from the disk
  and cannot be brought back. The map's files stay as they are.

Until a half is answered, this tab's new edits of that half are not kept on the disk. A save that stopped part way
also leaves its edits kept, and the map is not saved again with other edits until they are brought back or dropped.

## Performance

- **Build** > **Performance** shows the picture's counters, read twice a second: pictures a second, the tool's time
  for a picture, the card's time, draw calls, instances in view and in all, triangles, textures loaded, texture
  memory, mesh memory, requests waiting, the last pick and the last ground update. Where something is not measured, it
  says so and gives no number. While Game shows, the counters are the game tool's.
- **Measure this view** draws the picture again and again for a few seconds from where the camera is; **Copy** copies
  the result as text. **Measure the whole map** moves the camera over a grid of places, times each, and lists the
  slowest places to fly to. It needs the Studio picture and the perspective view, not walking.
- **Draw grass within** (in steps; 0 for however far) leaves out grass farther from the camera. The distance is the
  studio's own, because the game's is not known. 60 pictures a second leave 16.7 ms for each picture.

## The command-line checks

You can check a client's maps without a window, with the starts below. `data-studio.exe` has no console: redirect its
output to a file. If `world-editor.exe` is beside `data-studio.exe`, it runs the same starts in a console: it starts
the studio's exe beside it with the same arguments and ends with its exit code, so a script can use it. Without the
studio beside it, it says so and ends with 1. The starts all begin with `--`; with none, or with a file to open,
`world-editor.exe` says how it is used and ends with 2.

| Start | What it does |
|---|---|
| `--inspect <client, folder or .wld> [ep6 or ep8]`, `--validate` | Read each map and say what it holds. Try nothing. |
| `--roundtrip`, `--test-structural` | Save the unchanged map; add 400 buildings and take them out. |
| `--test-edits`, `--test-terrain`, `--test-dungeon`, `--test-water` | The longer trials, each on a copy. |
| `--map-check`, `--test-all` | Three trials for each map; all trials of maps, effects and server maps. |
| `--test-svmap <.svmap, folder or client>` | Read and try server maps, with damaged files that must be refused. |
| `--test-effects <.eft, folder or client>` | Read and try every effect. |
| `--benchmark <.wld, folder or client> [ep6 or ep8]` | Time reading and editing up to 100,000 places. |
| `--screenshot <client>\world\<N>.wld <out.png>` | Draw map N with the Game renderer and save a PNG. |
| `--screenshot <client or folder> <N> <out.png>` | The same, by client and number. Never replaces a file. |
| `--test-gizmos` | Check the 3D view's own arithmetic in a window that is not shown. |
| `--map-commands`, `--map-read <client or -> <.svmap>` | Print the named commands, and the map's rows, as JSON. |

- A `data.sah` tells its episode. Loose files do not, and most read both ways, so name it: `ep6` for Episodes 4 to 6,
  `ep8` for Episode 8. Any other word is refused.
- No file of the client is written. The trials use a scratch folder under the system's temporary files and remove it.
  Each trial must end byte for byte as the file.
- In a folder, a link is not followed, and a folder deeper than 64 levels is refused by name.
- Exit codes: 0 for a pass, 1 for a failed check or a refused map, 2 for a wrong start. `world-editor.exe` ends with 3
  when the studio stopped with a code that is none of its own.

Every map action (move, turn, resize, add, remove, paste, set a value, terrain strokes, paint, roads, scatter, walls,
atmosphere, stamps, notes) is a named command, so a tool outside the studio can propose changes. The studio holds no
model and no key. A proposal is a JSON file `{ "title", "plan", "commands": [{ "name", "args" }] }` in the map's
proposals folder or opened in the **Proposals** panel. Nothing is applied until you approve it.

## Limits

- A map with bytes after its last list opens to look at, with the count of bytes and the reason on the page, and is
  never edited, because it is not known what the game does with them.
- The extra views are look only. The Game picture has one view and is perspective only. Animations do not play in it.
- A dungeon has no ground. A client draws ground slots 1 to 8 only. Models cannot be sized. The server's rows turn
  about y only.
- Portals and ladders go only from the end of their lists, and so does an NPC that has no matching NPC on the
  server's map. Portals and ladders pair only while both lists have as many rows.
- Restricted zones are read only in the 3D page; their file is edited on its own page. A dungeon's pieces are not
  edited by dragging in the picture or from the World Outliner: use the **Dungeon builder** in **Tools**.
- Thinned grass and a dungeon's layout model cannot be clicked in the Studio picture.
- Terrain does not rebuild lightmaps or the minimap.
- Walking, the grid, the grass distance, and the Game picture's light, day and seasons are the program's own choices,
  not the game's.
- Only Episode 6's game was read for how things move; the other clients' files are played by the same rules.
- The game does not say how many frames a second it draws; 60 is the studio's first choice.
- No map saved by the editor was loaded in the game itself by its makers: the saved files were read back by the
  studio's own readers, written after the game's code. Walk a changed map in your game before you give it to players
  (**Say the map was walked in the game**).
- The checks in "How a map is checked on every save" apply to the map's own save. Writing the change list into the
  client has the checks its Save dialog describes; they are not the same steps.

## Where to report problems

Look in the **Output** and **Validation** panels first. Run `--map-check` or `--test-all` on your client and keep the
report: it names each map that is refused and why. Bug reports and pull requests are welcome. Keep a change small and
include a test.
