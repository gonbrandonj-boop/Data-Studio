# Checks in the game

What the studio's own tests cannot show: that the game itself takes a file the studio saved. The owner runs these on
a test client and a test server, never on the live game, and writes the outcome beside each. Until a line has an
outcome, the studio says of that thing "checked by the studio, not yet in the game", and nothing more.

How to fill it in: **Outcome** is `ok`, `wrong` (say what you saw) or `not run`. **Client** is the episode and the
kind of client you used (for example "Episode 5, data.sah"). Keep a copy of the client's `data.sah` and `data.saf`
and of the server's files before you start.

## M1: an item changed in Quick edit, reviewed and saved

Each check starts from a client the game runs without any change.

| # | Do this in the studio | Then in the game | Expected | Client | Outcome |
|---|---|---|---|---|---|
| 1 | Quick edit (Ctrl+E): find one item, change its required level, press Ctrl+Enter, apply to the client only. Then Save on the client | Start the client, hover the item | The new level shows; every other item shows as before | | not run |
| 2 | As 1, but change the item's name | Hover the item, and look at it in a shop list | The new name shows in both; no other name changed | | not run |
| 3 | As 1, with the server's item file linked: apply to the client and to the server's file | Start the server and the client; try to wear the item below and at the new level | Refused below the level, worn at it | | not run |
| 4 | As 1, with the database connected and writing on: apply to the client and the database | Restart the server; look at the item on a character | The server and the client agree on the level | | not run |
| 5 | Change two items, and in Review untick one of them. Apply. Then Save on the client | Hover both items | Only the ticked item changed in the game; the other change is still waiting in the studio | | not run |
| 6 | After 1, in the studio take the change back (Undo, then save again) | Start the client, hover the item | The old level is back | | not run |
| 7 | After 1, close the studio, start it again, open the same table | — | The table shows the saved level; nothing is offered to bring back | | not run |

## M6: an item's model edited in the studio

Each check starts from a client the game runs without any change. Use an item you can drop on the ground and hold.

| # | Do this in the studio | Then in the game | Expected | Client | Outcome |
|---|---|---|---|---|---|
| G1 | Open a weapon's `.3DO` (Find, its file name). In "Edit this model" turn it 90 about Y, "Make it a step", "Add to change list". Then Save on the client | Drop the weapon; hold it | It lies and is held turned by a quarter; the game starts and the item draws | | not run |
| G2 | As G1, but "Take the mesh from a model file…" with a small `.fbx` or `.glb` of your own, then "Add to change list" and Save | Drop the item; hold it | The new shape is drawn, with the item's old picture laid on it by the new file's UVs | | not run |
| G3 | After G2, Undo in the studio (Ctrl+Z), "Add to change list", Save | Drop the item | The old shape is back | | not run |
| G4 | On the row of a weapon list (`.ITM`) that draws the mesh: "Replace from a model file…" with a model that has a picture; Save | Drop the item | The new shape with the new picture | | not run |

## M7.1: a model, its picture and a clip edited in the studio

Each check starts from a client the game runs without any change. After each, Save on the client's page, start the
game and look. Nothing here was seen in a game by the studio's own tests.

| # | Do this in the studio | Then in the game | Expected | Client | Outcome |
|---|---|---|---|---|---|
| G5 | Open a weapon's `.3DO`, "Edit points and faces". Faces (3), select a few, Move them a little with the handle; "Add to change list" | Drop the weapon; hold it | The moved part is where you put it; the rest is as before | | not run |
| G6 | As G5, but Extrude the selected faces by 0.1, then Cut an edge and Weld two points | Drop the weapon | The new shape draws whole, without holes or black faces | | not run |
| G7 | On the same model open UVs, move the UVs of the selected faces by 0.25 in U; add to the change list | Drop the weapon | The picture sits shifted on those faces only | | not run |
| G8 | Paint: a stroke of a strong colour on the model; "Add the picture to the change list" | Drop the weapon | The stroke is on the weapon, as sharp as the rest of its picture | | not run |
| G9 | Open a character's armour `.3DC`, "Edit points and faces", weights view; set the selected points to one bone with weight 1; add to the change list | Wear the armour and run | The points follow that bone; nothing else of the armour moved differently | | not run |
| G10 | Open a character's `.ANI` (an idle or a run), "Change this clip": trim it to its first half; add to the change list | Stand or run with that character | The clip plays its first half and loops; no bone jumps | | not run |
| G11 | The same clip: turn one arm bone by 25 degrees at one frame | Watch the clip | The arm turns at that frame and comes back, with nothing else changed | | not run |
| G12 | On an item's row: its model's view, the camera button, pick the icon's cell; add to the change list | Open the inventory with that item | The item's icon is the new picture; the icons beside it are as before | | not run |

## M7.2: a model built from nothing, and the rows M7.1 left partly done

Each check starts from a client the game runs without any change. After each, Save on the client's page, start the
game and look. The studio's own runs of these used made-up clients and the Episode 6 sample; nothing here was seen
in a game.

