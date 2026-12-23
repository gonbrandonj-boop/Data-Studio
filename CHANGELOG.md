# Data Studio: changes

What each release shows in the program: the `- ` lines before the first `### ` are the highlights under "Check for
updates"; each `### ` starts a section of the full changelog, the "What's new" tab. A long line may go on in indented
lines, and may start with a `**short name**`.

## 0.1.2

- The 3D map view is part of the studio now: no separate view tool to set up, and it draws monsters, NPCs, portals,
  water and effects
- A map editor for old maps: a Maps page, and one tab per map for the server's .svmap and the client's .wld, with one Save
- Edit maps with handles, terrain brushes, walls, fog, sky, light and sound, the client's own art, stamps and GLB or OBJ
  models, and build dungeons from their pieces
- Every map keeps its history: take back a save, bring back an older version, see its problems and pin notes
- data.spk opens to read, and names nearly all of its files by itself
- Episode 8's newer tables open: sigils, sigil effects, weapon skins and transform models. Sigils and weapon skins are
  item kinds of their own, with their icons
- Save the whole database, or only what changed in it, as a script or as a SQLite file
- An old client's tables show in green and red what your server's database has the same and what not
- Episode 8 monsters: stats, EXP, money and drops from the client's own file, edited in the monster's window, and the
  server's monster script made from them
- A number with a name is one box, and the item list shows each kind of item with its own columns
- Old clients were checked against the official games: fixes for maps, lists and files the game could not read, and
  names that only official files prove
- monsterEx.SData keeps numbers up to 65,535 again, and encrypted clients with a small index save safely
- Encrypted data.sah: tools for a client's owner to write, check and prove a recipe, and a key search about 3 times faster
- A weapon skin's model is chosen in its item's window, and written into DBWeaponSkinData for you
- Edit an item or a monster right in Quick edit, then review the changes and choose which go to the client, the
  database or both

### Quick edit and Review changes

- **Edit in Quick edit:** Ctrl+E, type a name or a number, Enter: the record's values are there to change, without its
  table. A value is checked as it is typed. Alt+Down goes to the next record.
- **Review changes:** every unsaved change of a table beside what the client's file and the server's database hold.
  Tick the changes and where they go; the SQL is shown first. What is not ticked stays in the table, unsaved.
- **The server's own file:** a quest or kill-status change can go into the server's NpcQuest.SData or KillStatus.SData
  in the same save as the client: both files or neither, the server's old file kept.
- **A monster's EXP, gold and drops:** Quick edit shows them from the server's database, where alone they are kept.
  What is typed waits for Review changes and goes in the same save as the monster's other values.
- **No database:** the client is saved without one. The database's values are then said to be not verified.
- **Changed meanwhile:** a save over a value that changed in the database is refused, and nothing is written.
- **Clone in Quick edit:** a copy of the item, skill or monster shown, with the next free number and its own name. No
  other record's number moves, and Undo takes the copy back. Where every id of an item's type has a row already (the
  official clients fill each type with 255), the copy is written over a row of that type that you choose from those
  that look unused; that row keeps its number.
- **A clone is shown before it is made:** Clone now lists every value the copy would have that is not the
  original's, before and after: its number, its name, and for a skill every level's name. Other values can be typed
  for the copy in the same form (its level, its icon, its model…), and the list follows as you type. A value the
  table would refuse is said there, before Create. A name another record has already is told, not refused: the game
  tells records apart by number. The values that say which record it is cannot be typed. A copy written over an
  unused row (an item type with no number left) is shown the same way, with how many of that row's values go.
- **A cloned item can go where the original is:** the form lists the merchants that sell the original, the quests
  that give it and the cash shop products that hold it. Tick one and the form says where the copy goes there: an
  empty slot, or a new one at a merchant with fewer than 100 goods. The copy and every ticked place are one action:
  one Undo takes all of it back, in every table, and if any table refuses its part nothing is changed anywhere. The
  other tables are changed but not saved: Save or Review changes writes them. A set, a quest that asks for the item
  and a quest link are counted and left alone.
- **A transformation's row is drawn:** a row of Episode 8's `DBTransformModelData` shows its six parts in 3D on any
  character, as typed, like a costume's row. The game's own code was read for it (the client of 2026): the parts are
  rows of the lists of whoever is transformed, and a part of 0 is not drawn at all. Where the game does something the
  picture cannot show, the preview says so: with Upper or Feet at 0 the character keeps what it wears.
- **A transformation's weapon is drawn:** a row of `DBTransformWeaponModelData` shows the model a transformed
  character's weapon of that type is drawn with, with a switch between the Alliance of Light's and the Union of
  Fury's, as typed. A row whose type the game never asks for (anything but a weapon's base type or a shield's) says
  so instead.
- **A weapon skin table's own row is drawn:** a row of `DBWeaponSkinData` shows the model each faction sees on a
  weapon of its type, with the same switch, as typed. Where a faction's model is 0 it says that the game keeps the
  weapon's own model there, and a row the game drops (a model past 65535, a skin of 0) is drawn for neither. (A weapon
  skin item's form already drew its skin; this is the table's side.)
- **Profile files and key material:** importing or exporting an episode profile refuses a file or folder that holds
  key material, by its name, and an export refuses a client's own folder.
- **Episode 8's costume table takes the last row of a number:** when two rows of `DBDualLayerClothesData` have the same
  costume number, the game takes the later one (the older `DualLayerClothes.SData` takes the first). The preview, the
  check for missing files and "clone with its own files" now all go by the row the game takes, and the preview says
  which one that is. That table's fifth column is not read by the game either (a character in a costume keeps its own
  face): a number there is said, not drawn.
- **A table file the studio does not know says what it holds:** opening an `.SData` by a name the studio has no
  editor for is still refused, and the refusal now describes the file: its size, whether it is in the game's
  envelope, and what its bytes read as. An Episode 8 table names its own columns, so those and its row count are
  said; an older one is said as a count and equal records when its length fits that, and as of unknown form when it
  does not. Nothing is guessed about what a record holds.
- **A costume table's row is drawn:** a row of `DualLayerClothes.SData` (Episode 8: `DBDualLayerClothesData`) shows
  its six parts together on a character, in the row's own window and with F6 in the grid. Any class, man or woman,
  can be picked, with that character's clips. The picture follows what you type before it is applied. A part row
  past the end of that character's list is said (the game draws nothing there), as is an earlier row with the same
  costume model (the game takes that one), and, in an Episode 8 client, that the game reads the other costume file.
- **A quest is shown as it is played:** the quest form has a **Flow** section under the quest's own lines. It reads
  the quest in five stages: who can take it, where it is offered, what is said while it runs, where it is handed
  in with each reward beside the others, and what comes after. Every text stands where the game shows it and as
  the player reads it: cut at its first `<`, the colour codes not drawn but their stretch marked, and the choices a
  completion text names listed. It follows what you type at once, and writes nothing itself: the pencil beside a
  text puts the cursor in that text's own box under Texts. What does not meet in the table is said where it breaks,
  with the way to mend it: an NPC number no NPC has, an NPC whose list of quests does not hold this one (it will
  not offer or take it), another NPC that lists it too, a reward that opens a quest the table has not, a choice of
  rewards that does not match the choices the text names. A quest's name opens that quest. Official files hold
  quests that are switched off by requiring a quest number past the table (9999) and hundreds of empty rows: the
  flow calls them that, not broken.
- **A cloned costume can get files of its own:** "Give the copy files of its own" in the clone form now works for
  costumes too. A costume is a record of the costume table (`DualLayerClothes.SData`) that names a row in the list
  of every part of every body that wears it. The copy gets a record of its own under a costume number no record
  has, and for each part the original covers one new row number, the same on every body, that names copies of that
  body's model and texture files under their own names with the ending you type. The form says before Create which
  number the copy gets, how many lists get a row, how many files are copied and how many costume numbers are left
  after it: an item's Model counts to 255, so a client has only so many. A costume is drawn from dozens of lists,
  so none is opened as a table: the costume table and the lists are changed in the client's change list, beside the
  new files, and one Undo takes the copy, the record, every row and every file back. A list or the costume table
  that is open in a tab is refused, with its name: save and close it first. A number that a costume item already
  names is not handed out, though no record has it. The costume table and the lists name each other's rows, so
  Undo and Redo move them together or not at all: when one of them was changed again since, the step is refused
  and says which file; when a saved table names the files, Undo leaves them all in the list and Redo finds them
  there; when they were taken out in the change list itself, Undo takes the row back alone.
- **A cloned item can get an icon of its own:** the clone form shows the original's icon and a free icon of the same
  sheet, one that no item draws (an empty one where there is one). Tick "Its own icon" and the copy's Icon value
  points to that icon, which gets a copy of the original's picture; "Replace picture…" in the icon picker then gives
  the copy its own picture without touching the original. The sheet's change waits in the client's change list, and
  one Undo takes the copy, its icon and its files back together. If the sheet was changed again since, Undo leaves
  that newer picture as it is and says so.
- **A cloned armour piece can get files of its own:** the clone form's "Give the copy files of its own" now works
  for helmets, upper and lower armour, gloves and boots as it does for weapons and shields. An armour is drawn from
  a list per body that wears it, so the copy gets one new model number that is the same in every one of those lists
  (a shorter list is filled up to it with empty rows, as the game's own lists have them), and each body's model and
  texture file is copied under its own name with the ending you type (plate.dds becomes plate_2.dds). The form says
  which lists get the model, which files are copied, and which bodies draw nothing of the item. An Episode 8
  texture's colour mask is copied with it. It is one action: one Undo takes the row, every list's rows and the new
  files back. A costume, which is drawn from its own table, has its own entry above.
- **Create new looks at the row before it makes it, and makes random boxes:** "Create new Item / Skill / Monster"
  now shows, before Create, what the studio finds of the row it would make: a problem by the table's own rules, an
  id it names that no row of another table has, and a file its model draws that this client does not have. That is
  where a kept template from another client shows what this client lacks. What is found never stops Create, and
  what could not be looked at is said. Nothing is changed by looking. A new kind, "Random boxes", lists the item
  types that hold a box, copies only boxes, and asks for the box's contents (the number of the server's list); with
  no box to copy, an empty item is made a random box. A box made from nothing or from a kept template must be given
  its contents; only a copy of another box may keep that box's. The values typed go in with the row as one undo step.
- **A cloned weapon or shield can get files of its own:** in the clone form, tick "Its own texture file" or "Its
  own model file" and name the file (a free name is suggested). The copy then gets a new model in the type's model
  list (`Item\NN.ITM`) that names the new file, and a copy of the original's file under that name goes into the
  client's change list. The form says all of it before Create, and it is part of the same single Undo as the copy:
  the row, the list's new model and the new files go together. Once a table was saved with the copy in it, Undo
  leaves the new files in the change list, because the saved table names them; they can be taken out there. The
  game finds the new model once the item table, the model list and then the client are saved, and the message
  after Create says so. Unticked, the copy shares the original's files. A
  new file waits in the change list, so the 3D view draws it only once the client is saved, and says so. A weapon skin, which has its own table, is not copied
  this way yet; armour, costumes and an icon of its own have their entries above.
- **Edit an item model in the studio:** a `.3DO` file of an old client can be moved, turned and have its UVs
  flipped, scaled or moved without any other program. Open the file itself, or a weapon or item row's model (F6):
  both show the same boxes, and both edit the same model, so a step made in one is drawn in the other. What you
  type is drawn on the model at once as a preview; "Make it a step" keeps it. Steps are undone and made again
  (Ctrl+Z, Ctrl+Y), every one back to the file as it was, byte for byte. "Add to change list" puts the model into
  the client's change list as one replacement of the file, which Save then writes; "Save as…" writes a new file and
  leaves the client alone. A preview is never saved. If something else replaces the file in the change list while
  you have steps, they are not put over it: the studio says so, and Save as still gives them. Closing a tab that
  would lose steps or a typed edit asks first (not when another tab still shows the model and keeps them), and so
  does opening a project from Home, which closes the tabs of files opened from a client. Only item meshes for now: one part, whose vertices and triangles
  keep their places; a character mesh, bones, materials and clips are not edited here yet.