| # | Do this in the studio | Then in the game | Expected | Client | Outcome |
|---|---|---|---|---|---|
| G13 | On the start page, "New 3D scene". Add a box for a blade, a box for a guard and a cylinder for a grip, with typed sizes; place them; "What the game gets" shows one mesh. Open the client's item table and select a one-handed sword's row; in the scene, "Look at the link", read what it will write, then "Link". Save on the client | Drop that sword; hold it | The new shape is drawn in place of the old one, held by the grip, with the row's old picture laid on it; the game starts | | not run |
| G14 | After G13, under "Pictures" in the scene name a picture of your own for the model, link again, Save | Drop the sword | The new shape with the new picture | | not run |
| G15 | After G13, on the sword's row open its model's view, the camera button, pick the icon's cell; add to the change list; Save | Open the inventory with that sword | The sword's icon is the new picture; the icons beside it are as before | | not run |
| G16 | In the scene of G13 scale the guard by -1 on one axis (a mirror), link again, Save | Drop the sword and walk around it | The guard is lit and drawn from outside on every side: no face is see-through or black | | not run |
| G17 | Open a weapon's `.3DO`, "Edit points and faces", UVs: choose one corner of one face and move it by 0.25 in U; add to the change list | Drop the weapon | The picture is pulled on that one face only; the faces beside it are as before | | not run |
| G18 | Open a character's armour `.3DC` whose weights do not all add up to 1 (the editor says how many under "Weights that add up to 1"), select all points, "Make them add up to 1"; add to the change list | Wear the armour, run and attack | No point of the armour is pulled towards the ground or thrown out; the rest moves as before | | not run |
| G19 | Open a character's `.ANI`, "Change this clip", "Retime a part": make frames 10 to 20 take twice as long; add to the change list | Play that clip in the game | That part plays at half speed, the clip before and after it as before, and no bone jumps where they meet | | not run |
| G20 | A monster's model instead of a weapon: link a scene to a monster row as in G13 | Look at that monster | The new shape stands in place of the old one. The studio's own tests ran this on a made-up file only, never in the window | | not run |

## M7.3: tools that change how a mesh is joined, and the modifier stack

As above: a client the game runs unchanged, Save on the client's page after each, then the game. The studio's own
runs used made-up clients and the Episode 6 sample (opened, never saved into); nothing here was seen in a game. What
the studio can show of each is that the file reads back as it was written and that its own view draws it.

| # | Do this in the studio | Then in the game | Expected | Client | Outcome |
|---|---|---|---|---|---|
| G21 | Open a weapon's `.3DO`, "Edit points and faces". Make a loop cut round the blade, bevel one edge of it by a small width, inset one face. "The last edit" says what changed; add to the change list | Drop the weapon; hold it; turn the camera round it | The new edges are where they were made, the picture lies on the faces beside them as before, no face is black or see-through | | not run |
| G22 | On the same weapon select a few points with the lasso, switch "Proportional" on with a radius, and move them by a typed number; add to the change list | Hold the weapon | The shape bends smoothly round the moved points and is lit evenly: no dark crease where the moved part meets the rest | | not run |
| G23 | On a weapon whose picture has a seam (two faces that share an edge and not its picture): slide a point of the seam along it; then, apart, make an edge hard and another soft | Drop the weapon and look at the seam and at both edges | The picture does not tear or smear at the seam; the hard edge shows as an edge, the soft one is lit as one surface | | not run |
| G24 | Open a character's armour `.3DC`. Cut a loop across a sleeve, dissolve one edge, weld two points at their middle; "The last edit" names the weights; add to the change list | Wear the armour; run, attack, sit | The new points move with the sleeve: none stays behind, is pulled to the ground or thrown out | | not run |
| G25 | Open an item whose mesh moves by itself (a vertex-animated `.3DO` with frames, for example a flag or a wing). Subdivide two faces and bevel one edge; add to the change list | Look at it while it moves | The new points move with the faces they were cut from in every frame: no point stands still or jumps | | not run |
| G26 | In a scene: a box with a Mirror, an Array of three and a Bevel modifier, in that order. "What the game gets" shows one mesh. Link it to a one-handed sword's row and Save. Then move the Bevel above the Array, link again, Save | Drop the sword after each Save | The game draws what "What the game gets" showed each time: the two orders look different, as they did in the studio | | not run |
| G27 | In the scene of G26, "Bake" the stack and link again without changing anything else, Save | Drop the sword | Exactly as before the bake | | not run |
| G28 | In a scene: a curve of four points with a radius, and a box with a Boolean "Difference" against a second box; link to an item row, Save | Drop the item and walk round it | The tube and the cut-out box are drawn closed and lit from outside on every side | | not run |
| G29 | In a scene: a cylinder with a Deform "Bend" of 90 degrees, and a plane with a Shrinkwrap onto a sphere; link, Save | Drop the item | The bent cylinder and the wrapped plane look as in the studio's view | | not run |
| G30 | A model with many triangles: add a Decimate modifier at half, link, Save | Look at it up close and from far | Half the triangles, the outline as before; nothing see-through | | not run |