- **Replace a model from an FBX file:** "Replace from a model file…" (it was "Replace from GLB…") on a model row, a
  mesh or a clip of an old client takes an `.fbx` too, binary or text. It is read by the ufbx library (MIT, compiled into the exe), turned to the
  game's axes and to metres, and then held to every check a `.glb` is: meshes of any polygons, the first UV set,
  skins (the four heaviest bones a vertex), every animation sampled at 30 frames a second, and a material's picture
  from inside the file or from the file of that name beside it. What the file is, and what was passed over, is said
  before anything changes. Proven on FBX files written by hand in the tests; no file from Blender or 3ds Max was at
  hand to try.
- **Replace a model from a glTF or an OBJ file:** the same action takes a `.gltf` with its `.bin` buffers and
  pictures beside it (or kept in it as `data:` URIs), and an `.obj` with its `.mtl` and pictures: several materials
  become one mesh on one packed picture, as the old client's item files need. An `.obj` holds no bones and no
  movement, which is said. Only files in the model file's own folder, or below it, are ever opened.
- **Export a model as glTF, FBX or OBJ:** "Export as a model file…" (it was "Export GLB…") asks which of four kinds
  to write: the one-file `.glb`; a `.gltf` with its `.bin` and pictures beside it; a text `.fbx` (version 7.4, in
  metres, Y up, 30 frames a second) with its pictures; or an `.obj` with its `.mtl` and pictures. Each choice says
  before any file is written what that kind cannot hold: an `.obj` has no bones and no clips; an `.fbx` does not keep
  a clip's start pose nor the game's own order of a triangle's corners, and vertices no triangle uses do not come
  back from it. The files are written together as new files,
  or none is. Each kind is read back by "Replace from a model file…". The `.fbx` was tried on every creature of four
  clients (5,023): written, read back and played beside the `.glb`, at most 0.006 of a unit apart. Blender opens
  binary FBX only, so a text `.fbx` is for 3ds Max, Maya and converters; none of these programs was at hand to try.
- An `.fbx` of several takes is read right where one take moves a bone and another leaves it alone, and a take that
  starts later than the file's first frame is cut to its own time.
- **Where an item is used:** Quick edit lists the places of the client's own tables that name the item shown: the
  merchants that sell it with their slots, quests, cash shop products, sets. From there a merchant's slot is emptied
  ("Take out"), the item is put into a merchant found by name (its first empty slot, or a new one), and an NPC or a
  quest is shown in Quick edit. Each change is one undo step of the NPCs' table and waits for its Review changes.
- **An item into and out of quests and the cash shop:** the same list takes an item out of a quest's reward, out of
  the items a quest hands out at its start, and out of a cash shop product; and "Put it into" finds a quest or a
  product by name and writes the item with a count (1 to 255) into the first empty place: of the reward chosen, or
  of the product. An item is never put twice, a full reward or product is refused, and only that one place is
  written. An item a quest asks for, or is started with, is changed in the quest itself, and the list says why.
- **Review changes adds a record's row to the database:** a record changed in a client table that the server's
  database has no row for (a new item, monster, skill or item mall product, or an item copied over an unused row) is
  listed under "Not in ... yet". Ticked, its row is added in the same save, as one more statement shown first and
  read back after; the undo script kept beside the save removes it again. The columns the client's file has no value
  for are taken from the row named as its model (offered: the row it was copied from), or left to the database. Off
  until ticked. Rows are never removed from the database.
- **What a client's tables say of its episode:** a client's index tells Episode 8 from Episodes 4, 5 and 6 and no
  more. Its Properties now reads each table's own form (the bytes a row, the levels a skill, whether the file is
  sealed) and says which episodes every table fits, with each table's evidence under it. An episode is named only
  when the tables name one; tables of several episodes are said to be so, and none is chosen.
- **Episode profiles:** a client's Properties has "Episode profile", with "Choose…". A profile says which form each
  table of a client is expected in: Episode 4, 5, 6 and 8 are built in, each made of the forms the studio itself
  reads and writes, and a form not yet proven on a real file says so. Give a client one and the studio lists the
  tables that are in another form, each with the form it is in and the forms expected. It changes how nothing is
  read or saved, and nothing is written into the client's folder; "None" takes it away again. A server that mixes
  episodes gets a profile of its own: a small JSON or TOML file that stands on a built-in profile (or on another
  of yours) and names the one form of the tables that differ. "Add a profile file…" shows what the file would add
  or change before anything is written, and refuses it whole when it does not resolve: an unknown key, table or
  form, a profile standing on itself or on one that is not there, a file for a later version. "Save as JSON…" and
  "Save as TOML…" write a profile out, "Take out…" removes it. A file put right by hand in the studio's profiles
  folder shows the next time the window opens; files that do not read are listed with the reason, and the others
  still work. A profile holds no key, no path and nothing that runs. A client kept as a project whose episode was
  already set reads as that episode's profile until one is chosen here.
- **The guild house opens as a table with a form:** `Npc\GuildHouse.SData` was shown as its 648 bytes. It opens now
  as three lists: its prices (the house's and the service's), its 36 service levels (NPC type, group, level, name,
  icon, upgrade and service price, lowest rank and three rates) and its 24 NPCs, each row with a form. The lists
  keep their count and order, as the file reads them by place; a changed number changes its own bytes and no other.
  The fields and their names are those of the public Parsec library, which reads this file; the game's own reader
  was not read for them, and every form says so. A file shorter than 648 bytes, of which the game keeps its own
  values past the end, stays as its bytes; bytes after the 648 are kept as they are.
- **Scale only the monsters of one map:** "Scale several columns" on a client's monsters has a new choice, "Only the
  monsters of map". It lists every map of the client and of its linked server with how many different monsters its
  file holds (the server's own map when a server folder is linked and holds it, else the client's), read as last
  saved. Choosing one narrows the selected rows to that map's monsters before the level range, in the preview, in
  the change and in the server's values below; the line under it says how many of the map's monsters are among the
  selected rows. A map whose file does not read is listed with the reason and cannot be chosen; a map the server's
  folder lists is read from there or said to be unread, and the client's copy never stands in for it. Which row is
  which monster comes from the connected database when there is one; without one the table must begin as the
  game's own lists do, with a row of level 0 and no HP (its monster 0; rows then count from 0, as the game reads
  them), or the rows are not narrowed and the dialog says why. A recipe keeps the columns, the percent and the range; the map is chosen each time.
- **Kept row templates have a version and limits:** templates for "Create new" are kept with a version number now,
  at most 200 of them, a name of at most 80 letters. The list an earlier version kept is read as before and gets
  its version at the next change; one kept by a later version is left as it is and said, never written over. More
  than 200 kept earlier all stay and can be deleted; Undo of a delete always gives the template back, and a
  template chosen before another was deleted or given back stays chosen.