## Code pages (no game needed for C1 to C4)

The studio has never opened a whole real client in a language other than plain Latin. One real file has been
opened: a copy of the `Cash.SData` the report was about, by itself, in the studio's own window run of 2026-12-23
(`docs/ACCEPTANCE.md`, "M7.2"). Everything else was run on files the tests make. These are the first runs on a real
client. Work on a copy of the client.

| # | Do this | Expected | Outcome |
|---|---|---|---|
| C1 | Open the client the report was about and open its `Cash.SData` first, before any other table and without touching a selector | The names read right at once; "More" shows "Automatic:" with the page it found | not run by the owner. The studio's own run on a copy of that file alone, outside its client: the page is found from the file's texts as Simplified Chinese (936), not marked unsure, and the names read as Chinese. Whether they are the right names is the owner's to say, and inside its client the client's page is asked first |
| C2 | On a table that reads right, choose another page in "More", then close the table, close the studio, start it and open the table | The table opens in the page you chose; "Automatic" is one click above the pages and gives the found page back, also after another restart | not run |
| C3 | In a client with several language files, open "Texts of" a table. Under "Code page" choose a page for one language | Only that language's column changes; what you typed in a row is still there; the choice is still there after a restart | not run |
| C4 | Open "Code pages of open tables" with a table whose page is not sure | Under each answer stand a few of the table's own names as that page reads them; the right one is readable | not run |
| C5 | Type a name in a table shown in its right page, Save on the client | In the game the name reads as typed | not run |

## Crash recovery (no game needed, on the real studio)

The studio's tests stop it at every point by cutting its files. These check the same on the real program.

| # | Do this | Expected | Outcome |
|---|---|---|---|
| R1 | Open an item table from a client, change three values, do not save. End `data-studio.exe` in Task Manager. Start the studio, open the same table | The tab says edits were left, with "Bring back". After it: the three values are there, each with its own Undo | not run |
| R2 | As R1, but type into a value and do not press Enter before ending the studio | The tab lists the typed text with "Copy". The table does not hold it | not run |
| R3 | As R1, then choose "Give up…" | The edits are gone for good, and the question is not asked again | not run |
| R4 | Change a value, save, change another, end the studio | Only the second change is offered | not run |
| R5 | Open a row in the record editor (double click), change two values, do not press Apply. End the studio. Start it, open the same table | The tab lists both values as typed text with "Copy". The table does not hold them | not run |
| R6 | With the server's database connected: Quick edit a monster, type a new EXP in "Only on the server", do not open Review. End the studio. Start it, open the same client | A message says the value was kept and is back, with when the database was read. Review changes of the monster table lists it under "Only on the server". The database still holds the old EXP | not run |

## Review changes: the plan, the save and the reading (no game needed)

On a test client, a copy of the server's Data folder and a test database. Never the live ones.

| # | Do this | Expected | Outcome |
|---|---|---|---|
| P1 | Change one item value, open Review changes | It opens at the right of the table. "The plan" names each place, how many values, and what must start again. Nothing is written yet | not run |
| P2 | With the plan shown, change the same value in the database by another tool, then press the save button | Refused: nothing was sent, the table still holds your edit, the client's change list is as it was | not run |
| P3 | Change a value the database holds as a third value (neither the old nor yours) and open Review | The row shows all three values and three actions. The save button is off, with the reason, until you choose | not run |
| P4 | After a save to the client and the database | "Read again after the save" lists each place as holding what was saved. A file named in it lies in the client's work folder under `reviews` | not run |
| P5 | After P4, change the saved value in the database by another tool, then "Read every place again" | The database is listed as not confirmed, naming the row and the value it holds | not run |
| P6 | Link another copy of the server's Data folder while a plan with the server's file is shown, then save | Refused: nothing was written into either folder | not run |
| P7 | Press the head's button to show Review as a window, close it, open it again | It opens as a window; "Show beside the table" puts it back, and that is remembered | not run |
| P8 | Start a save to the database and, while it runs, ask for Review on another table | Review stays on the first table and says it is saving; the answer of the save is shown | not run |

## What must start again after a save

The studio does not start or stop the game or its services. After a save, start these again yourself:

| What you saved | What reads it | Start again |
|---|---|---|
| A table inside the client (`data.sah` / `data.saf`) | the game client | the client |
| A file in the server's Data folder | the game service (`ps_game`) | **not known for each file** whether it is read again without a restart: restart `ps_game` to be sure |
| A value in the database | the database agent (`ps_dbAgent`) and through it `ps_game` | **not known for each table** when it is read again: restart `ps_dbAgent` and `ps_game` to be sure |

"Not known" is the honest state: no test here has shown which service reads which file when. The owner's outcomes
above are what will settle it.