- **A new monster's attack skills are named among what a table does not keep:** saving Episode 8's monsters from a
  table without the server's numbers said that new rows have 0 for HP, AI, the obelisk mark and the quest item, and
  left out the three attack skills, which are 0 there too. The save counts all seven now, and one test holds every
  list of these numbers together (`docs/FORMAT_MATRIX.md`, "The server's numbers in a client's files").
- **A set builder, a storefront and a blessing ladder:** three tables open in an editor of their own (double-click a
  row). A **set** shows its 13 pieces slot by slot with their icons, names and levels beside the items of the same
  client: double-click or drag an item in. A piece after an empty place is marked as not read (the game stops at the
  first empty place) with a button that moves the pieces up; the same item twice is said. Its bonuses are one place
  for each count of pieces worn; a bonus that can never be reached, one switched off with text still in it, and a
  "0" the game reads as no bonus are said beside it, and typing a text switches its place on so it is saved. A bonus
  written as numbers with commas (a server's own form) gets a box for each number and a table of what each count
  comes to, its place alone and added up; the studio has no proof of which a server gives or what each number is,
  and says so. A **mall product** shows as a card (icon, name, price, tab, text, the items it gives with icons and
  counts); its items are edited the same way with their counts; its code is checked against every other product
  (the same code, or one that differs only in capitals) and so is its goods id, again after every change of the
  table, with a button for a free goods id. The file has no discount or duration, and the card says so. A faction's
  **blessing levels** show as a ladder over the table of all their values: the blessing each level needs, the step
  from the level before, what the level adds, and what is out of order (a level that needs less than the one
  before, a bonus that goes down, a slot that is not its place). A piece or a product item whose number is above
  255 is shown as the item the game reads (the low byte) and says so.
- **Episode 8's sigils, sigil effects, weapon skins and transformed weapons, and the priests' texts, as forms:** each
  value under its name, with the choices the game's own loader takes. A sigil effect names the values its kind
  reads (a stat and a value, a trigger, skill, chance and cooldown, hits and seconds), keeps the others reachable,
  and says itself in one line under its name.
- **The SData tool takes Episode 8's large tables:** Encrypt and Decrypt refused any file over 32 MiB with the
  words "no SData is larger". Episode 8's own tables have no such limit in the game, so the tool now takes them up
  to 256 MiB, and says that this limit is the studio's own memory limit, not the game's. A legacy table is still
  refused past 16 MiB, in both directions, in words that name the game's reader as the one that refuses it.
- **Check tables, and one Problems list for a client:** "Check tables…" in a client's menu looks in every table the
  game reads for what the game would refuse (an error) and for what it would read in another way than the table
  looks (a warning: a number two rows have, a row it can never find), an open table with its unsaved changes. The
  drawer's Problems tab now holds this check, Check links and Check files for the client in front: each is run
  from there, says what it found, and beside a table lists the lines that are in that table. A click on a line
  opens its row on the field the problem is in, as a click on one of the table's own problems now does.
- **Find and replace in a table:** Ctrl+H opens Batch edit on "Find and replace in the text", in the text column the
  cursor is in (else the list's first), looking for the filter's word: for the selected rows when more than one is
  selected, else for every row the list shows. "Case as typed" can be switched off, so that "wolf" also finds "Wolf"
  and "WOLF"; what is put in is always as typed. What would change is shown first, and it is one undo step.
- **Scale several columns:** in Batch edit, tick number columns and type a percent. A level range narrows the rows, the
  values that would change are shown by column first, and a scale can be kept by name as a recipe. One undo step, or
  nothing when one value does not fit its column.
- **Scale EXP, gold and drop rates:** on a client's monsters, the same dialog scales what only the server's database
  holds, for the same rows, percent and rounding. The values are read from the database and shown before and after,
  then wait in Review changes, which sends them with its guarded statements. At most 300 monsters at once.

### The 3D map view

- **Built in:** the studio draws an old client's maps itself, with Direct3D 11. The separate view tool, its setting and
  its folder are gone.
- **Game and Studio pictures:** Game, the map as players see it, comes first; Studio shows the ground with each slot's
  texture, buildings, shapes, trees, grass, objects, dungeons and water. What is missing is listed.
- **Monsters and NPCs** are drawn with their own models from the client's tables. One without a model is a small box.
- **Portals, water and effects:** a portal's swirl is the client's own effect, water moves, and each effect of the map
  plays. Time, season and snow each change the picture, and grass thins out with distance.
- **Maps under data\:** a client that holds its maps as data\world\<n>.wld is drawn too.
- **A map opened** the moment after the view stopped starts a new one, instead of saying that the view tool stopped.

### The map editor

- **Maps page:** every map of the client and its linked server, one row each with its name, its .wld and its .svmap.
  Search by number or name, and open a map's editor.
- **One tab, both halves:** a map's tab holds the server's .svmap and the client's .wld. The linked server's map opens
  first; without server data the client's own does. One Save writes both, and Save all reaches a map tab not shown.
- **Studio, Game and Client map views,** with a switch and a count for portals, placements, effects, sounds and NPCs,
  and a card for the chosen place. A portal or NPC moved on one side offers to move its pair on the other.
- **Tools:** select, move, turn and size with handles; Ctrl+click and box selection; copy, paste, duplicate and delete
  on both halves. Ctrl moves on whole steps and turns by 15 degrees; End puts a place on the ground.
- **New rows:** portals and NPCs, monster and respawn areas, guard points, ladders (with their server row), sound zones of
  1 to 4 sounds, and named boxes.
- **Terrain:** raise, lower, smooth, flatten and ramp brushes, slot painting, roads and rivers as layers, and scatter by
  rule that keeps what you placed by hand. Places follow the ground.
- **Walls:** the walk map and players' walls drawn and painted; whether a place can be reached, what can be seen, and
  pockets that are cut off.
- **Atmosphere and sound:** fog, sky, the hours and their light; zone music and sounds, heard in place as you fly.
- **Place panel:** the client's art by kind, with search and pictures, dragged onto the ground; effects, music zones and
  sounds can be added.
- **Stamps:** keep a group of both halves as a stamp, and place linked copies that keep their own changes.
- **Models:** import a GLB, or an OBJ with its .mtl and picture, checked against the old game's limits.
- **Paste into another map:** what is copied on one map pastes into another at the pointer, each row checked first.
- **Dungeon builder:** move, turn, copy and delete a dungeon's pieces on a grid, or bring them from another dungeon,
  with undo. Every .DG it writes is read back first.
- **Proof:** heat maps, a load overlay, what changed between versions, camera spots, and a map is marked unwalked after
  an edit until it is walked.
- **History:** every Save keeps a copy of each half that changed. Take back the last save, bring back halves of an older
  copy, list the map's problems with a click to the row, and pin notes. Unsaved client edits are never overwritten.
- **Proposals:** every map action is a named command. Another tool, such as Claude, can write a proposal; it is checked,
  drawn on the map as pending, and applied only when you approve it, one undo step each.
- **One Undo** takes back an edit of both halves, and an edit of both halves goes in whole or not at all.

### Clients and tables

- **Compare an item with another client's:** with two or more clients open, Compare items has "Same item in another
  client…". It lays the item of the same type and ID from the other client beside yours, value by value, named with
  its client. The other client is only read: its item table is opened for the comparison and closed with it.
- **Take a value while comparing:** in an item table you can edit, each value that differs has a small button that
  gives it to the first item: one change of the table, checked like a typed one and taken back with Undo. A value
  that says which item it is, or that the first item's table cannot hold, is refused with the reason. Nothing else
  of the item, and nothing of the other items, is written.
- **Compare monsters, skills and any other rows:** the window that laid items beside each other now opens for every
  list of records. Select two to seven rows and choose "Compare monsters…" ("Compare skills…", "Compare rows…") in
  the row menu: one column a row, one line a value, what differs marked, numbers with how far they are from the
  first. A skill is compared level by level, with the level chosen at the top. "Add…" finds more rows by the table's
  own filter. "Same monster in another client…" lays the monster of the same ID from another open client beside it.
  "As the database has it" lays the first row beside its row in the old server's database, for the tables that have
  one there (items, monsters, skills, products): only the values the database keeps, and a value it lacks is not
  counted as a difference. A value that differs can be given to the first row, also from the database's column, as
  one change that Undo takes back; the database and the other client are never written. Rows other than items are
  held by their place: where a place may hold another row after rows were added or removed, its column is taken out
  and said. (An older version of a table was already compared with "More", "Compare with a file…", which also lists
  the rows only one file has, each with "Add this row" or "Remove this row".)
- **Every field of a record, before a change of format:** the question a format asks before it drops values, and
  "Save in another format", now also have "Every field of a record": one line a field, saying whether it is copied
  where it is, moved to another place of the record, written into a column of Episode 8's files, filled in, cut short
  or has no place in the new format, and how many rows lose a value there ("111 items of 23,685 lose the value", or
  "No item has a value there"). Its counts are those of the "Not kept" list, so the two always agree. For items and
  skills, between every format the studio writes; the other tables keep their two lists.
- **Give several values at once, after a look at them:** in the comparison, each column but the first has "Give …
  several values of …": every value that column holds differently is listed with what the first row holds now and
  what it would hold, each with a tick box. "All but the faction" unticks who may use it, for the same thing of the
  other faction. The ticked values are written as one change, and one Undo takes them all back. A value that cannot
  be given (it says which row it is, the table locks it, the number does not fit) is listed with the reason.
- **Save a changed copy of a data.spk:** a `data.spk` is still never changed in place, but its view now has
  "Save a changed copy…". Extract its files, change them in the folder, and choose that folder: the studio
  compares the folder with the `data.spk`, shows which files differ, and writes a new `data.spk` elsewhere that
  holds your changed files and every other file exactly as it was. The copy is read back before it gets its name.
  Files that the folder lacks stay; files the `data.spk` does not have go in only when you tick the box. A changed
  file that packs above 256 KiB is kept in one piece (the game's own packer cuts it in pieces, and how the game
  unlocks a piece is not known), only when you agree. **A copy saved by the studio has not been tried in the game
  yet**: the dialog and the result say so. What a real `data.spk` holds is written down in
  `docs/FORMAT_MATRIX.md`.
- **Translations of an Episode 8 table:** on a client's Tables page, each table with text files has a Translations
  button. It compares the table's languages with the one you choose: how many records a language has no row for,
  where a text is empty that the other language has, and how many rows still hold the other language's texts
  (most likely never translated). A count opens its records with both languages' texts, which copy as a sheet for
  a translator, and "Open in German" opens the table in that language to fill them in. It counts what is in the
  change list too, and only reads.
- **Records as JSON:** a table's row menu has "Copy records as JSON" beside "Copy records": the same rows as a
  list of objects named by the column keys, for scripts and other tools. Pasting such JSON over rows, or as new
  rows with Ctrl+Shift+V, goes through the same checks as the tab-separated records: a name the list does not
  have, a record that lacks a name the first one has, a name written twice or a value that is not text, a number,
  true or false is refused with its record's number, and nothing is changed.
- **Change one icon's picture:** the icon picker of an item now has "Replace picture…" and "Save as PNG…" for the
  icon the keys are on. A picture file (PNG, DDS, TGA, BMP or JPG) is made the icon's size and put in its place in
  the sheet; the sheet's other icons stay exactly as they were, and its file keeps its kind and length. The picker
  says which other rows show the same icon, since the new picture is theirs too. The change waits in the client's
  change list like any other.
- **Episode 4 icons are whole:** its icon sheets are half as high as later episodes', and the studio drew the upper
  half of each icon stretched. A sheet's icons are now counted from the sheet itself, and an icon number past the
  sheet's end shows as empty instead of repeating the sheet.
- **KTX2 textures and GIFs open in the picture viewer,** from a file on your disk or inside a client: a KTX2 shows
  its format, colour space and levels, a GIF how many frames and colours it has (its first frame is shown). Both are
  to look at and to save as another kind; neither is ever written back, so an animation cannot lose its frames.
- **Easier to see, to press and to use by keyboard:** the edges of boxes you type into, of drop-downs and of switches
  that are off are stronger in both themes, a drop-down shows a full ring when the keyboard is on it, and the light
  theme's gold line (the ring and the active cell) is a little deeper. Small buttons are bigger: the Columns panel's
  pin and arrows, a tab's close button, the status line's buttons. In a small window the Columns panel no longer
  hides "Fit all" and "Restore default" under the table's lower edge. What was checked, and what was not, is in
  `docs/ACCESSIBILITY.md`.
- **Faster Find and row filter:** what you type into Find (Ctrl+K) or a table's filter box is searched 40 ms after
  the key, where it waited 150 and 200 ms. In the release build, on a table of 65,535 rows and a client of 150,002
  files, the right rows were painted 57 to 62 ms after the key (184 to 234 ms before). The measurements, with the
  PC, the test data and what was not measured, are in `docs/PERFORMANCE.md`.
- **Text files:** `.json` and `.sql` files of a client open in the text editor now, and Lua, SQL, shader (`.fx`) and
  JSON files are coloured as what they are. A script is only shown, never run. JSON or XML that does not parse gets
  a note in the toolbar with the line it stops at; the file is still saved as you typed it. A new Changes switch
  shows what you typed against the file as it was read, the old lines above the new, each with Put back.
- **Trim and level a sound:** a sound opened from a client has a Trim and level panel under its waveform. Type the
  seconds to keep from and to, and tick "Bring the loudest sample to" a level in dB; Build makes a replacement to
  listen to, in the sound's own encoding, channels and rate, every other chunk of its file kept. It works on a sound
  you replaced from a WAV file too, and always on that sound before any trim, so the same numbers give the same sound.
  The panel says how long the sound is, how loud its loudest sample is, whether it was cut off at full scale when it
  was made, how large the jump from its end back to its start is (a click when the game repeats it), and whether it
  holds a sound editor's cue points or loops (the game reads neither; they are kept). The sound in the client is not
  changed until you save, and Take away or Discard drops the result.
- **data.spk** opens from Open archive, to read only. Its keys are built in, and it names all but 59 of its files by
  itself; names from clients you opened before come first.
- **Episode 8's newer tables:** DBSigilData, DBSigilEffectData and DBWeaponSkinData open and save back byte for byte,
  with notes, keys and the game's own checks. The transform tables keep the last row of an id, as the game reads them.
- **Sigils and weapon skins** are kinds of items with their own tabs, shown where a table holds them, and their icons. A
  weapon skin draws its model; a sigil says why the game draws none.
- **A weapon skin's Model** picks from its weapon type's models, one list for each faction that can use it. The choice is
  drawn at once and written into the skin's DBWeaponSkinData row, which is added when it is missing.
- **DBItemData** shows a weapon skin's skin, and a table whose checksum does not match its body opens when its own counts
  end it, as the newer client checks none.
- **A client opens on its Tables page,** and the Inspector shows the file of a table you point at. Notes, files left out
  and unsaved file changes are told there too.
- **A number with a name is one box,** "0 - None": type a number or part of its name, or open the list. Any number can be
  typed, and words you typed are never dropped or guessed.
- **The item list opens "By kind":** weapons, armor, lapis and the others show only their own columns, named for what
  they mean there. "All" shows every column.
- **The names of an item's extra values** say what they do: hammers, town teleport scrolls, random boxes, lapisia
  success, a quest item's drop chance.
- **A monster's drop grades** list their items from the client's own item table when no database is connected.
- **The server's numbers** inside an old client's Monster.SData and Skill.SData are columns and fields: a monster's HP,
  AI, attack skills and quest item; a skill's damage, damage over time, heal, defence and HP limit.
- **Episode 8 tables open faster:** the list of a client's tables in about half the time, its quests in under half.

### Encrypted data.sah

- **The Keys dialog** has a recipe editor that checks a recipe as you type, and a step inspector that shows what each
  layer makes and why the one that fails fails, with hints you can apply.
- **Key profiles** keep where a client's key files are, never the keys themselves.
- **"This opened right…"** writes a fingerprint of a client you know opened right; "Check against a fingerprint…"
  tells whether another copy is the same.
- **The console tool sah-recipe** can inspect, convert, export, import, confirm, label and keep profiles, with --json.
- **Export** names every key or pattern a recipe would carry, however short, before it writes it.
- **The search for a client's recipe** is about 3 times faster, and can use more threads.

### Your server's database

- **Save the whole database,** or only what changed in it, for SQL Server, PostgreSQL and SQLite: one file, or one per
  table; a script to run, or a SQLite file. "Only what changed" goes by a file saved before or by another connection.
- **A script of changes** is one transaction, names its database and refuses the server's own. The save can be
  cancelled, and names what it could not carry.
- **SQLite files** opened to look at stay read only. One whose last write was cut off is repaired as it opens; one whose
  journal names another file is refused, as SQLite could delete that file.
- **Green and red:** with a database open, every value of an old client's items, item mall, monsters and skills that the
  database has the same is green; one that differs is red and shows the database's value. "Use it" takes it over.
- **A monster's window** always shows its stats, EXP, money, drops, attacks and resistances, from the database or a
  monsterEx.SData. A monster is matched by its name and values, or not at all, and you are told why.
- **Episode 8 monsters:** with nothing connected, the window shows and edits every value of the client's own
  DBMonsterData.SData, saved with the client, with undo.
- **The server's monster script** (monster.sql) is made from DBMonsterData.SData for Mobs and MobItems. It changes both
  tables whole or not at all, and only in the database it names.

### Names

- **Names on old clients** are proven from official files: the clients of Episodes 4, 5, 6 and 8, the 2011 server and
  the official texts. What none of them proves says "unconfirmed".
- **Skills:** effects 63, 97 and 126 and target 1 had wrong names. Effects 87, 94, 95, 201 and 1062 and target 10 are
  named, and the kind of damage, and of damage over time, is chosen by name.
- **Items:** a special number is named by the kind of item, as 212, 214 and 220 mean another thing on a lapis than on a
  pet or a mount. Trade 1 is "account bound" and trade 2 "character bound".
- **Monsters:** AI has names where they are proven; AI 6 to 9 act as 0 on old clients.
- **Old clients' hints:** cooldowns 7 to 9, drop rates (places 1 to 6 count in 100, 7 to 9 in 1,000,000), the Etain coin
  merchants, Episode 8's quest kinds 7 to 9 and item groups, lapis that fit wings, and a pet's critical damage.

### Old clients against the official games

- **Maps, Episodes 4 to 6:** the spawn value "Word 1" was a count, and changing it broke the map. It is no value now,
  and a map broken that way opens to be looked at, with a note.
- **A map whose model is missing** is not loaded by the game: such a model gives a warning, and Check client names the
  map. Check client also names zone texts over 256 bytes and, on Episode 8, a fifth sound in a zone.
- **Portals** show the faction, levels and map the game reads, and "Radius" is the portal's turn.
- **TacticsZone.zon:** a zone text over 256 bytes is refused.
- **Lists of goods and quests** longer than the game's 100 places are refused at the save.
- **Episode 8:** renaming a character texture renames its colour mask (name_M.dds) with it. With ANIMATIONS=1 in
  CONFIG.INI the bodies' clips come from ANI6, as in the game.
- **Episode 8 item mall and kill blessings** name what the game does not show, and a new product gets a free goods id.
- **Episode 8 files** whose paths give the game the same number are named by Check client, a build and the import.
- **A plain NpcQuest.SData** imported into a client gets its encryption, as the game reads it.

### Fixes

- monsterEx.SData: exp, money, SP, MP and attack 3 hold numbers up to 65,535 again. 0.1.1 lowered everything above
  32,767. Only "Everything, exactly shStudio's file" writes them below 0, as shStudio does, and it warns.
- An encrypted data.sah with a small index could open by its first piece only, and a save that changed its length broke
  the file; a larger one was refused. Its end is now found and proven before anything is opened.
- A monster script could keep part of its work when another part failed, or run in the wrong database when its USE
  failed. It now takes everything back unless every part ran.
- A saved view that hides columns showed a column again for good when the list was sorted by it.
- While a list inside a record is being changed, its text waits with "Wait for the last change to finish".
- A table larger than 32 MiB, or with bytes after its last row, says that the studio, not the game, does not open it.
- A map that places one model thousands of times no longer freezes the page.
- The game view's Time setting changes the light at every hour, and its slider can always be moved.

### Good to know

- data.spk opens to read only; changes to it are refused.
- The map editor and the dungeon builder are new: keep a copy of your client and server files before you use them.
- Moving things works in the server map's 3D view, not in the Client map view.
- A moved dungeon piece leaves its old collision behind, and a piece brought from another dungeon has no lightmap.
  Unsaved dungeon edits are lost when you close the map's tab.
- Only the last named box can be taken out, and a ladder cannot be moved on its own.
- An OBJ whose parts use different pictures is refused, and paste into another map does not check its textures.
- The water height, the grass's fade distance and the look of snow are close to the game, not read from it.
- The Episode 8 monster script was tried on SQL Server only, and writes drop rates as the file has them.

## 0.1.1

- A new look: new logo, clearer screens in dark and light, and a start page with your recent projects and clients
- Save all, a list of every change since the last save, and one Undo for an action over several tables and files
- Batch edit shows what it will change first, and works over several open tables
- Compare items, tables and whole clients
- Export models as GLB and put a GLB back, play and edit effects, and change the format of clips, effects and meshes
- Drop grades: see and edit what is in each grade, and which monsters drop it
- monsterEx.SData opens, can be edited, and can be made from your server's database
- Check links and Check files find missing ids, models and textures
- Drag files out of a client straight to your desktop
- Many fixes, among them NPC numbers after a delete, names in old clients' tables, and saving
- "Full changelog" in Check for updates now shows everything that changed, in its own tab

### The new look

- **New logo:** a layered S in silver and gold, in the window, the program's icon, the start page and About.
- **Every screen and window** has the new look, in dark and in light: quieter surfaces, clearer lists, and gold only for
  what is chosen or comes next.
- **Start page:** start actions, recent projects and recent clients each have their place. Recent entries can be
  filtered, and you can drop files on it.
- **The window opens where you left it,** with its size. If that screen is gone, it opens on the main one.
- **Keyboard:** the tabs at the top and a client's file list work from the keyboard (arrows, Home, End, Enter, Delete to
  close a tab, Shift for a range, Ctrl+A).
- **File list:** go back and forward between folders, and hide the folder pane.
- **Inspector:** an overview of the open archive with files, folders, size and file types, and copy buttons for
  paths and checksums. The raw bytes have their own tab.
- **Find a value** in a record's window, and jump to a group of values.
- **Sounds** have a seek bar, and comparing two pictures has a handle to drag.
- **Text editor:** choose its font and size in Project settings.

### Saving, undo and backups

- **Save all** (Ctrl+Shift+S) saves every open document with unsaved work. One that has to ask you something is skipped and
  listed, with a "Go to it".
- **Changes since the last save** (More menu, or the Unsaved badge) lists every changed field with its old and new value.
  Jump to one, put one back, or take all of them back at once.
- **Backups** (More menu) lists the earlier copies of the open file and puts one back. The present file is kept first.
- **One Undo for a whole action** over several tables and files. The button names the action. If something of it has
  changed since, nothing is undone and you are told why.
- **Closing the studio** waits for a running save before it asks.

### Tables

- **Batch edit** shows how many values it will change and the first 20, old and new, before you apply.
- **Batch edit over several open tables** of the same kind, each with its own preview.
- **Find and replace** for text columns, in Batch edit.
- **Import adds new rows,** once you tick it. Changed and added rows are counted first, and one undo takes it all back.
- **Compare with a file** (More menu) shows what differs from another file of the same table. Take over single values, or
  add and remove rows.
- **Row templates:** keep an item, a skill or a monster as a named template and start new ones from it.
- **Move a column** by dragging its header.
- **Filters take "or":** write `Level=60 || Level=70`.
- **New rows take the next free number by themselves.** The number is shown first, and where it can be chosen you can type
  your own.
- **Code pages of open tables** (More menu) suggests the code page that fits each table's texts, and changes several at
  once.
- **Valid only** hides empty rows of monsters, NPC skills, sets and costumes.
- **Saved views** remember whether they were a grid or tiles.
- **Duplicate product codes** that differ only in capitals give a warning.

### Items

- **Compare items:** up to 6 items beside each other, from the item table or a merchant's goods.
- **Your own categories:** group whole item types or single items, with a name, a color and an icon. They stand beside the
  built-in ones, and you can drag them into your order.
- **Your own names for item types,** with a note, shown in lists, filters, search and Create new. Names and categories can be
  exported and imported. They stay in the studio: no game file changes.
- **Enchant material names:** add the material's name to the end of item descriptions, for one item or many at once.
- **Find a free type:** when an item type is full, Create new offers the next one of the same kind that has room.
- **Consumables** that cast a skill show the skill's name and level.
- The item tab "Materials" is now called "Quest items", as in the game.

### Skills

- **All levels beside each other:** one row per value and one column per level. Cells can be pasted from a spreadsheet.
- **A skill's weapons** are simple tick boxes.
- **NPC skills** have tabs and a class filter.
- **Damage and heal** of a skill level can be read and changed in your server's database. You see the statement before it is
  sent.

### Monsters and drops

- **Drop grades** (beside the kind tabs of the item table): every grade as a bag of item icons. Put items in, take them out,
  empty a grade or start a new one. No database is needed.
- **Your own name, color, note and tier** for a drop grade. They stay in the studio.
- **Who drops it:** which monsters drop a grade, at which drop place and rate. This needs a connected database.
- **monsterEx.SData,** the server's monsters with their drops, opens as a table and a form, in both record sizes, and can be
  changed from one size to the other.
- **Make monsterEx.SData from your server's database.** Numbers the file has no room for are listed, and you choose whether
  to go on with the largest number that fits.
- **Compare monsterEx.SData** with the client or the database, and tick the values to take over.
- **Save the server's script (monster.sql)** with only your changes or with everything. The studio never runs it for you.
- **Name height** of a model shows its real number.

### NPCs, merchants and sets

- **Deleting an NPC** asks what to do with the numbers behind it: keep them, or close the gap and let the open quests and map
  places follow. One undo takes it back.
- **No new gaps:** typing, pasting, importing and batch edit can no longer leave a gap in the NPC numbers.
- **Merchant's goods** show item icons, and can be filtered, sorted and searched like the item table, also from the keyboard.
- **Choose a face** for an NPC from the pictures in the client's own NpcFace folder.
- **Kill status:** copy one faction's values over the other. The differences are listed first.

### Models, clips and effects

- **Export as GLB:** a model row, a mesh or a clip, with its textures, skeleton and motions.
- **Replace from GLB:** put a .glb back as the client's own meshes, textures and clips. What cannot be taken over is told
  first, and one undo takes it back.
- **Clip bar:** play, pause, one frame back or on, a slider and the speed, in every viewer.
- **Effects play** in the viewer, with their own textures, meshes and blending.
- **Effects can be edited:** colors, opacity, sizes, speed, rate, life, textures and more, for EFT, EF2 and EF3. The player
  shows each change at once.
- **Rename a row's files:** every other row that names them follows.
- **F6 on a row** plays its clips.
- **An old client's map view** draws the client from its own files: its own ground, objects and portals. Modern and Ultra add grass,
  fuller trees and rock made from the client's own textures; Original shows the client as it is.
- **A smaller map view tool:** 12 MB instead of 53 MB.

### Formats, textures and sounds

- **Clips:** ANI and ANI_V2, both ways.
- **Effects:** EFT, EF2 and EF3, all ways. Skill effects (.Seff): 5 and 7, both ways.
- **Character meshes and cloaks:** 333 and 444, both ways.
- What a change of format loses is listed before anything changes, and one undo takes it back.
- **Textures:** choose the pixel format. Only formats the game reads for that file are offered.
- **Open a picture from disk** (.dds, .tga, .bmp, .png, .jpg, .gif, .cur), look at it, and save it as another kind.
- **Sounds:** turn an ADPCM sound into PCM.

### Checks and comparing

- **Check links** lists ids in the tables that no row has: items, skills, monsters, NPCs, quests and more. A click opens the
  row. Wrong NPC numbers come with a repair.
- **Check files** lists models, textures and icon sheets that tables name but are missing, and files that no table uses.
- **Compare with another client:** lists the tables and item files that are changed, or are in only one of the two.
  Neither client is written.

### Files and clients

- **Drag files out** of a client's list to the desktop, a folder or another program, or use "Copy files" and paste.
  Nothing in the client changes.
- **Ctrl+K** finds commands, files, open tabs, and a record by its number.
- **Pin a table or a record:** pins stand first in Quick edit (Ctrl+E).
- **Encrypted clients:** more kinds of them open. One that the studio cannot save safely opens to read only, and it says why.
- **Database windows** have their own Writing switch, name the database they use, and keep what you typed after a lost
  connection.

### Fixes

- Deleting an NPC left a gap in the numbers, so the server took every later NPC of that type for another.
- A new Type or Type ID of an NPC left its Key as it was. All three change together now.
- The names beside ids in a client's tables could be from another client. They are that client's own now.
- "Pick by name" could write an id that did not belong to the open client. It finds that client's own rows now.
- A save could end with "Access is denied" when another studio was just closing the same files.
- Database pages sorted numbers as text on PostgreSQL, and a row could show on two pages or on none.
- Two changes to a client could make the same file name, and then the whole save was refused. You are told right away now.
- A file renamed twice lost track of the rows that name it, and the viewers did not find a renamed file.
- The name of a deleted file or folder could not be used again.
- Dragging an item in the merchant's goods did nothing.
- Moving models slowly used more and more graphics memory.
- A mesh opened by itself missed parts that F6 showed.
- Closing a picture or a map could close a model tab that was just opening.
- Changing a mesh from 444 to 333 warned of lost weights when none were lost.
- The inspector could show the file of an earlier click.
- Several scripts starting at once could make every later script fail with "Access is denied". It repairs itself now.
- Buttons that did nothing in an old client's tables are gone.
- Messages no longer cover buttons, and many new rows are told in one message.
- A tab closes with the middle mouse button, and "Close others" closes the rest.
- Create new was cut off in a low window, and some colored words were hard to read in the light look.

### Good to know

- Keep a copy of your client and your database before you use the new formats, models, effects and scripts: not every
  combination was tried in a running game or on a live server yet.
- The monster.sql script is for SQL Server.
- The effect player follows the game's rules, but blending may look a little different.
- New NPC numbers do not reach your server's database or the guild house files. Change those by hand.
- The game draws item descriptions in white, so the color of an enchant material's name does not show there.
- An item that gets another number is no longer in your own category.
- Some encrypted clients still open to read only.
- Dragging files out takes what is saved, not unsaved changes.

## 0.1.0

- Public release
