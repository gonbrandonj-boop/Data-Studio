# The redesign of Data Studio (milestone M2)

The owner's brief of 2026-12-22, as requirements, tasks and checks. This file is M2's tracker: a task is done only
when its "done when" was seen in the real desktop program, and the state column says so. `docs/PROGRESS.md` holds
the other milestones and points here.

## 0. The design is locked: Direction D v31 (owner, 2026-12-23; building began 2026-12-24)

The owner chose the design and approved building it across the whole studio. This section is newer than everything
under it and wins where they differ.

| | |
|---|---|
| The design | Direction D v31, the reviewed reference of 2026-12-23. It is a browser sample with made-up data: it shows the look, the arrangement and the routes; it proves nothing about a file, a save or the game |
| What is built | this application, on its own documents, commands, readers and writers. Not the sample's page, data, size limits or shortcuts |
| The look | a blue graphite frame, quiet surfaces, thin lines, strong chosen states, compact tools, equal-width digits; the owner's dimensional blue and silver S exactly as drawn; no mountain, no gold. The values are the reference's as measured in a browser, not the table in section 3 below (which was the look rejected on 2026-12-22) |
| Themes and density | dark and light, each matched by itself; compact, standard and roomy |
| Kept | every reader and writer, guard, journal, review plan, key, command and editor the studio has today, the M7.1 to M7.3 scene and mesh work and the code-page work included. A screen of today is retired only when its last reachable action has a replacement that was seen working |
| The World Editor | works and looks as today, reachable from the new studio by its old routes and the new ones. Its files are not edited. C15 stays the owner's decision |
| Not decided here | C15; M7.4 and every later milestone; any dependency; any release |

Default colours of the reference (its own roles; each part's overrides and states are measured with the part):

| Role | Dark | Light |
|---|---|---|
| Canvas | `#0C1119` | `#F0F4FA` |
| Rail | `#101721` | `#F7FAFD` |
| Surface | `#151E2B` | `#FFFFFF` |
| Field | `#0B131F` | `#F7F9FE` |
| Selection | `#1A385A` | `#DCECFF` |
| Text | `#F0F5FD` | `#112239` |
| Accent | `#92C6FF` | `#0B58AF` |
| Blue | `#7FBAFF` | `#185FC0` |
| Main button, top to bottom | `#94C8FF` to `#73B4FC` | `#2370D5` to `#1056B5` |

**How a row below is closed from now on.** By what was seen in the real desktop window, with the picture of the
reference, the picture of the studio and the difference kept as evidence, and the action behind every control run.
A state written before 2026-12-24 in the tables below describes the rejected look; it is history until the row is
seen again on v31. The evidence, the scans and the pictures are kept outside the repository; this file says what
was proven and what is open.

### The plan, in order (each slice leaves the studio running)

| # | Slice | State |
|---|---|---|
| 1 | Baseline: the tree as inherited, the reference's scans, pictures and timings of the studio as it is | **done** 2026-12-24 but two things: tree, scans, the reference measured in a browser (frame, parts, both themes, Slim, three window sizes), 39 pictures of the studio as it was in both themes. Open: the item table's own before-picture (the tour missed its row), and the before-timings of E1 to E10 (E1, E2, E5 and E6 are measured before and after since, below; the other six are not) |
| 2 | Foundations: v31's tokens in both themes and three densities, faces, the S, the shared parts of B1 to B13 with a sample page of every state | in work 2026-12-24. **Seen in the real window:** the tokens in both themes; the frame (below); the S; the main, ordinary, quiet and danger buttons with their off state, the field, the switch, the keyboard's ring, the window over the page. Open: three densities, the menus and lists that screens still draw themselves, the tooltip with its keys, the parts section 3 lists as missing |
| 3 | One whole path early, in a clean profile: open a client, browse, find an item, open its model or texture, change a value, see what depends on it, review, save to a copy, read again, close, reopen; then a second client with the same number | **done** 2026-12-24, in the real window on a disposable copy of an Episode 5 client: found Long Sword by name, its record with the drawn model, Reach 1 to 2, saved to the change list, then into the copy (the archive grew by exactly the table's size, the index from before kept beside it), read again as 2, closed, reopened from Home's recent list, still 2; what the row names, with Go to. With a second client open, Find lists the same number once per client and the record says what the other client has. The originals' indexes hash as before. Seen on the way and still to do in slice 4: a change waiting in a client's list is counted by neither Save all nor the Changes panel; job cards float over the top left corner; a table lights two main buttons at once |
| 4 | The shell and the data work: title line, menus, tabs, one to four panes, docks, layouts, clients, archives, Find, record actions, tables, forms, every data editor, compare, languages | in work. **Home** is built and seen (below); so are the data grid, the record panel, the record view of items and monsters, the Files tiles and what waits in a client (below). Built since (rows C1 to C14 hold what each does): one to four areas, the tab row, Details' places, named layouts, the Clients list with tags and groups, the Messages panel, the key list. Open: the docks other than Details, the forms of each data editor against v31, the compare view, languages |
| 5 | The creative work on v31's surfaces: textures, icons, sound, models, the scene and mesh tools of M7, poses, clips, effects | in work: the texture's pixel inspector, the sound's spectrum and its part are built and seen (D16, D17). Open: the stage bars, the base-against-level divider and atlas cells of a texture, and the model, pose, clip and effect surfaces against v31 |
| 6 | The remaining states: server, database, patches, review, settings, dialogs, recovery, first launch, the small windows | in work: Settings opens with its Look group (D23); the monster, skill, NPC, quest and patch states were seen as they are. Open: the server, database and patch pages against v31, and the notification centre holding every message. Recovery on the start page is built and seen (under E6 below) |
| 7 | The reverse audit (from the studio's menus and handlers to the evidence, and from the reference to the studio), the three coverage reports, the closing report | open |

### E1 to E10, measured before and after (2026-12-24)

Before is the release build of the tree this work inherited; after is the release build of this tree. Each ran on its
own fresh copy of the same disposable Episode 5 client, each task from a cold start in a fresh profile at 1500×900,
driven by real keys and the pointer. The times are a machine's, from an action until its result was on screen: no
person was timed. An action is one key chord, one typed text, one click or one scroll.

| Task | Before | After | What was seen |
|---|---|---|---|
| E1 find an item (Ctrl+K, its name, Enter) | 3 actions, 1.28 s | 3 actions, 1.23 s | both land on the item's row |
| E2 change one value and save it | 10 actions, 3.30 s | 10 actions, 3.30 s | the cell 1 to 2, kept in the client's change list. After, the bottom bar says "1 waiting" and the message names where it went; before, the bar said nothing of it |
| E5 review, save and confirm into the client | 17 actions, 5.84 s | 16 actions, 5.55 s | Review all is one button now; it was a menu and its line. Both builds wrote the same bytes: the archive grew by the table's 3,153,136 bytes, every byte before that equals the starting copy, the index from before is kept, and the value reads 2 after reopening |
| E6 recovery after the window is ended with an edit not saved | 4 actions | 4 actions | opening the table offers "Bring back", which holds the value again in 0.2 s. In both builds nothing on the start page or the client's page said so before that table was opened |
| E6 again, after the mend below | | 2 actions | the client's page, in front after the start, lists the table with no action; Open the table, then Bring back. Nothing has to be known beforehand, and Home lists nothing afterwards |
| E3 fill five rows at once and undo it (Batch edit, then one Ctrl+Z) | 12 actions, 2.39 s | 12 actions, 2.40 s | five rows hold the value and the sixth is as it was; one Ctrl+Z puts all five back. The paste part was not run: it needs the clipboard, which the tests leave alone |
| E4 clone a record (a monster's row, Duplicate) | 5 actions, 1.20 s | 5 actions, 1.16 s | the copy is the last row, selected, with the next number. On this client's item table the same button refuses in words: every id of that item type is taken |

Not run: E7 comparison, E8 import and E10 patch (each goes through a Windows file window the tests do not drive; the
compare route and its "Use this value" are in both builds), E9 database (no connection is set up).

**Speed, measured on both builds (2026-12-24; release builds on one PC, started in turns, a profile of their own,
times from the start of the process):** the frame is drawn after 0.48 s in both (median of 12 starts each; the old
build 0.43 to 0.49 s, the new 0.43 to 0.64 s). A client of 24,633 files given at the start is read and its page
drawn after 1.48 s in the old build and 1.41 s in the new (median of 9 each; 1.33 to 1.75 s and 1.29 to 2.02 s).
The two ranges lie over each other: no difference was measured. Finding and opening the item table (16,949 rows)
and an edit are the steps of E1 and E2 above. Not measured: a start after the PC itself was started, memory, and a
grid larger than that table.

**Four clients at once (2026-12-24, the real window, four copies of a client):** 25 tabs, of them 20 tables, every
table name four times. With a client's page in front, Find listed that client's own table first, 20 of 20. A tab
came to the front in 35 ms (median; worst 120) in one area and in 73 ms (worst 136) with each client's item table
in an area of its own; memory 49 MB and 164 MB. Each area's head names its client, and a press on each area made
the bottom bar name that client's table for the keys and that client's change list for the save, four of four. No
control stood past an area's edge. **Found then, mended since:** after a restart, "Where you left off" brought back
12 tabs at most (here 4 clients and 8 of the 20 tables), and in one area. Both were rules of `src/features/workspace`,
which this work may not change without a yes for that change; the owner gave it on 2026-12-24 for `lastSession.ts`,
`SessionOffer.tsx` and their test, and "The workspace after a restart" below is what was built. The studio opens one window only, so
v31's auxiliary window is not built and was not stressed; taking a monitor away was not tried.

**Mended from E6 (2026-12-24):** Home and a client's page list the tables of the open clients that hold edits a
stopped studio left ("Unsaved table edits": which table, whose, when, how many; `TablesKeptOffer.tsx`,
`table_journals_left`). The list only opens a table: bringing back and giving up stay with the table's own bar, which
counts against the table as it is then. It reads the journals and changes nothing; one in use by a running studio is
left out; a list that could not be read says so and is not taken for an empty one. A review of it the same day (one
reviewer) found that its first count could hide edits after a save that never wrote its bytes, or a save of some
changes: the count is now taken against the table's own bytes, an unknown count is listed as unknown and never as
none, and tests hold each of those cases against what the table itself offers once opened. A second reviewer, on the
rework, found nothing that hides or changes data and eight smaller points; taken in: text that was typed and never
entered is named too, a part of an action over several tables is listed without a number, a file a client lists
twice is named as the game reads it, every reader of left journals takes its turn, and a list shown beside a table
looks again once that table brought its edits back. Left as it is and written down in ADR-03: a table kept as a
pair of files is listed without a number until it is opened once.

### The frame, as built 2026-12-24 (`src/components/frame`, `TitleLine.tsx`, `MenuBar.tsx`, `Shell.tsx`)

Measured on the reference at 1500 by 900 and read back from the studio's own window: a title line of 48, a rail of
69 (Slim: 43), a bottom bar of 35.

| Part | What it is here | The reference has, and this studio has not yet |
|---|---|---|
| Title line | the S (opens About), the Menu button, the client in front (a list of the open ones and the ways to open one), the tabs, `+` (File's six ways to open), the list of open documents, Back and Forward, Search (Ctrl+K), Quick Edit (Ctrl+E), Workspace (every command of View), Details, Review all, Save all as the main button with its count, the window's three buttons | Recent; Undo and Redo for the whole studio (each document has its own); "Review fields" as the main button's words; the tag beside the client's name |
| Menus | one button: File, Edit, View, Go, Tools, Window, Help in a column, the chosen one's commands beside it, Find under both. Every command of `commandRules.ts`, with its keys, its mark when on, and its reason when off | Appearance and motion, Compact spacing, Separate tabs, Manage layouts |
| Rail | Home, Clients, Files, then Items, Monsters, Assets, Tables, Records, then Lineup and Shelf, each with the reference's mark; under them Light or Dark, Slim, Settings, Keys (the archive keys), Layout (the workspace layouts). Assets is a row's model in its editor: from a table the active row's (the table's own F6), with a model in front that one, from elsewhere the model opened last, and with none it says how to get one. The entries are a pixel lower than the reference's (53.6 and 41), so all eleven and the five tools stand whole in a window 900 high, and close up by the rail's own inner height (801, 691, 624, as marks alone 462, close together 417), so a panel open under the page leaves the last ones in reach | Keys as the list of shortcuts (F1; it is the Records list's Command map and Help's). An entry is added when its page exists: no dead button |
| Clients list | 300 wide beside the rail on a client's own page; Ctrl+B, View's command and the rail's Clients show and hide it; hidden, never removed | the list's own pins, order and names are kept as they were; the reference's view buttons over the tree are not built |
| Bottom bar | at its left the reference's entries in its order: References, History, Changes, Problems (built 2026-12-24, `components/frame/DockCommands.tsx`, `dockEntries.ts`, `tests/ui/dockEntries.test.ts`: each is the studio's own command, so References and Problems show Details on that tab, History the table's named snapshots, Changes the review of what is unsaved; one that cannot run is drawn off, says why in its tooltip, and a press says the same; under 1640 px of window they are their pictures alone), then Jobs, Output, Messages and Shelf, which open the dock under the page; what is known of the client in front, the count of open documents, and at its right end where a save of the document in front writes. Seen in the real window at 1920, 1500 and 1024 wide, both themes | the four as panels of the bar's own dock (they open where the studio has them: Details, a window, the review); a count on References and Changes; Recovery as an entry of the bar (it is on Home and on a client's page) |

Rulings made while building it, each because two rules met:

- **The frame's colour.** The reference's running page draws its title line and rail `#0b0f14`; its own table of roles
  says `#101721`. The page is followed; `#101721` is the bottom bar and the menus' column.
- **A field's edge keeps 3:1.** The reference's field edge (`#334257`, light `#c8d4e4`) is under 2:1 on its surfaces.
  The contrast rule of section 3 is kept: `--color-edge` is `#5b7392` (light `#6582a6`), blues of the reference's own.
- **Sizes of type stay named.** The reference's 12.25, 11.75 and 11.5 in the frame are drawn at the named 12. The scale
  widens only for a size that is not within half a pixel of one of the six.
- **Corners.** Three named ones still, at the reference's values: 4, 5, 6 (they were 3, 4, 6); a menu 9 and a window
  11, written where they are drawn.
- **Controls are 28 high**, one less than the reference's 29, so that a button and the field beside it stay one height
  in every toolbar the studio has. To be looked at again with the three densities.
- **Messages stay in their own place** over the bottom bar and lie over nothing (C-row of section 4); the reference's
  floating toast is not taken.
- **Where a save writes** moved from the title line to the bottom bar's right end, the reference's place for it, and is
  said once.

The World Editor's 217 files (`src/features/servermap`, `src/features/workspace`) were compared with the tree as
inherited after this work: none changed, none added. A client's map opened from Clients, Maps in the new frame, with
its Map, 3D, Environment and Edit views.

### Home, as built 2026-12-24 (D1; `src/features/Welcome.tsx`, `src/features/home`, `src/styles/home.css`)

The reference's page in its own measures (content 62 from the sides, a brand of 60, a lit card of 317, tool cards of
93 in three columns, recent rows of 62 and a line; 251 and 80 on a window under 800 high, 224 and 75 under 720; one
column under 1060 wide), in both themes, on the studio's own data. Nothing on it is a sample.

| Part | What it shows | Where it comes from |
|---|---|---|
| Head | the S, "SHAIYA", "Data Studio"; All tools, Try an edit, New 3D scene, Browse files, Open local | Try an edit starts the guided edit on an item of the client in front and says why it is off without one ("The guided first edit from Home", below); Browse files is the files of the client in front and says why it is off without one; Open local lists the six ways to open something from this PC (the File menu's own commands) |
| Continue working | the lit card | the document that was in front before Home, else one with unsaved work, else the last one opened; with nothing open the place opened last that is still there ("Open again"); with nothing at all "Open a client". Its drawing is the kind's own mark; under it the other open documents |
| Pending changes | a count, and one row each | open documents with unsaved work, and open clients with changes waiting in their change list; each row goes there; Review all |
| Tools | Quick access, Creative tools, Data tools, and all of them | twelve tools with the reference's six drawn marks; one that works on a client says so in place of its hint while none is open, and a press says it again |
| Recent | Recent, Clients, Projects, a filter over six rows or more | the places and projects opened before, newest first; one that is gone says why; a client not yet kept can be kept as a project |
| Clients | the open clients with their format, which is in front, and what waits | View all opens the Clients list |

Seen in the real window at 1500 x 900, 1366 x 768 and 1024 x 700, dark and light: first start (the two lists answered
empty on the wire for one load, nothing on disk changed), returning with two clients open, a table with unsaved work,
the Pending list, every tool group, the Open local menu; Continue editing, Maps and Browse files go where they say.
The client map editor is one press from Home (Maps).

**Not taken from the reference, because the studio has nothing behind them yet:** the sample session (the
reference's made-up client; "Try an edit" and the first card are built on the user's own client since 2026-12-25,
"The guided first edit from Home" below), pins and the Related and Edited lists, "Customize", "Field review". They are rows of section 5, not buttons
that do nothing. **Rulings:** Home's type is the named sizes plus four display sizes added for a page's own name (22,
26, 32, 46; the reference's lit title measures 45.75); a client's "Keep as a project…" became a small named button at
the row's end, so the row's own line fits its path.

### Tables, records and files, as built 2026-12-24 (D3, D4, D7, D9, D10 in part)

| Part | What it is now | Where |
|---|---|---|
| The data grid | v31's measures: rows 33 (compact 25, spacious 40), a header of 31 at 12 px on its own plane, rows striped on the surface, the current row lit across with its name cell one step lighter, the current cell on its own fill, values at 13 px with 12 at each side, lines at 65 % across and 35 % down | `table/Grid.tsx`, `GridRow.tsx`, `layout.ts`; tokens `--grid-*` in `styles/index.css` |
| One lit button | **Review all**, with the count of documents that hold unsaved work, is the window's one lit button (v31's "Review all"). Save all is the quiet icon beside it and keeps Ctrl+Shift+S and its menu line. A document's own save (a table, a text file) is the **tinted** button; a dialog keeps its own main. This replaces the first ruling of this slice, which lit Save all | `ui/primitives.tsx` (`tone="tinted"`), `table/FileHeader.tsx`, `legacy/TextEditor.tsx` |
| What waits in a client | a change list that holds something is said in the bottom bar ("N waiting", goes to the client's Files page), in the Changes panel and in Home's Pending | `saveAll/waiting.ts`, `lib/legacy/changeLists.ts` |
| The record panel | v31's inspector: on the surface, a head of 46 one step down, sections with a head of 39, a label column and a field well of 33 (the well only where the value can be changed), a filter over the fields | `table/RecordPanel.tsx` |
| **The record view** | a third view of a table whose rows have models (beside Grid and Tiles): the list as a column of 275 with rows of 58 (picture, name, the row's own number and kind, its level), the row's model on a stage that has the whole centre under a head of 60, and the fields docked at the right, 394 wide. The rail's Items and Monsters open their table in it; a table opened as a table opens as the grid; one already open stays as it was left | `table/TileView.tsx` (`column`), `RecordCentre.tsx`, `recordRow.ts`, `useTileMode.ts`, `modeAsk.ts`, `frame/railGo.ts` **Narrow, 2026-12-24:** where the table has under 780 px (a 1024 window with Details open leaves 624), the model's column gives way and the fields take its room; before, its words stood over the fields in the 40 px left to it. Seen in the real window at 1024 and 1100 wide with Details open, and back at 1500 (the model is drawn again). |
| Files tiles | v31's gallery cell: a drawn mark over the name and one more line (a folder's entries, a file's kind). Folders and files carry the family marks: living records warm, what moves or sounds violet, places teal, the rest blue; a sign on each says what it holds | `legacy/FamilyMark.tsx`, `familyRules.ts`, `ClientTree.tsx` |

| Review all | v31's review: each document a block that folds, with its tick, its count and where it goes; under it a table of Field, Before, After and State, a line for each record and a row for each changed field | `reviewAll/ReviewAllLayer.tsx`, `rules.ts` (`byRecord`) |
| A row's actions | the row's own menu on the shared menu plane (rows of 32, a hair line where the kind of action changes, the order unchanged), opened by a right click, the Menu key, Shift+F10 and v31's **Alt+.** | `table/ContextMenu.tsx`, `menu.ts` (`groupOf`), `keys.ts` |
| The Clients list | a count beside the heading, and on each client's row a chip of its format profile ("EP4–6", "EP8"): the profile and not an episode, because the profile does not say which episode's rules a client follows | `ClientList.tsx`, `clientsRules.ts` (`profileChip`) |
| A client's own lists | Tables, Maps, the file list and a folder's list carry the grid's header: 31 high on its own plane | `legacy/ClientTables.tsx`, `LegacyMaps.tsx`, `ClientTree.tsx`, `ClientFolder.tsx` |

Seen in the real window, dark and light, on a disposable copy of an Episode 5 client: the item grid over 16,949 rows;
a sword and a monster in the record view (the monster with its clips); arrows, Home and End move the list and the
stage follows; Enter goes to the first field and Escape back to the list; the Files tiles of the client's root and of
a folder. Measured against the reference at 1500 x 900: list 275, row 58, head 60, stage 762, fields 394 from x 1106.

**Records, built 2026-12-24 (`features/records`, `components/frame/rail.ts`, `railGo.ts`, `Shell.tsx`):** the
reference's Records is a workspace of its own with the editor drawn inside it. Here an editor is a table's own tab,
with its one undo, its one save and its one review, so Records is the reference's list in the place of the Clients
list, beside the page: Game data (Quests, Skills, NPC shops, Drop grades, Item mall, Equipment sets, Blessings,
Guild houses, Languages) and Workflow (Repair references, Snapshots, Review all, Settings, Notifications, Command
map), with "Find an editor" over them. A line opens what the studio has: the table Quick edit names, on the list
the line is of (the quest list, the NPC list), in the record view where the table has one; Drop grades opens the
item table and its Grades tool; Languages opens the client's Tables page and the texts of Items; a Workflow line
runs its command (`client.repair`, `review.checkpoints`, `review.all`, `go.settings`, `view.messages`, shown and
never hidden from here, `help.keys`). A line that cannot open is dimmed with its reason and says it when pressed.
The line of the table in front is lit. The list speaks of the client in front, as the rail's Items does. Switched
by the rail's Records, Ctrl+Alt+D (the reference's key) and the command `go.records` in Go; the rail's Clients and
Ctrl+B give the place back. Seen in the real window with one client (2026-12-24): every line pressed and what
opened read from the screen (seven tables, the Grades window, "Texts of Items", the repair window, Checkpoints,
Settings, Messages, the keys list), the off lines' reasons, the search, the arrow keys, the key, both themes, Slim,
and the rail's fit at 1500 x 900 and 1100 x 700 with and without a panel open. **Open:** the reference draws a
quest as its flow (accept, hunt, return), a skill as its levels and an NPC's shop as its shelves in the page's
centre; here those are in the row's editor (double-click, or "Open editor"), and the list a line opens is the
table's grid. Bringing them into the record view's centre is the next step for these three.

**Compare, drawn as the reference's 2026-12-24 (`uses/CompareFields.tsx`, `fields.ts` `deltaSaid`, `fieldsFound`;
`UsesLayer.tsx`):** the row head's Compare opens on the fields at once when one other client is open (with two or
more it shows the list first: none is chosen for the user). The client that is only read stands at the left as
**Source**, this client at the right as **Destination**; a field that differs has its row marked, its tick, and for
two amounts what taking it changes ("−55 · −78.6%"); "Differences only", "Find property", "Select differences" and
the count stand over the table, the Take button at the top right, and a **Transfer preview** beside lists exactly
what the write takes (this client's value struck, the other's after it). **Swap clients** lays the same two the
other way: the window is the other client's then and takes into its table. The write is the one that was there
(one change of this client's row, refused when either table changed since it was read, one Undo takes it back):
seen in the real window with two clients, two fields taken and taken back, swapped, 1100 x 700. **Open:** the
reference's Compare as a tab of the row head and not a window, its group column and group chooser, "Compare
records" (two rows of one client: Compare items does that from the row menu), "Open source" and "Open
destination", and the Connections list under the preview.

**The quest, skill and merchant editors beside the reference, 2026-12-24 (`record/LevelProgression.tsx`,
`levelRows.ts`; `questFlow.ts` `cardsOf`, `QuestFlowView.tsx`):** the three editors the reference draws were already
here and hold more than it shows (a quest's five stages with every text as the player reads it and every link
checked; a skill's levels beside each other with paste from a spreadsheet; a merchant's goods beside the client's
items, with its body and portrait). Taken from the reference now: a skill's **Level progression** over the levels
table, one bar a level for the amount chosen (amounts only: a picture, a choice and a number that names something
are left out), drawn from the draft so a typed number moves its bar, a press on a bar going to that level's box,
and a "Progression" button to put it away; a quest's **three step cards** over its Flow (01 Accept with the NPC
that gives it, 02 Objective with what is asked, 03 Return with the NPC that receives it and what the first reward
gives), each counting the faults of its stage and going to it on a press. Seen in the real window, both themes,
1100 x 700. **Ruling:** an editor stays a form over its table with its own Apply, not a page that writes as it is
typed: a refused change changes nothing, and a draft is one undo step. **Open:** the reference's Details column
beside an editor (the record's picture, "Related records", the draft count, "Keep a snapshot"), its header line
(Review, Source), the reward slots as six tabs, the merchant's slots as one list with up and down arrows.

**Shelf, built 2026-12-24 (`features/shelf`: `rules.ts`, `Shelf.tsx`; a fourth tab of the dock under the page,
the rail's Shelf, the command "Show or hide the Shelf"):** the items of the client in front as pictures, each the
item's own icon over its name. "Find equipment" finds by name or number as the item lists do; "All equipment" is
the item table's kinds (weapons and armor whole or by slot, accessories, lapis, mounts and the others). A press
selects that row in the client's item table and brings the table to the front. It shows the item table opened from
that client only, and says so with a button where it is not open: another client's items never stand in its place,
and its icons are read from the client it names (`IconSprite` with `from`), not from whatever table is in front.
"???" rows are not shown unless the words ask for them; 240 rows are read at a time, 1,200 at most. Seen in the
real window with two clients: each client's own items and pictures as its tab comes to the front; search, a kind,
a press, both themes, 1100 x 700. **Open:** the reference's star (favourites), its sort and tile-size controls,
"+ New", its pop-out, pin and enlarge buttons, the draft dot on a tile, and pictures of the models instead of the
game's icons.

**Lineup, built 2026-12-24 (`features/lineup`: `rules.ts`, `ask.ts`, `LineupLayer.tsx`; the rail's Lineup, the
command "Lineup: the selected rows side by side"):** a page under the title line, as Checkpoints is one, with up to
four rows of the table in front side by side. Each slot has its number with a pin (the reference), the row's name
with a way to that row in the table, the row's model on a stage of its own (`RecordStage` with `bare`: the model's
file named, no tools of its own), and the list's numbers as bars: an item's Combat (level, least and most attack,
defense, resistance), Bonuses and Economy (buy and sell price, lapis slots, endurance), a monster's level, HP and
move speed as the client's table holds them. The longest bar is the largest of the four; a tick on the other slots'
bars marks the reference's number; Differences (D) says each number against it. A number no row has, or that is 0 in
all four, is not lined up. Over the slots: Front, Side, Fit each for every model at once, and Material, Clay,
Wireframe. At the foot, "Replace slot N": the slot chooser (also 1 to 4), a search by name or number for items and
monsters, and a strip of rows; a row that already stands in another slot changes places. The page opens on the
selected rows, the first four; with fewer, the rows that follow stand beside them, the ones with a name of their own
before "???" rows, and the page says so. It reads the table and writes nothing; Escape, the X and a tab chosen in
the title line close it; a list without models says why it has no Lineup. Seen in the real window: items and
monsters, both themes, 1500 x 900 and 1100 x 700, every control pressed. **Rulings:** the page is a layer over the
table and not a tab of its own, so it is not part of a restored workspace; the slots are of one table. **Open:**
the reference's per-slot client chooser and "By client" (the same row in four clients), linked cameras (each stage
turns on its own here), Outline, "Show saved" (a draft against the saved row), the row's kind and
its draft or staged state under the name, pictures of the models in the strip (items show their icon, other rows a
letter), and a lineup kept between runs.

**A client's page tabs, built 2026-12-24 (`legacy/ClientPageTabs.tsx`, `shownRoots.ts` `PAGE_TABS`):** under the
line that says where the page is, the Client root's pages are tabs, as the reference draws a client's page: Files &
folders (the archive's own files), Client folder, Tables with its count, Maps, Effects. A tab asks the page as its
menus do, so an open form still keeps the page. After a rule, Items and Monsters. Under 640 px of page only the tab
shown keeps its words. Seen in the real window: each tab pressed and the page under it read, Left, Right, Home and
Enter, both themes, 1100 x 700.

**Items and Monsters inside a client's page, built 2026-12-24 (`legacy/ClientRecords.tsx`, `recordsPageRules.ts`):**
the two tabs are pages of the client now, as the reference draws them: the client's records as a list in their
table's own order (picture, name, kind in words, number, level), found by name or number, and beside it a Preview
of the selected one: its model on a stage with the model's file, its name, kind and number, Source, Client, Access,
up to three numbers (an item's attack as "23 – 26") and "Open record", which shows that row selected in its table.
The arrows, Home, End and the page keys move the selection, Enter or a double press opens the record, "Open as a
table" brings the table's tab to the front. The rows are the table's own: the page opens the client's table behind
the client's tab, once (it stands in the tab row, and starts on its record view); closed by the user it stays
closed, and the page says so and offers it again. The selection and the words are kept per client while the studio
runs. It reads and writes nothing. Seen in the real window with two clients (each page shows its own client's rows:
16,949 and 15,806 items, 3,087 monsters), both themes, 1500 x 900 and 1100 x 700. **Ruling:** the reference reads
its lists from a sample; here a list is its table, opened as a document, so what is not saved in that table shows in
the list too. **Open:** under 760 px of page the Preview gives way to the list (the row still opens its record); a
sort other than the table's own order; the reference's "Versions" and "Links" of a record in the Preview; its draft
dot on a changed row. The reference's header line (the client's tag, "Active client", drafts and staged counts) is
said in the status line and the title line here, not over the page.

**Models inside a client's page, built 2026-12-24 (night; the same page, `recordsPageRules.ts` `modelSources`,
`modelWords`, `modelRows`):** the third records tab. It shows one of the client's model lists at a time, chosen at
the page's top: the monsters' (`Monster\monster.MON`) first, the NPCs', then each `.MON`, `.ITM` and `.MLT` list
by its path (145 in the client it was seen with). A row is a model: a monster's by the name of its first part, an
item's by the mesh its row names, with its texture beside it; the Preview draws it, and "Open record" shows that
row in its list. The list shown is found by its entry in this client, never by its name, so a list of the same name
of another client is never shown in its place. A model list is read whole (at most 4,000 rows) and the words typed
narrow it on the page, by name, by a file the row names or by its number: a model's name is made of its parts and
is no column, so the table's filter cannot look for it. Seen in the real window: 638 monster models, "wolf" leaves
12, words nothing has say so, `Item\01.ITM` shows 76 rows with mesh and texture, "Open record" brings that list's
tab to the front, back on the client's tab the same list and row stand; 1100 x 700. **Ruling:** the reference draws
one list of models (one row per item model); a client has a list per item type and per kind of creature, so the page
asks which. Each list chosen is opened behind the client's tab, as the Items table is. **Open:** the Preview has no
numbers for a model (which items or monsters use it stands in the model's own editor and in Properties' picker);
the reference's Languages tab is not built (Tables opens the texts of each language). Where the page is narrower
than its eight tabs, the tab row scrolls and keeps the tab shown in sight.

**A file's quick look, built 2026-12-24 (late night; `features/Inspector.tsx`, `uses/FileUses.tsx`,
`texture/Peek.tsx`, `texture/peekRules.ts`, the backend's `texture_peek`):** the reference's quick look of a file has
Preview, Links and Bytes. A file's Properties in Details now have **Details, Links and Bytes**. Links are the lists
the "What names this file" window draws, the same component in both places: the rows of this client's tables that
name the file, by table, each opening its row, and for a map what the map names; the tab carries the number once
it is read, and "Read again" asks anew. The lists are read when Links is first shown, never before, and an archive
that is no client has no Links tab since it has no tables. A texture's Details start with its picture: the
smallest level still 512 pixels on its longer side (the whole texture when it is smaller), over the texture
editor's squares, with its size said under it. A picture with see-through pixels has an **Alpha** switch: on, it is
drawn as the texture editor starts; off, its colours alone, since a weapon's texture keeps something other than
see-through in its alpha and looks half gone with it. The picture is read by a call that opens and keeps nothing,
so a texture open in its editor is not touched by a look; an answer for a file no longer shown is dropped. The
window's one lit button stays Review all: "Open in <editor>" under the Properties is the tinted button now.
**Ruling:** the reference's first tab is "Preview"; here the picture leads the tab that already held the file's
facts, so its name stays "Details" and no fact moved. **Open:** a preview for a model, a sound or an effect in
Properties (each has its editor one press away); the reference's "Related files", Compare and download buttons
under the quick look (Links lists what names the file; "Extract" stands on the file list's toolbar).

**Pin stats and Show saved beside the game preview, built 2026-12-24 (late night; `record/StageStrip.tsx`,
`GamePreview.tsx`, `stripRules.ts`, `pinStore.ts`, the tables crate's `Session::saved_views`, the backend's
`table_saved_row`):** the reference's strip has "Pin stats" and "Show saved" at the right of its tabs. **Pin
stats** holds the game stats of the row shown; every other row of that table is then drawn beside them, "This row"
and "Pinned: <name>" side by side, with the lines the other does not have marked and how many kinds of line differ
said over them. The button reads "Unpin" on the pinned row and "Repin" on another; Alt+R does the same while that
table's tab is in front, no text is being typed and no window stands over the page, and so does the command "Pin or
unpin the selected item's game stats" (View menu, Find, the keys list). A pin is kept for the run, one per open
table, and is the tooltip as it was when pinned: it never follows a row to another place. **Show saved** stands
there while the table holds unsaved work: it draws the row as it was when the table was last saved beside the row
as it is typed now, the differing lines marked, or says that the row is as it was saved, or that it has no saved
values (a row added since, or a table whose saved copy is gone). What was saved is worked out by the host on a copy
of the table with the unsaved steps taken back; the open table, its undo steps and its revision do not move
(tested). Another row is shown as typed again. Seen in the real window: pin, another row read against it, Alt+R
(repin, unpin, nothing from a text box), the command, two typed values and their saved row, a row with no change,
undo back to a saved table, 1100 x 700. **Ruling:** the pinned stats are a picture taken when pinned, said so over
them; the reference keeps a live reference record, which could show another row once rows are added above it.
**Only what differs, and Inspect preview, built 2026-12-24 (late night):** where two tooltips are read against
each other (the pin, the saved row) a small "Only what differs" switch leaves under each name the lines that
differ alone, kept for the run; and the strip's expand button opens the preview in a window of its own, as tall as
it is, with what the strip shows (the pinned stats, the saved row). Seen in the real window (four lines of seven
left on each side; the window over the whole page, Escape closing it with the keyboard back on its button).

**Balance by level, built 2026-12-25 (`record/BalanceAdjust.tsx`, `adjustRules.ts`, `Balance.tsx`, `StageStrip.tsx`,
`pinStore.ts`, `commands.ts`, `styles/studio.css` `.adjust-*`, `tests/ui/adjust.test.ts`; the engine:
`crates/studio-tables/src/tables/session/rows_edit.rs`, `step_words.rs`; the reference's `Balance6` and `Chart7`,
balance6.jsx, data7.jsx and their styles):** "Adjust" on the Balance tab (and the command "Balance by level") opens
a window over the studio: at the left the number to adjust (the Balance tab's own numbers of that table, without
the level), "Same type" or "All types" for an item, Reset, the curve of five points over the levels of the rows
(from 50 % less to 50 % more; dragged, or moved by the arrows by 1, with Shift by 5, Page Up and Down by 10, Home
and End to the ends, a double press back to 0), the four ready shapes of the reference, and the row in focus as it
would become; "Values" draws every row's number and where it would go, and a press on a point finds its row. At
the right every row with its level, what it holds and what it would hold: a press (or Space) takes a row out or
back in, "Clear selection" takes all out, the keyboard walks the list. A row is left as it is, and says why:
"Above max" (an item's lowest attack over its highest), "Below min", "Limit" (the result does not fit the column's
type), "Invalid" (no whole level or value), "Read only". "Apply to table" writes every row that changes as ONE
change of the open table (`table_edit_rows` with the state the rows were read at): one Undo takes all of them
back, a refusal of one row changes none, and nothing is saved until the table is. The rows are read whole (pages
of 2,000) at one state of the table; rows of an older state stay in sight while they are read again and cannot be
applied.
**The engine was mended for it (data safety):** the undo list holds 500 steps, and a change of many rows was
recorded row by row and joined afterwards. More than 500 rows at once therefore kept only the last 500 in the
step, pushed the user's older steps off the list, and a refusal after row 500 left the first rows in the table;
the recovery journal was told one record per row and nothing of rows taken back. Now each row's step is held
aside as it is made and joined into one: one place in the list, one record in the journal once all rows are made,
none for a refused change, and the list, the saved state and the journal exactly as before on a refusal
(`rows_edit_tests.rs`: 1,300 rows as one step; a full list; a refusal after 600 rows on a full and saved list;
the journal). An Undo step over several rows is now named by its fields and its count of rows ("Changed attack,
attack_spread of 5479 rows of items"), and an item's value that its record repeats is named once (it read
"…, and 129 more with it" for 65 rows).
Seen in the real window (2026-12-25, one client, a debug build with the mended engine, 1500 x 900, 1100 x 700,
820 x 640, dark and light, beside the reference page driven the same way,
`evidence/balance-by-level-2026-12-25/`): opened from the tab in about 1.1 s on 79 swords; a flat curve offers
nothing to apply; Late boost on Buy price "65 changes"; the keyboard and the pointer on a point; Reset; a row out
and in by press and by Space; Clear selection and Select all; Values (79 points; over 420 rows every Nth is
drawn, and said); Apply: the window closes, the message says the count and "one undo step", the keyboard is back
on the Adjust button, all 79 rows read again hold what was proposed, one Undo leaves the table clean with all 79
as before; Min attack raised: rows that would pass their highest attack are held, lowered by half: written with
the highest kept for all 79, one Undo; All types: 11,698 rows read in about 2.6 s, a curve redrawn in 11 to 13
ms, 5,479 rows applied in 0.5 s as one step, one Undo in 0.14 s back to a clean table; the selected row in sight
at place 430 of 11,698 when the list opens; a monster table (HP of 1,921 rows); nothing cut at the small sizes
(11 rows drawn); no error message. Contrast of the window's words on their ground: 5.9 to 16.5 dark, 5.1 to 16.0
light (a held row's reason 12.0 and 6.3). The table was left clean, and the client's two files have the size and time they had the day before.
**Two independent reviews (one of the engine change, one of the window; read-only, 2026-12-25).** Engine: nothing
critical or high; taken in: rows counted once each in a step's name, a cleared value counted as changed, the
journal put back by a guard even if a row's edit panics, what a row said of the table besides its step told on
to the journal, and four stronger tests. Left as found and written here: `copy_over` (a paste that records two or
three steps) still costs two or three places on a FULL undo list (`join_since`), since it is another feature's
path. Window: one high point, mended and seen: "Clear selection" took out only the rows free under the curve of
that moment, so a row held then came back in by itself under another curve; it now takes every row out. Medium
points, all mended: rows taken out are known by their place, so when the table's rows moved behind the window
every row is in again and the list says so; the list opens on the selected row and a key never acts on a row out
of sight; the row under a resting pointer no longer takes the keyboard's place when the list scrolls; the rows
are read once and a moving curve only counts again (the figures above); a table that cannot be edited shows what
each row would get; each option says its place of all and its values. Small points taken in: a number that the
chosen rows lack starts a flat curve, the old rows stay up while read again, the keyboard returns to the Adjust
button when the command opened the window, a value is rounded as a whole number (50 at +13 % is 57).
**Found and mended in the second run:** the fix that brings the keyboard's row into sight also ran when a press
gave the list the keyboard, moved the rows under the pointer and lost the press; it now runs for the keyboard
only.
**Rulings:** the reference's "Staged" reason has no counterpart (an edit over an unsaved one is one more undo
step here); the button says "Apply to table" where the reference says "Apply to drafts"; "All types" stands for
"All equipment"; a row the client has no name for is left out, as on the Balance tab, and a row without a level
is listed last as "Invalid"; the Values chart's top is the reference's own rule (a value of 430 gives 800).
**Not checked:** a table that cannot be edited was not opened in the window (its rule is in the tests).
**Second review of the window (one more reader) and a third run:** the points it raised were mended or ruled:
rows taken out are forgotten when the number or the rows of the curve change, as the reference does (a ruling:
what was taken out belonged to that choice). The third run (`ba2`, c3) saw: a row in the middle and the last row
taken out and put back by a press (65 changes, then 64 or 65 with 1 excluded, then 65 again); "Clear selection"
leaving 0 changes and 79 excluded; "All types" read with the keyboard kept on the choice while 10,145 rows were
read (7,863 changes, 75 protected) and back to 65; text contrast measured in both themes on the curve and on the
values chart (lowest 5.09 to 1); the table ended unchanged, with nothing to undo and no error logged.

**Equip on character, built 2026-12-25 (`record/StageTools.tsx` the pose bar, `RecordStage.tsx`,
`legacy/RowModel.tsx`, `components/ClipBar.tsx`, `modelParts.tsx` `bodyName`, `lib/legacy/stageApi.ts`;
engine `crates/studio-art/src/legacy/hold.rs`, `looks.rs` `held_item`, `model/assemble.rs` `assemble_held`,
`src-tauri/src/commands/legacy_stage.rs` `held_at`; reference view.jsx:610):** on a weapon's or a shield's row
of an old client the stage has one button at its bottom centre, "Equip on character". Pressed, the item is drawn
in the hand of a character that may hold it and the bar becomes the reference's three: Return to weapon, the
character (the next one that may hold it), and Ready or Attack. A bar above the stage, "Held by", offers every
character, as "Worn by" does for armour. The wish is kept from row to row until the studio closes, as the
reference keeps it; a row no hand holds (armour, a lapis, a monster) is drawn as before.
**What is read from the game and what is not** (Episode 5 `game.exe`, read without running it; addresses in
`hold.rs`): the bone that carries the item is a number fixed per body in the game (weapon hand, bow hand, shield
arm), not named by any table or by the item's file; the item is drawn at that bone of the motion, turned about
only for item type 9; the motion a character stands in and those it attacks with are rows of the body's action
list chosen by the item's type. The client's own file names agree (`humf_034_onready`, `humf_035_onattack01` for
a one-handed sword; `..._thready`, `..._duready`, `..._spready`, `..._rsready`, `..._nfready`, `..._bowready`,
`..._crboready`, `..._sfready`, `..._knready` for the others). Episode 4 has the same tables; for Episodes 6 and
8 the bone numbers are the same and the choice of rows by type was not read, so there it is the Episode 5 rule.
**Rulings:** a shield stands in the body's plain stance and has no attack here (the game's answer for it is row
1, which every body's list names its walk; in the game a shield is carried in the other hand's weapon's stance);
of a pair (types 5 and 15) only the weapon hand's is drawn, and a note says the game can draw a second; a
character the game lets not equip the item is drawn when picked, and said so; a character whose action list has
no motion for the item draws nothing and says which row of which file is empty, with both bars kept so another
can be picked; the row's icon is not made from this view (Capture is off and says "Return to weapon"); an attack
motion that is missing, does not read or has too few bones is left out with a note, while the stance must read.
**Seen in the real window** (one client, Aurora, runs e1 to e5; table untouched, no errors logged): a one-handed
sword on five characters, standing and attacking; two-handed sword, dual sword, spear, reverse blade, dagger,
javelin, staff, bow, crossbow, claw and shield each on a character of a class that has its motions, with its own
stance clip; a Human Fighter picked for a bow says which action is empty; armour and lapis rows drawn as
before; equipped in about 1.2 s; dark and light; at 1100 by 700 the stage keeps 188 px under its two bars and
the strip under it scrolls; between 1300 and 1500 wide the file's name never touches the bar.
**Review (two readers, one for the engine and one for the page):** nothing critical or high. Mended: a damaged
attack file no longer refuses the whole view; the button is offered only where the row says a hand holds it
(`canHold`), so it can never do nothing; the bar's buttons have names that say what they do and the swap is
said to a screen reader; the file's name keeps clear of the bar at every width; a model shown before a refusal
no longer comes back for a moment. Left and written here: a row whose class or family cannot be read offers
every character, without saying why.
**Not checked:** Episode 6 and 8 clients in the window; whether the hand's grip matches the running game was
judged by eye from the pictures (the game was not run).

**The stage's axes, turntable and tool column, built 2026-12-25 (`record/StageNav.tsx`, `navRules.ts`,
`StageTools.tsx`, `RecordStage.tsx`, `components/ModelViewport.tsx`, `stage.ts` `halfTurns`):** the reference's
"Model navigation" row and its right-edge column of inspection tools (`InspectRail17`; the reference has it at the
right, and an earlier line of this record said left). At the lower left: a small cube of the three axes that turns
with the camera and the model (X red, Y green, Z blue, the one pointing away drawn fainter and behind); a press on
it goes between the front and the three-quarter view. Beside it the zoom group, the ground grid, "Keep the model
turning" (a switch with one name) and "Turntable". The turntable (R, or its button) replaces the row with a scale
from -180 to 180 degrees: a drag or a press turns the model there, the arrows by 1 degree (15 with Shift), Page
Up and Down by 90, Home to 0, a 15-degree magnet as a switch, "Restore" puts the camera back as it was opened, and
Escape or R closes it with the keyboard back on the stage. At the right edge the column: Inspect geometry (the
parts list; lit while a part is hidden), Detail lens (Z), Surface probe (P), Ruler (M), Hide tools (H); it widens
to its names after a pause of the pointer or at once for the keyboard, and Up, Down, Home and End move in it. H
leaves the model alone with one "Tools" button; H, Escape or the button bring everything back. The arrows on the
stage go round the model (with Shift they slide the picture), so the stage is now a Tab stop with a name and a
thin ring. **Rulings:** the - and + of the zoom stay (the reference has only the percent; ours were asked for and
are kept, hidden where the pose bar needs the room); the Ruler has a button in the column (the reference reaches
it by M and its surface menu only); "Exploded view", "Wireframe" and "Inspect UV layout" are not in the column
(the first is not built, see below; the other two are in Display and Files). Seen in the real window (1500 x 900,
the Aurora client, dark and light): the axes follow a drag, the arrows and the turning; the turntable's keys gave
1, 16, 106 and 0 degrees, a press on the scale 96, one with the magnet on -75, Restore 0; the column's names at
194 wide; hide and back by button, H and Escape; with a weapon on a character nothing overlaps at 1100, 1300,
1345, 1440 and 1500 wide (the - and +, then the cube, give way to the pose bar). The table stayed unedited
(revision 0) and no error was written.

**The stage's ruler, surface probe and detail lens, built 2026-12-25 (`record/StageProbe.tsx`, `probeRules.ts`,
`components/stagePick.ts`, `ModelViewport.tsx` `pick`, `spot`, `place`, `free`, `setLens`, `aimAt`):** three tools
of the reference's stage, one at a time, each closed by its key, Escape or its X.
- **Ruler (M):** two presses on the model, a dashed line and the distance in the model's own units to three
  places ("0.514 u"); "Measure again" starts over.
- **Surface probe (P):** one press says the part's file, the texture's own colour at that place (the texel as the
  file has it, no light on it), the triangle's number, the place on the texture and the texture's size, with the
  triangle outlined and a leader to a readout that stands at the other side. "Isolate" shows that part alone and
  frames it; "Pick" reads another place. A press beside the model reads nothing and says so.
- **Detail lens (Z):** a panel showing the picture round a point 2, 4 or 8 times as large (it opens at 4 on what
  is at the middle of the stage), drawn by the view itself with every picture; a press, a drag of its pin or the
  arrows on the pin (1 pixel, 10 with Shift) aim it elsewhere, it steps to the right when its point is under it,
  and "Frame inspected detail" glides the camera that near (at once when less motion is asked for).
A picked place is kept as a part, a triangle and where in the triangle, so it stays on the surface while the
camera goes round and while a motion moves the model: with a character's motion playing the ruler's number and
the probe's triangle follow it. A pick goes through where a texture is cut away. From the keyboard the ruler and
the probe have an aim mark (reached by Tab, moved by the arrows, Enter takes the place under it); a result is said
to a screen reader once; a button that goes away with what it did leaves the keyboard on the stage.
**Rulings:** the lens opens on the stage's middle (the reference looks for a gem or a head by a mesh's name,
which real files do not carry); the probe's colour is the texture's texel, not the lit pixel; the reference's
"material" line is the part's file, since the client's models have no material names. Two reviews
(react-reviewer): the first found one high fault (the lens's picture emptied while its pin was dragged) and ten
smaller; all mended; the second found nothing critical or high, and its seven smaller findings are mended too.
Seen in the real window: the sword measured 0.514 u and its points stayed on the blade after a turn; the probe
read `#8C8B84`, triangle 211, a 128 x 256 texture; the lens drew at 4 and 8 times, re-aimed, moved 10 pixels by
Shift and an arrow, never showed an empty picture through a drag of eight steps, and framed at 400 %; from the
keyboard alone a ruler measured and a probe read, with the keyboard on the stage afterwards; two quick presses
for the ruler framed nothing; on a character the probe named hand, legs and boots, Isolate left 1 of 7 parts and
framed the boots, and with its motion playing the ruler ran from 1.293 to 1.329 u as the chest moved.
Two mends after that run, seen in the window again: the aim mark is one Tab from the model (the three tools stand
before the axes and the turntable in the keyboard's order), and a part is named by its file alone ("01011.3DO"),
its folders being read out and in the hint.
**Built since of the reference's stage:** the surface menu, the parts' labels with "Part details", and the
exploded view, each with its record below. **Not checked:** a model whose texture is cut away, in the window (the rule has its test); Episode 6 and 8
clients.

**Icon capture, built 2026-12-25 (`record/CaptureRoom.tsx`, `CaptureNeighbours.tsx`, `captureRules.ts`, `captureDraw.ts`;
`ModelViewport.tsx` `setRoll`, `fill`, `picture(side, "framed")`; `stage.ts` the lamps' turn; `iconPicture.ts`
`frameOf`; test `captureRules.test.ts`; reference `capture27.jsx`, `capture27.css`):** "Capture" over a row's model,
and the camera button of the model editor, open a room over the window in which the model is framed for its icon. A
square frame shows the model on its backdrop; a drag turns and lifts it (0.6 and 0.45 degrees a pixel), in "Move" or
with Shift it slides it (up to 35 in 100 of the frame), the wheel sizes it (3 a notch, 42 to 150), and the right
column has Scale, Orbit, Pitch and Roll as scales with "Reset". "Fit" (F) puts the model in the middle at 87 in 100
of the frame, measured on the picture itself, so it stands just inside the guide's safe square. "Guides" (G) lays
the thirds and a dashed safe square (1/16 from each edge, the icon's own margin) over the frame and never into the
picture; "Pixels" (P) shows the picture at the size chosen, each pixel large. The backdrops are the reference's four
(Aurora, Ember, Tide, Eclipse: a round glow, the model's rim light in the backdrop's colour, a soft shadow) and
"Clear" (the model alone, see-through around it); "Compass detail" draws the reference's rings, ticks, diamonds and
sparks, and is remembered through "Clear". Lighting is the stage's own three arrangements, a Direction that turns
the lamps round the model, and Brightness. Output: 32, 64, 128, 256 or 512 pixels, with the picture shown at 64 and
at 32 as a list of rows shows an icon. "Keep look" holds the whole setting for the row until the studio is closed,
"Compare" wipes the kept picture over the current one (5 to 95), "Recall" brings it back. Undo and Redo go over 64
steps, one for each thing changed however far it was dragged (Ctrl+Z, Ctrl+Y, Ctrl+Shift+Z). The arrows turn by 5
degrees, with Shift they slide by 1; Ctrl+S saves; Escape closes and the keyboard is back on the button that
opened the room. A model that reaches the frame's edge is said ("Model crosses frame", "Fit model"). **What it
writes, and only when pressed:** "Export PNG" asks for a file and writes it with the studio's own PNG saver
(`view_png.rs`, which refuses a file inside a client); "Use as the row's icon…" is the question that was there
before (the picture, the icon as it is, the rows that share it) and its one change of the sheet in the client's
change list. **Seen in the real window** (runs `cap1` k1 and k2, 1500 x 900 and 1100 x 700, dark and light, a
sword): the room opening with the frame under the keyboard and the sword fitted along the diagonal (the 64 px
picture's box 5..59 of 64); each backdrop; the compass off through Clear and back; arrows 22 to 27 and 7 to 2,
Shift+arrows to 1, 1; G, P, F; a drag of 100 by 40 pixels to 87 and 20 degrees and one Ctrl+Z back; the wheel to
90; a Move drag to 12, -6 with "Model crosses frame" and Fit back; Reset; Roll by its scale; Keep, Compare at 50,
Recall; Scale at 150 crossing and "Fit model"; Rim lamps turned 60 degrees; the question for the row's icon,
cancelled once and once put ("Icon 2 is the model's picture now, 32x32", one change waiting, nothing saved); Tab
staying inside over forty presses; the same room from the model editor; no error in the page. **Set beside the
reference's own pictures and mended the same day** (runs `cap3` k3 and `cap4` k4): each backdrop's button shows the
model on that backdrop, the five spread over the strip and the chosen one filled; beside the 32 px picture stand the
next four icons of the row's own sheet as they are now (the reference paints four demo icons there), so the new
picture is judged among its neighbours; the card the picture is tried on is the game's dark panel in both themes;
the hint under the frame is centred with its mouse mark; "Reset" has its mark; the room has its own light and dark
switch; a double press in the frame fits. **A review's findings, mended and seen in the window:** the model is
drawn as the view that opened the room draws it (the row's alpha byte, its hidden parts, its faces, and on the
stage the turn that shows a weapon's broad side); from the model editor, which turns nothing, the room shows the
broader of two sides (the model as its file stores it, or from its side when that shows half again as much: a sword
stored edge-on is framed by its flat, the same picture as from the stage); the PNG and the row's icon are of the
frame as it stands at the press, never of a picture a moment old; a right or middle drag in the frame does nothing
(the view's own slide never starts; before and after pictures the same); Ctrl+Z or G typed in the icon's question
are the question's (the look behind stayed at 27 degrees); a held look belongs to the row and the model it framed
and is still there when the room is opened again; Fit from 150 in 100 and far off the frame comes back whole (box
4..59 of 64); a model of which nothing is drawn is said after three tries instead of asked for ever; the camera the
view moves by itself (its own fit, a view made anew) is put back to the look; the stage opens the room only for the
model it has read for this very row. **A second review, by a fresh reviewer on the mended state:** nothing critical
or high, one medium and four low, all mended: the neighbours' strip is read once for a row (it was read again each
time the room was drawn, and a picture already let go could stay shown for a moment); the frame's roll is put back
when the view is made anew; "Keep" holds a picture taken at the press, not the one drawn a moment before; the 64 and
32 px previews are scaled as the PNG is, by halving; a slider is named without its value. From the model editor the
room names the row, where the editor was opened from one, with the file under it. These six are typechecked and
pinned by tests; none has been seen in a window run yet. **Rulings:** the
reference's list of equipment inside the room is not built: the list of rows behind the room is that list (Escape,
another row, Capture), and no row is drawn twice. The first roll is 45 for a model whose picture is at least twice
as long as it is wide (a sword lies along the diagonal, as the game's own weapon icons do) and 0 for any other; the
reference has a roll written by hand for each kind of its demo items. The reference's five lighting names and its
Exposure are its demo's painted rigs; the studio has its own lamps, so the names are Studio, Rim and Even and the
scale is Brightness. Its "No client writes" is not said: here the picture can become the row's icon, and the last
line says that nothing is written until one of the two buttons is pressed. Its "Add 64 px layer" belongs to an icon
editor with layers, which the studio does not have. The card the picture is tried on shows the row's name and the
model's triangles; the reference's level and attack line is demo data and is not drawn. The room closes with
Escape whatever is under the pointer, as the reference's does. Where the sparks stand is ours (the reference's generator is not in its source); their
number, sizes and seed are its. **Not checked:** "Export PNG" past its file question (the question is Windows' own
and was not driven; the saver behind it is the one "Save this view as a PNG" uses, with its own tests); how the
game shows an icon that is filled to its edges (seen in the game only); a model in motion; a touch screen; a row
whose alpha byte cuts its model out and a model with hidden parts (passed on to the room as the caller draws them,
tested as wiring, not seen in a picture); a model of which nothing is drawn; the graphics card letting the view go
while the room is open.

**The exploded view, built 2026-12-25 (`record/ExplodedView.tsx`, `explodeRules.ts`, `ModelViewport.tsx` `apart`
and `afloat`, `stage.ts` `stageLight`; test `explodedView.test.ts`; reference `viewport11.jsx`, `viewport11.css`):**
X on the stage, or "Exploded view" in the tool column, opens a room over the window with the model's parts drawn
apart. Its head names the row and the model's file and has "Material / Clay / Wireframe" and the close button; the
picture has the dial behind the model, the parts' labels (L) and "Frame assembly" (F, with the zoom in percent);
the strip under it has a button for each part with its triangles and its digit, and "Isolate" (I); the foot says
the chosen part's file and texture and has "Assemble" / "Separate" (X, a glide of 330 ms unless less motion is
asked for) and the "Separation" slider from 0 to 100, which opens at 84. A part is chosen by its button, its digit
on the picture, its label or a press on the part itself, and let go by the same again. A drag on a part draws the
parts nearer or further (0.42 for each pixel, in tens with Shift); a drag beside them goes round the model, the
arrows too (5 degrees, 15 with Shift), plus and minus zoom. One part alone: the others are hidden, the camera
frames it, and the slider, the labels and X are off until "Show all" or "All parts". Escape undoes one thing at a
time: a drag, then the part alone, then the room. Tab stays in the room, the picture has the keyboard whenever
what had it is gone, and the stage (or the button) has it again after. Only the drawing moves: nothing is read or
written, and the model on the stage behind is as it was.
**Rulings.** *Where the parts go* is ours: the reference moves each part by a table written by hand for the five
part names of its demo sword (`viewport11.jsx:28-33`), which no real file has. Here the parts are drawn apart along
the model's longest side, in the order they stand along it (the file's order where two are level), each just far
enough to clear every part before it by a gap of 16 in 100 of that side, never nearer to the one before than it
was, and the whole is put back round the model's middle; nothing moves across that line. It needs only the parts'
own points, gives the same every time, and is measured once for a model, so a motion that plays does not make the
parts wander. *When it is offered:* wherever the stage draws two parts or more, a character with its gear
included (the reference leaves the equipped view out; here that is where most models of several parts are); a
model of one part has the button off with the reason, and X does nothing. *The camera* is the stage's own, put
where it shows the parts at their furthest, so they stay in the picture at every separation; the model does not
turn by itself in the room. *The light* is the stage's, without the floor (parts in the air would smear their
shadow over it); the picture's outline casts the soft shadow the design draws. *A chosen part* is drawn as it is and
every other part dim and blue-grey over its own texture, as the reference does (`viewport11.jsx:11`, its
`#556d87`; `ModelViewport.tsx` `dimRest`), and it always has its label, whatever the six-label limit leaves out
(`partLabelRules.ts` `layLabels`, `first`). *The labels* are the stage's own (name and
triangles; the reference's "01" boxes are the strip's digits here). *The foot* names the part's file and its
texture's size where the reference names materials, which these files do not have. *The room stands under the
window's own bar*, as the Lineup does, so the window can still be moved and closed. With more than five parts a
part's button has no picture before its name, which is a file's and long.
**Seen in the real window** (Aurora, 1500 x 900 and 940 x 700, dark and light; a sword on a character, seven
parts): the button off on the sword alone, with its reason; X opening the room at 84 with the keyboard on the
picture; X together and apart again; the slider by a press and by its own keys; a part by the strip, a digit, a
label and a press on the part, and let go again; a part alone with the slider, the labels and X off, and Escape
bringing all back with the part still chosen; a drag on a part from 100 to 58, Escape in the drag back to 100, the
same drag let go at 58; Clay and Wireframe; labels off and on; plus to 110 %, F back to 100 %; Tab staying inside;
Escape and the close button, each leaving the keyboard on the stage; no error in the page. **Found by the first
run and mended:** the keyboard on nothing after a label's part was shown alone (the picture takes it); a smeared
shadow on the floor (no floor in the room); the strip's names cut short and, in a narrow window, running out of
their buttons. **Not checked:** a model in motion in the room (the rule measures once; its test covers the rule);
a model of more than nine parts (digits reach nine); monsters and buildings of several meshes; a touch screen.
**Second run and review.** The second run in the window confirmed each mend (the keyboard on the picture, the
pointer as the drag's arrows over a part, the drag's values, no shadow on a floor). A later run showed the others
dim round a chosen part in each style and both themes, and the hands, which have no label among the six, labelled
once chosen. One independent review (react, read only) of this stretch's stage work (surface menu, labels, "Part
details", this room): nothing critical or high; two medium and five small, all taken in and seen in the window
(run `rv1`): a part a label pointed at stayed lit after the menu took the labels away (the labels now put it out
as they go); the room took the keyboard from what the window's own bar opened (it takes it only from nothing: the
Workspace menu stays open over the room); "Magnify" from "Part details" could leave the stage's lens empty on a
small stage (the details end only their own lens; the lens draws at 445 x 188); a double press ran the view's own
fit at the separation of the moment (it frames the parts at their furthest); I with the slider under the keyboard
dropped the keyboard (the picture takes it); a model no longer of several parts left the room to come back by
itself (it is closed for good); the column's "Surface actions" could not close its own menu (it does).

**The parts' labels and "Part details", built 2026-12-25 (`record/StageParts.tsx`, `partLabelRules.ts`,
`PartDetails.tsx`, `partStore.ts`, `components/stagePick.ts` `seenParts`; test `partLabels.test.ts`; reference
`studio18.jsx:1-112`, `studio19.jsx:14-49`):** I on the stage, or the toolbar's "Parts" button, names the parts the
picture shows: a label for each in a column at the left or right edge, a line from it to a place of the part the
picture really shows (a part behind the others has none), at most six (four on a small stage), none where two
places are too near each other. The labels are laid again a moment after the model stops moving; the rings on the
parts follow the surface with every picture. The arrows go from label to label, a label pressed opens the surface
menu at its place, Escape or I takes the labels away, and so does a tool, a list, the turntable or H. While the
labels are on, "Part details" stands over the row's Properties, which keep their state under it: the part's name
and file, "2 / 4" with the part before and after (the Left and Right arrows too), a close-up of the place its label
points at (1x, 1.5x, 2x; the stage's own picture, drawn by the stage), a chip for each part named, the colour its
texture holds there, its triangles, its texture's size, and four actions at that place: Isolate, Sample (the probe),
Ruler, Magnify (the lens). "Properties" puts the details aside with one button back ("Part details"); the close
button and Escape take the labels away.
**Rulings:** the toolbar's "Parts" button is the labels' switch, as in the reference; showing and hiding parts,
which that button used to open, is the column's "Inspect geometry" (its name says "3 of 7" while parts are hidden,
and its list has a line "Label model parts"). A part is named by its file without folders and ending. A label is
150 wide (132 on a small stage; the reference's 129 and 89 were made for "Blade" and "Grip" and cut "humf_boots001"
short). The reference's base colour, "Metallic" and "Roughness" are not shown: these files have no such values, and
the colour at the place, the triangles and the texture's size stand there instead.
**Seen in the real window** (Aurora, 1500 x 900 and 1100 x 700, a sword alone and on a character of seven parts,
dark and light): one label on the sword, four on the character with lines that do not cross; Tab and the arrows;
a label opening the menu for its part; "Isolate part" and "Show all parts" from that menu (owed from the surface
menu's record); the list under "Inspect geometry" turning the labels on; a tool, Escape and another row taking them
away; the details' next, previous, chips, close-up sizes (the close-up drawn: 9 to 29 in 100 of its points lit),
the four actions each starting its tool at the place, folding and unfolding; the stage at rest writes nothing
(0 writes in 1.5 s); no error in the page. **Found by those runs and mended:** names cut short on a low stage (the
widths above); the right labels touching the tool column (52 from the edge); the keyboard lost when the details
were folded (it goes to the button that undoes it). **Not checked:** a model with more than six parts in the
picture at once; a model in motion while labelled; a touch screen.

**The stage's surface menu, built 2026-12-25 (`record/StageSurface.tsx`, `surfaceRules.ts`, `StageTools.tsx`,
`StageProbe.tsx` `from`; test `stageSurface.test.ts`; reference `viewport17.jsx:27-69`, `view.jsx:68-99`):**
Shift with a right press on a place of the model opens a menu beside it, with a mark on the place: "Magnify here"
(Z) opens the lens on that place at 2 x, "Inspect surface" (P) the probe with that place read already, "Measure
from here" (M) the ruler with its first point there, "Isolate part" (I) leaves the part alone where the model has
more than one; beside the model the menu is "View actions": Camera views, Lighting controls, Inspection tools
(the keyboard goes to the column). Both end with "Show all parts" while a part is hidden, "Frame model" (F) and
"Camera bookmarks" (B). Shift+F10 or the menu key with the keyboard on the stage asks for the middle of the
stage, and so does a button of the tool column, "Surface actions", which the reference has not: without it the
menu could only be found by knowing the press. The first line has the keyboard; the arrows and Tab go round,
Home and End to the ends, a letter runs its line, Escape closes it with the keyboard back on the stage; a press,
the wheel or the keyboard gone elsewhere closes it; another model closes it. A model that turns by itself
stands while the menu is open and turns again after. As in the reference it is not given while a tool, a list or
the turntable of the stage is in use or the tools are hidden. A right press without Shift is still the row's quick
tools, and one that slid the picture asks for nothing.
**Rulings:** the second line of the menu's head is the colour the part's texture holds at the place (the
reference names a material, which these files do not have); "Inspect surface" for the reference's "Inspect
material", for the same reason; "Frame model" does what F and the Frame button do (the reference's also ends
isolation: here "Show all parts" stands beside it for that); the bookmarks line is left out where a model has no
list of saved views. **Seen in the real window** (Aurora, 1500 x 900 and 1100 x 700, a one-handed sword): every
line above by the pointer and by its letter, but Isolate; the three ways to ask; the keyboard's path through the
lines; the refusal while the ruler is in use; the spin standing and turning again; on a stage 445 wide and 188
high the menu stood left of a place at the right edge, inside the stage; no error in the page. **Found by the
first run and mended:** the menu was measured while not yet seen, and what is not seen takes no keyboard: the
stage's keys ran under an open menu. It takes the keyboard once it is placed, and while it is open the stage's
keys do nothing but Escape. "Isolate part" and "Show all parts" from the menu, and the menu in the light theme,
were seen with the parts' labels on a character of seven parts (the record above). **Not checked in the window:**
a touch screen (the press needs Shift and the right button: the column's button is its way there).

**A row of the list dragged onto the open row, built 2026-12-25 (`table/rowDragRules.ts`, `rowDrag.ts`,
`RowDrop.tsx`, `TileView.tsx`, `lineup/LineupLayer.tsx`; tests `rowDrag.test.ts`):** the reference lets a row of
the list be taken by the pointer and let go on the open row (`studio9.jsx`, `studio12.jsx`). Here the same three
places show the moment the drag starts, all at once: over the model "Compare A with B", in a band at its foot "Add
both to Lineup", over Properties "Compare values" with the two rows' pictures and "Use selected values from B in
A". The place under the pointer is lit, the row's name follows the pointer, a line for screen readers says what
letting go will do, and Escape (or the pointer leaving the window) ends it with nothing done. Let go on the model:
the Lineup page as "Compare models", two slots A and B, B measured against A from the start, keys A and B for the
slots, "Lineup" to go to four slots and "Compare pair" there to come back to two. On the band: the Lineup with
both rows and the rows after them. On Properties: the studio's own "Compare items" with the open row first, where
values are given to it in one undo step. HTML drag and drop does not reach the page in the app (the window takes
dropped files), so the drag is followed by the pointer (`pointerDrag.ts`).
**Rulings:** a press no longer selects at once in the record view's list, or the dragged row would become the
open one: it selects when it is let go, and a drag that goes up or down the list selects a run of rows as before
(more down than across, by half again); the open row itself is not dragged; only the row's own table takes it (a
second area with another table does nothing); a drag that began before an undo or a step to another list ends
without a drop; where one of the two rows has no number of its own, or both have the same, "Compare items" says
so and does not open, so a value is never given to another row than the one named; over a table that cannot be
changed the Properties place says "See the values of B beside those of A" and "This table is read only".
**Since 2026-12-25 "Compare models" is a page of its own** (its record is below: "Compare models, the reference's
own page"); what is said above of two slots in the Lineup page is how it was first built.
**Not built of the reference:** "Compare values" as the reference's full page with two models and a wipe between
them; the row routes Shift and a press, Alt and a press, Shift C and Shift V (Shift and a press selects a run of
rows here). Without a drag the same is reached by selecting two rows and "Compare items…" in the row's menu, by
the rail's Lineup, by "Compare pair" in the Lineup, and by "Compare models" in the row's menu, the command list
and the key C on the model.
**Reviewed (react-reviewer, one round):** nothing critical or high; two medium and seven low, all mended (the
table check on the places, the two-number check, the drag ended by an undo, a press let go a pixel over the next
row, a run that reaches the row under the pointer at once, "Lineup" never off while the pair is read, the foot
naming the reference of the two, the places not drawn again with every move, the spoken line kept in the page,
the read-only words). **Seen in the real window before the review's mends** (Aurora, 1500 x 900 and 1100 x 700,
both themes): a plain press still opens a row; all three places at the start of a drag, the one under the pointer
lit, none over the list; Escape; each drop opening its window with the right rows (A Long Sword, B Noble Long
Sword; four slots; "9 of 52 values differ"); the keyboard back on the list after each; a drag down the list
selecting four rows; the open row not dragged; Shift, Ctrl and a double press as before; the table untouched.
**Not checked:** the window after the review's mends (tests and typecheck only), two areas with two tables, a
touch screen.

**Try edit in three steps, rebuilt 2026-12-25 (`record/TryEdit.tsx`, `trialStore.ts`, `trialRules.ts`,
`useNear.ts`, `table/RecordPanel.tsx`, `table/fieldWrite.ts`, `styles/studio.css` `.trial-*`,
`tests/ui/tryEdit.test.ts`; the reference's `Trial11`, studio11.jsx and studio11.css):** the one-press trial of
2026-12-24 under the model is replaced by the reference's own: "Try edit" on the strip (also Shift+E, and the
command "Try a value on the selected row before editing it") opens a pane that stands over Properties, the panel's
own content hidden under it, with "Preview", "1 of 3" and three track segments. *Step 1, "Try a change":* one
number of the row (every number of the row's form that is typed into a plain box, under the form's group names;
the one tried last in that table is offered first), a large box for the value with minus and plus beside it, a
scale to drag with a mark where the saved value stands, "Saved 5" and "+39 from 5", what the value would do in
words, and the three rows of the same kind whose value is nearest, each with its picture; a press on one tries
its value. Up and Down change the value by one, by ten with Shift. *Step 2, "Check the change":* the row with its
picture and id, Before and Proposed, the client, the file, and that the files are unchanged. *Step 3:* what
became of it ("Edit made", "Saved value restored", "Change reversed" when Undo took it back meanwhile, "Value
changed" when something else wrote the field), with "Done" and "Review changes" (the window's review of every
change). Nothing is written before step 2's button: the table stays without an edit and Properties keeps the
row's own value (seen). That button writes the one field as Properties writes it (`writeFieldNow`: the row read
anew, refused when another row stands there, when the rows moved or when the field no longer holds the value the
trial began on; one change that Undo takes back); a second press while the first is written does nothing. A value
the field does not take says why and cannot go on; neither can the value the row holds already; a field that
changed under the trial says so and offers "Reload current value"; a read-only file is tried on the same way and
written nowhere. Escape goes back from step 2 and closes from the others; Enter in the box goes on; the pane
closes when another row is selected or the table closes, and the keyboard goes back to where the trial was opened
from (the strip's button, else the list). The scale reaches twice the saved value and no less than the most any
row of the kind holds. The words: a required level says which levels would lose or gain the item ("Characters at
levels 5–43 would lose access"); a least or most attack says the range it makes; any other number says the saved
value and the difference; where the game's tooltip would differ, how many lines. Under the model the game's
tooltip with the tried value still stands beside the tooltip as the row is, the differing lines marked (the
studio's own addition; the reference shows its stat tiles there). The button is offered for every row that has a
form, also where the strip has Balance alone (a monster).
Seen in the real window (2026-12-25, one client, 1500 x 900, 1100 x 700, dark and light, beside the reference
page driven the same way, `evidence/try-edit-3-steps-2026-12-25/`): a sword's Required level 5 tried as 44 with
the table untouched, Up, Shift+Down, minus, the scale, a nearest row pressed, a word and 70000 refused with the
reason, the row's own value refused, step 2, Escape back, Enter forward, the edit made (table dirty, Properties
showing 44 after "Done", the keyboard on the strip's button), Shift+E on the model, the saved value put back in
three steps ("Restore saved"), Shift+E closing it, an Undo under an open trial ("This field changed…", reload),
another row ending it, the command, the narrow window (nothing cut), light theme, and a monster's Level. The
client's two files were the same size and time before and after. Contrast of the pane's words on its ground: 7.3
to 15.3 dark, 6.1 to 16.0 light. **Found and mended in that run:** in a development window the last step never
came after the edit was written (a "still on the page" mark that was cleared and never set again); the note
"This field changed" was raised by the trial's own write; "Unchanged" stood beside a value the row no longer
held; the keyboard was nowhere after "Reload current value".
**One independent review (one reviewer, read-only, 2026-12-25):** nothing critical; one serious point, a double
press on "Check change" made the edit with the review unread (the button under the pointer had become "Make the
edit"), and likewise a double press on "Back" cancelled the trial. Mended: a press within 350 ms of a step coming
is not taken for that step's button (seen in the real window: the double press stops at step 2 with the table
untouched). Four medium points, all mended: the trial could be closed from outside it while its edit waited its
turn, and the edit then landed without a word (now the pane's own close waits, and an edit written after the pane
is gone is said in a message); another record put at the row's place by a new order of the rows kept the typed
value (now the trial ends when the row's id, name or label is another); a number that left the row's form passed
its typed text to the number in its place (now the trial starts over on that one); a nearest row's value was cut
to this row's limits without a word (now tried as it is, and refused with the reason). Twelve small points, all
taken up (a 64-bit number cut to a made-up most; the lower of two attack numbers offered past their sum; "level 0"
said of characters, who start at 1; whole numbers past 2^53 and long fractions compared and shown rounded; step 3
saying "unsaved" after a save; a slow redraw read as "Change reversed", now waited for 3 s; Escape in the two
small notes; the keyboard after a nearest row is pressed; a field asked for from the strip while the trial hides
the fields, which now gives the fields back first; the reason an off button is off, now said under it when
pressed; the scale's value in words for a screen reader; the panel drawn anew with every key). Left as they are:
a fraction is tried to three places on the scale (the box takes any); a value past the scale's end stands at its
end on the scale; the reviewer's unconfirmed remark that a
table sorted by the tried field may move the row before step 3 is shown (not seen: the list here keeps the row).
The reviewer did not run the app; the real-window run is what exercised it, before and after the fixes.
**Rulings:** (1) the reference's "Create draft" is "Make the edit" and its "Draft created" is "Edit made": the
studio has no separate draft, an edit is an unsaved change of the open table that Undo takes back, and "Save to
change list" is its staging; so step 3 says "An unsaved edit of the open table" where the reference says "Local
change list", and "The client's files are unchanged" where it says "Archive unchanged". (2) Another row ends the
trial, as in the reference; the 2026-12-24 rule that it stayed on from row to row is withdrawn. (3) Shift+E is
taken only while the keyboard is on the model, or inside the pane outside its boxes: in a grid cell or a list it
is a letter. (4) "Closest saved values" is said only while the table has no unsaved edit; with one, the rows are
read as the table holds them and the heading is "Closest values". Up to 2,000 rows of the kind are read
(Balance's own limit). (5) The reference locks a field that is "staged"; nothing here is staged field by field,
so nothing is locked. (6) The pane's two cards are rounder than a panel (10 and 8, measured on the reference),
written in the stylesheet as the corner rule asks. **Open:** a field kept only in the row's bytes has nearest rows
only where the list carries a column for it (an item's attack does; others show none).

**The guided first edit from Home, built 2026-12-25 (`features/home/firstEdit.ts`, `firstDone.ts`, `guidedStart.ts`,
`FirstEditCard.tsx`, `Welcome.tsx`; the trial's guided mode in `record/TryEdit.tsx`, `trialRules.ts`,
`trialStore.ts`; `styles/home.css` `.home-first*`; `tests/ui/firstEdit.test.ts`):** the reference's first card
(`FirstEdit13`, `Crest13`) and its guided trial (`guided13`, `TrialSteps13`, `Receipt13`). On Home, a studio that has
made no edit yet shows "Your first edit" in the lit card's place: the client and file, an item's name, "Required
level" with the level now, a box with minus and plus holding the level to try (25, or 30 where the item is 25
already), one line saying who would lose or gain access, "Preview in editor", and "Nothing is written from here ·
Your files stay untouched"; beside the words the item's own model as a still picture, leant as the reference leans
its sword, over the reference's crest. "Preview in editor" opens the item among the others of its table with the
trial at step 1 on "Required level" and the tried level typed. The head's "Try an edit" and the command "Try a guided
edit on an item of this client" (Tools) start the same from anywhere. The guided trial is "Guided edit · n of 3" with
the steps named (Preview, Check, Edit; a done step ticked), "Your first edit" and "Try level N or choose your own.
Check the effect before making the edit." at step 1, a "Try level N" button in place of the closest-values list, and
at step 3 a receipt: what the edit is, and "Undo this edit · Ctrl Z" for as long as the table's next Undo is exactly
that edit, then "Try another value". Nothing is written before "Make the edit", and that writes one unsaved change
of the open table, as the trial always did.
**Seen in the real window** (runs f1 and f4 to f9, debug build, a disposable copy of an Episode 5 client, 1500 x 900
and 1100 x 700, dark and light; the two lists of places opened before answered empty inside the page for that
window, nothing on disk changed): the card with Long Sword, level 1, 25 to try and "Level 1–24 players would lose
access."; 999 and letters refused with "Enter a whole level from 0 to 255." and the button off, a press on it
putting the keyboard back in the box; Escape putting the level back with the keyboard kept; the arrows and the
minus button; "Continue working" beside the card and the card back; "Preview in editor" → step 1 with 25 typed and
"+24 from 1"; "Try level 25"; step 2 "1 → 25"; step 3 "Edit made", the list row at Lv 25, one unsaved edit; "Undo
this edit" → "Change reversed", the row at Lv 1, the table clean; "Try another value" → step 1 again; Home
afterwards with "Continue working" and no card; "Try an edit" from the head opening the same trial; Escape closing
it; no error in the page. Pictures beside the reference's (`?view=home&home=first`, and its three guided steps) are
in the private evidence folder.
**Review (one React reviewer, read-only): no critical or high finding; five medium and six small, all taken up:**
a press on "Try an edit" no longer pulls a user who went elsewhere while the items were read, and says it is
reading after 0.7 s; Home does not open the item table a second time after the user closed it, and keeps the level
typed when Home comes back; the card is not put under a pointer or a key that is in the column already (it stands
as a tab instead); an Undo that was refused leaves its button; an item is offered only where its own form has
"Required level"; "this edit" is offered for Undo only where the table moved by exactly that one change; the trial
opens only on the offered row and does not follow a user who chose another; a done step says "done" in words; an
edit made anywhere ends the first state; a recent list that could not be read never makes a studio "first". **A second review, by a fresh reviewer on the mended state: no critical or high finding; two medium and two small,
all taken up:** the guided start asks whether a value is being tried on the table before it selects the offered
row (selecting it ended the user's own trial and lost what they typed; now theirs stays, the table comes to the
front as it is, and a message says why); the keyboard goes to the step's title when "Undo this edit" leaves while
it holds the keyboard (Ctrl+Z or Ctrl+S pressed on it); "Review changes" waits out a double press as "Done" does;
a table that moved under the read is read once more before "no item has a level" is said. The reviewer found no
way to write without "Make the edit", and none for "Undo this edit" to take back anything but the guided edit. Its
open question, whether the card's model stays leant and filled after the window is resized, is answered by the
1100 x 700 picture: it does. Seen in the real window afterwards (run f10): Ctrl+Z with the keyboard on "Undo this
edit" leaves it on the step's title inside the pane; a value typed in a trial on another row is still there after
the guided command, with the message saying why.
**Rulings:** (1) "First" is a studio that remembers at most one place opened before, has a client in front and has
seen no edit: one flag in the window's own storage, set when a guided edit is written, when Home sees unsaved work
or a waiting change list, or when any open table turns unsaved. The card has no put-away button: "Continue working"
is the tab beside it. (2) No sample data: the item is the first row of the front client's own item table that has a
name, a whole level from 0 to 255 and "Required level" in its form. The reference's "Sample only" line is "Nothing
is written from here" here, since the item is the user's own. (3) Home reads that table as a tab behind (as the
client's Items page opens it) and writes nothing. (4) The model on the card is a picture: it does not turn and has
no button, since nothing in a picture can be pressed to stop it. (5) The words keep the studio's own ("Edit" for
the reference's "Draft", "Make the edit" for "Create draft"). (6) The guided start shows the item in its whole list;
the studio's other jumps to a row keep narrowing the list to it. (7) The reference's one "Try an edit" command is
two here: "Try edit" on the row in front, and the guided one for a client. (8) The right column's "Open a sample
source" is not built: "Open local" opens the same three kinds.
**Not seen in a window:** the card where the pointer is in the column as the item arrives (the tab instead of the
card); a refused Undo; a client whose first items have no level field; a second window sharing the flag.

**"Compare models", the reference's own page, built 2026-12-25 (`features/lineup/PairPage.tsx`, `pairRules.ts`,
`pairSide.ts`; `components/ModelViewport.tsx` `pose` and `setPose`; `features/record/RecordStage.tsx` `bare.eye`,
`onDraw`, `onModel`, `backdrop`; `styles/studio.css` `.pair-*`; tests `pairPage.test.ts`):** the reference's
`Pair9` (`studio9.jsx`) is a page with two models, A and B. It was two slots of the Lineup page before; it is a
page of its own now, under the title line. **The head:** "Linked" or "Independent" cameras (linked as it opens: a
drag, the wheel or a key on one model moves both; made linked again, the side in use becomes the view of both),
"Fit each" or "Same scale" (each model fitted to its own stage as it opens; at the same scale the smaller model is
drawn as much smaller as it is, and both still read 100%), "Reset both cameras", Material, Clay and Wireframe,
"Lineup" (these two with the rows next to them, four side by side) and Close. **Each side:** its letter in its own
colour (A blue, B teal, the reference's two colours in both themes), the row's name, number and kind, the client
it is read from, "Open in editor" (the row in its table, selected), the model on a backdrop of its side's colour,
its file's name and its zoom in percent; while it is turned, the turn round and up in degrees. Between the two,
"Swap models": the rows change sides, each with its view, and the side in use goes with them. **The keys of a
model:** the arrows turn it by 5 degrees (15 with Shift), plus and minus zoom by a tenth between 45% and 400%, 0
puts the view back. **Properties:** every number both rows have (level, attack, bonuses, prices, slots, endurance;
a monster's level, HP and speed), a bar for A and a bar for B by the larger of the two, B less A beside the name,
"N different" to show only the numbers that differ (the key D too), and "Values match" with "Show every value"
where none does. **The client of a side:** with more than one client open, a side can be the same record (by its
number) as another client has it; that client's table opens behind the one in front, and "Lineup" then says why it
is off (it stands rows of one table). **The strip at the foot:** the rows around the side in use, or the ones the
words find; a press loads a row into the side "Load A" or "Load B" names, a card can be dragged onto either model
(the model it is over is ringed in its colour and the card's name follows the pointer with the side's letter),
Enter in the search loads the first row found, Escape takes the words away first and closes the page second, and
Left, Right, Home and End go along the cards. **The ways in:** the key C while the keyboard is on a row's model,
"Compare models" in a row's menu (after "Open model") and in the command list (Tools), a row dropped on the open
row's model, and "Compare pair" in the Lineup. With one row chosen, B is the row compared last in that table, else
the next row with a name of its own. The page reads rows and writes nothing.
**Seen in the real window** (runs p2 and p4, debug build, disposable copies of two Episode 5 clients, 1500 x 900
and 1100 x 700, dark and light, beside the reference's pictures of the same page): opened by C, by the row's menu
and by the command; a drag on A turned B with it and the turn was said ("75° · 30°"); the wheel on B zoomed both
(145% and 145%); independent, a drag and the wheel on A left B as it was (113% and 145%); linked again, B took A's
view (113% and 113%); "Reset both cameras" gave 100% and 100%; the arrows, Shift with an arrow, plus, minus and 0
did what they say; a dagger and a two-handed sword each filled its stage, and at the same scale the dagger stood
at about three fifths of the sword's height with both at 100%; "2 different" left two of eight numbers, and D brought the
rest back; a card pressed went into A, a search with Enter into B, Escape emptied the search and left the page
open; End, Left and Home moved along sixty cards; a card dragged onto A ringed A, said "Murmur's Dagger → A" and
loaded it; "Swap models" changed the rows, the side in use and the signs of the differences; "Lineup" showed the
two with two more rows, and "Compare pair" there came back; with a second client opened, B became the same sword
of that client, the tab in front stayed where it was, and "Lineup" was off with its reason; Escape closed the page
with the keyboard back on the model; both tables unchanged (not unsaved, revision 0); no error in the console.
**Rulings:** (1) The models stand as the record view stands them (upright, on the stage's own floor with their
shadow); the reference's leaning swords on a ringed disc are its sample art. (2) The strip's cards show the game's
own item icons; the reference draws a small model on each, which sixty cards at once would make sixty models to
read. (3) The key C is taken on the model only, where Q and Shift+E are: in the list of rows a letter stays a
letter. Shift and a press stays "select a run of rows". (4) The page stands under the title line with "Studio" to
go back, as the Lineup does; the reference covers the whole window. (5) The light theme's two backdrops are this
studio's own (white into a pale blue, white into a pale teal): the reference's light page was pictured, not
measured. (6) An equal number shows no difference sign (as the reference), and "the same" is read out. (7) The
foot of Properties says "B minus A · Edits included" for the reference's "Includes drafts". (8) A model that is
turned by a drag and one turned by the arrows read as one angle (the camera gone round is the model turned the
other way).
**Review (one React reviewer, read-only): no critical finding; one high, six medium, eight small.** Taken in and
seen in the window (run p5): the strip's cards are the ones read for this list and these words, so Enter pressed
before the answer loads the row that answer finds, never one of the list before (high); an answer that took its
time (another client's table) is dropped where its side was given another row meanwhile; a double press on a model
is the page's own reset, which keeps the scale and starts no turning (a stage that hides its turn button no longer
turns on a double press: the Home card's as well); the scale reckons with a stage made lower by its "Worn by" bar;
a card's press holds the pointer from the start, a press that ended unheard clears its name, and the window ends a
drag whose card left the strip; the strip is one stop for Tab, at the card the keyboard was on; "Reset both
cameras" with linked cameras gives both the view of the side in use; plus and minus never pull back a view the
wheel took past an end; the strip's keys leave Ctrl, Alt and the Windows key alone; a button that takes itself
away hands the keyboard on; a finger can push the strip sideways. **Left as they are:** a view kept for a swapped
row can go to the model that stood there before where that model is drawn again after a read error; a side that
loses its model keeps its last percent; the camera's glide after a flick can leave a reset a hair off.
**Not built of the reference's three surfaces:** Home's "Compare equipment" window and "Reference B" inside the
model viewer (its key B). **Not seen in a window:** a row without a model on one side; a monster pair; a side's
client select refused (a client without that table, or without that record); the page while a table is closed
under it.

**The page's two cameras as a hook, 2026-12-26 (`lineup/usePairCameras.ts`; `tests/ui/pairPage.test.ts`):** the
linked and independent cameras, the shared scale and the page's own reset moved out of `PairPage.tsx` into one hook,
so "Compare values" below turns its two models by the same code. The page keeps what is its own (which rows stand on
the sides, the swap, the side in use). Nothing changed for the eye: the page was run again in the real window (runs
q1, q2) with the same results as before the move; one reviewer, no finding.

**"Compare values", the reference's own page, built 2026-12-26 (`record/ValuesPage.tsx`, `valuesRules.ts`,
`compareRead.ts`; `tests/ui/valuesPage.test.ts`, `valuesRules.test.ts`):** the reference's full page for taking
values from another record. The current row stands at the left and a reference row of the same list at the right,
each with its model; beside them every value the two hold, the differing ones first. **Pair** stands the models
side by side with linked cameras and a shared scale; **Wipe** (W) draws one over the other with a divider that is
dragged, moved by the arrows (Shift for ten), sent to an end by Home and End and centred by a double press or
"Center comparison". Material, Clay and Wireframe change both. A value pointed at or ticked is drawn large under
the models, the current one against the reference's, with their difference. The reference is chosen from a list
(an item's: the items of its type; any other list's: the rows around it) or stepped with the two arrows; choosing
another clears the ticks. "Show equal values" lists what the two share as well. Ticked values go to "Review", which
shows them alone as Current and Proposed; "Apply to table" writes them into the current row as ONE change through
the table's own run, so Undo takes them all back, the table's rules refuse what they refuse, and nothing is written
to the file before Save. **Every refusal of the older window is kept** (the rules are the same code,
`compareRows.ts` `takeValue` and `takeMany`): an identity field, a read-only column, a read-only table, an equal
value, and a row or reference that changed after the review (the page says so and asks for the review again). A
second item with the current one's number is refused as the page opens. **Ways in:** Shift+V while the model has
the keyboard, "Compare values" in a row's menu and in the command list, and a row dropped on Properties (the open
row is Current, the dropped one the reference); with one row chosen the reference is the next row that has a model.
**The older window stays in reach:** "Full comparison…" on the page opens it with the two rows (more rows, another
client, the database), and lists the page does not take (skills with their levels, action lists, lists without
models, more than two rows) open it as before.
**Seen in the real window** (runs v3 to v5, debug build, a disposable copy of an Episode 5 client, 1500 x 900 and
1100 x 700, dark and light, beside the reference's pictures): the page's measures at both sizes with nothing outside
the window (head 57, the two name blocks 540 x 100, the models' place 1080 x 594, the foot 68, the column 420; low:
48, 81, 52 and 338); a drag on one model turned both and a wheel zoomed both; the divider at 39, 4, 96, 59 and back
at 50 percent; Clay and Wireframe; the arrows and the list changed the reference and cleared the ticks; Review
showed the three ticked lines alone; Escape came back with the ticks kept; "Apply to table" left the table unsaved
with one step, closed the page with the keyboard back on the model and said "3 values of Long Sword: now as Worship
Bastard Sword has them. Undo takes them all back."; opened again with the same reference none of the three differed
any more; Ctrl+Z put all three back (18 differing lines as before); every way in, the menu at the low size as well;
"Full comparison…" opened the older window with the two rows; Tab from the heading went into the column and
Shift+Tab to "Close comparison"; the table as it was at the end (not unsaved); no error in the console.
**Rulings:** (1) The page stands under the title line with "Studio" to go back, as "Compare models" does; the
reference covers the whole window. (2) Every field of the record's form is listed, words as well as numbers; the
reference lists a fixed handful of numbers. (3) "Apply to table" and "Check the change" for the reference's "Apply
to drafts"; no "Draft" or "Staged" reasons, which this studio has no state for. (4) The head says the client and
the file where the reference says client, episode and a tag. (5) The models stand on the stage's own floor, without
the reference's ringed disc, and the light theme's backdrops are the studio's own, as on "Compare models". (6)
"Full comparison…" is the studio's addition: the way to the older window. (7) The reference's guard against a
lowest attack over the highest cannot arise: the record stores the lowest attack and a spread. (8) The line shown
under the models before anything is pointed at is the first number that can be taken.
**Review (one React reviewer, read-only): no critical or high finding; two medium, six small, all taken in** and
seen in run v5: a value ticked after the review can never be written without being shown (the review is asked for
again); two items of one number cannot make "Current" another row; a page closed while its write is on the way
closes nothing afterwards and never says "changed" of its own write; a reference that left the list reads "No
reference"; the values under the models are not read out at every move of the pointer; Tab from the heading.
**A fact of the window found on the way:** in WebView2 159 `Element.scrollTo()` answers with a promise, so an effect
written as an arrow that returns it ends the page with "destroy is not a function"; the page's effect sets
`scrollTop` and a test forbids the other form. **Not seen in a window:** a read-only table (the ticks are off by
the rules, pinned by tests); the refusal of a second item with the same number; a reference taken from the list
while the page is open; a monster pair.

**Short numbers beside each other in Properties, built 2026-12-24 (late night; `table/recordForm.ts` `laidOut`,
`table/FormGroups.tsx`, `tests/ui/panelForm.test.ts`):** as the reference lays "Min attack | Max attack" and
"STR | DEX | REC", two neighbouring plain numbers stand on one line and three or more under names of up to three
letters stand three to a line. Only neighbours are put together and nothing leaves its place, so the order is the
form's own and Tab walks it as before. A number keeps a line of its own when something is said under it (a name
for the number, the other place of the row that holds it, an action, the words for zero), when its name is longer
than twelve letters, and when it is no plain box (a choice, a model, a colour, a grade). Where the panel is
narrower than 340 inside (the 1100-wide window), every field is one to a line again with its box where the others
have theirs. Seen in the real window on an item at 1500 x 900 (Reach | Defense, Resistance | Absorption, the nine
bonuses in three lines, Lapis slots | Endurance, Item set | Drop group; nothing cut, nothing wider than the panel)
and at 1100 x 700 (one to a line, boxes aligned); a value typed into the second of a pair and Enter wrote that
field alone, Tab went from the first of a pair to the second, Undo took it back. **Ruling:** "Attack" and "Attack
spread" stay one to a line: the second name is thirteen letters, and beside it a five-figure number would be cut
at the panel's usual width. A monster's and the other types' forms follow the same rule and were not looked at.

**"Edits" in the Properties head, built 2026-12-25 (`table/useSavedFields.ts`, `recordForm.ts` `savedDiffers`,
`savedColumns`, `onlyFields`, `savedWords`, `FormGroups.tsx`, `RecordPanel.tsx`; `tests/ui/panelForm.test.ts`):**
the reference's "Edits 0" counts fields staged and not yet written. The studio writes a value at once, so its
count is of the selected row's fields that are not as the table was last saved: the form's fields and the columns
outside the form, read from the table's own account of the saved row and again after every edit, only while the
table has unsaved edits. Each such field has a dot beside its name (its hint says the saved value, a screen reader
hears it) and nothing in the form moves. Pressed, "Edits N" shows those fields alone, every group open, each one
to a line with "Saved: 5" in the field's own words (a choice's name, Yes or No) and "Put back", which writes the
saved value as one change that Undo takes back; pressed again, every field is there again. "Edits 0" is off with
its reason (no unsaved edits, or the edits are on other rows), "New row" for a row added since the save, and a row
whose saved values cannot be read says why. Seen in the real window on an item: five edits (a number, a number of a
pair, a number of three on a line, a class, a choice) counted as 5 with five dots; the Edits view with four saved
lines and the class; Put back on Level (5 again, count 4); every field again; another row "Edits 0", the edited
row 4 again; six Undos back to "Edits 0"; the head whole at 1100 x 700. **Measured:** one read of the saved row
of the 16,949-row item table took 77 to 78 ms in the debug build (five in a row); it is asked for 180 ms after the
selection rests, so walking the list with the arrows asks for none on the way. **Limits:** in the view of every
column under its own name, a change inside a list of the row (an item's 134-byte record) is not counted, since the
column's own text does not change; columns outside the form show the saved value but have no "Put back".

**The line under Properties (2026-12-25; `table/RowFooter.tsx`, `recordForm.ts` `rowFooter`,
`tests/ui/panelForm.test.ts`):** the reference's record footer (studio15.jsx:45-53) and the head of its changes
view (studio3.jsx:183). While the selected row is not as its table was last saved, a line of 40 stands under the
fields: at the left "2 unsaved · Item.SData" (a row with no saved values says "New row"), which shows the edited
fields alone when pressed, as the head's "Edits 2" does, and is "Properties" with an arrow back from there; at the
right the save. **Ruling:** the reference stages the record's fields there ("Stage 2 fields", "Unstage", "Fix 1
issue", "Held back"). The studio's value is in the table at once and a value it cannot hold is refused as it is
typed, so there is nothing held back or to fix, and the step is the table's own save, the head's very one: "Save to
change list", or "Save file" for a table opened from the disk. It saves every unsaved edit of the table, not this
row's alone, and its hint says so. A row as it was saved has no line. Off (the table is busy; every field put
back while the view is open) the save keeps the keyboard and says why.
*Seen in the real window* (Aurora, dark and light, 1500 x 900 and 1100 x 700): no line on a row as saved; one
field typed, then two, counted as the head counts them; the edited fields alone and back, the keyboard staying on
the line; no line on another row and the line again on the edited one; at the panel's narrowest (320) the count
alone beside the save, nothing cut; the words at 12 to 1 on the dark line and 7.2 on the light one, the save at
6.7 and 5.8. Saved from the line with Tab and Enter: the table went to the client's change list (the status line
"1 waiting", the client's own files untouched on the disk), the line went, and the keyboard was on the head's
"Edits 0". **Found there and fixed:** the first build let the line empty itself, and the keyboard was on nothing
by the time it could be handed on; the panel now takes the line out whole, and it hands the keyboard on as it
goes. **Reviewed (one reviewer, read only):** nothing critical or high; two medium and five low, all taken in.
The left side is one button in every state (a new row's says there is nothing to show alone), so the keyboard is
never on something swapped away, and it says what a press does and whether the view is on; the save's hint names
everything the save writes, as the head's does (the file of texts beside a table, a server map's client half);
where the head's "Edits" went with the row the list of rows takes the keyboard; the table's name is still read
out at the narrowest panel; walking from one edited row to the next keeps the line's place while the next row's
saved values are read (seen: never gone between two edited rows); the field being typed in stays in sight when
the line comes. The reviewer's question beside the change, whether a fast second press could start a second save:
the store runs one save of a table at a time (`stores/app.ts` `saveOnce`). **Not taken:** the reference's short
fade as the line comes.

**The star: a row pinned from its head, its list, its menu and the toolbar, built 2026-12-25 (`lib/pins.ts`
`pinsOfList`, `isPinnedRow`, `pinnedFilter`; `lib/pinMake.ts`; `features/record/RowStar.tsx`, `usePinnedRows.ts`,
`pinnedRows.ts`; `tests/ui/rowStar.test.ts`):** the reference has a star beside the record's name, a star on a
starred row of the list and "Favorites only" in the list's head. The studio had the thing itself already: a
pinned record (Quick Edit's "Pinned"), kept in one store. The star is that pin, with no second store: the star
beside the name pins the row or lets it go; a pinned row has a small star in the record view's list and on its
tile; the toolbar's star, with the count, shows the list's pinned rows alone as one more condition of the filter
(a "Pinned rows" chip that follows the pins: a row let go leaves the list, and the last one let go shows every
row again); the row's menu has "Pin or unpin this row" and the commands have the same for the selected row. A
pin made in Quick Edit shows on the stars at once, and the other way round. A pin is of its own client and
file: the same file of another open client has its own stars. **Rulings:** the reference's Ctrl+D is not bound
(the command has no key); where a list's rows are known by their place (monsters) a row is pinned by its place
and name together, the star works, and the toolbar's star is off with its reason, since no filter asks for a
place; a row with nothing that finds it again cannot be pinned and says so. **The grid's star (built later on 2026-12-25;
`table/Grid.tsx`, `GridRow.tsx`):** a pinned row has the same small star after its name in the grid (the
reference's grid.jsx:201), in the row's own head, which stays in place when the table scrolls sideways; seen in
the real window on a row pinned from the record view's head, and gone from the list once the pin was let go.
Pinning is still by the toolbar's star, the row's menu and the command there: the grid's star is a mark, not a button. Making a pin is apart from
opening one (`pinMake.ts`, `openPin.ts`), so the star loads none of the code that opens clients. Seen in the
real window: two items pinned from the head (stars on both rows, the count 2), the pinned rows alone (2 of
16,949, the chip in the quick bar), one let go while the filter was on (1 row), every row again, the last one
let go with the filter on (every row, no empty list), the menu's entry and the command (each said what it did),
a pin made by the store's own call heard by the star, the toolbar whole at 1100 x 700; a monster pinned and let
go (kept by place 2 and its name; the row beside it has no star; the toolbar's star off with its reason); from
the grid, the toolbar's star showing 1 of 16,949 and every row again.

**Review of the star (2026-12-25; one reviewer, React, given the files and the goal only):** 0 critical, 0 high,
1 medium, 6 low, all fixed. Medium: a moment after another list of the same table was opened, the toolbar's star
read the list before's head against the new list's conditions and could take "Pinned rows" away; it now takes the
head only when it is the shown list's (`Toolbar.tsx`, `useViews.ts` `path`). Low: where the game takes the first
or last row with a number, rows that share it share the pin, which the star now says; the menu's entry sets the
row it reads against the row the menu showed and pins nothing when another stands there; the "Pinned rows"
condition stands first, so the last condition on an item's key stays the kind's (`record/names.ts`); which rows
are pinned is no change to a saved view (`views.ts` `unnamed`); the two buttons keep one name and say their
state by being pressed; the list's mark stands outside the text that is cut. Seen in the window after it: a kind
chosen and the pinned rows alone together (2 of 16,949, both conditions shown, neither mark cut), the kind alone
again (9,180 of 16,949). The fix for another list of the same table is covered by its test and not by a window
run.

**A dot on a row with unsaved changes, and "Unsaved" in the record's head, built 2026-12-25
(`table/changedRows.ts`, `useChangedRows.ts`, `TileView.tsx`, `RecordCentre.tsx`; `tests/ui/changedRows.test.ts`):**
the reference's draft dot and draft chip. In the record view's list and on a tile, a row that holds a change
since the last save has a dot after its name, read from the table's own list of changes a moment after every
change and only while the table has any; the head says "Unsaved" under the selected row's name ("New" for a row
added since the save), from what Properties counted. Once rows were added or removed since the read, no row is
marked until the changes are read again, so a dot never stands on a neighbour. Seen in the window: one item
edited (its row dotted, the head "Unsaved" with "1 field of this row is not as last saved"), a second one (two
dots), two Undos (no dot, no chip). **Measured:** one read of the changes of the 16,949-row item table took 83
to 87 ms in the debug build. **Limits:** past 4,000 changes a row without a dot may hold one too; the grid's
rows carry no dot (the grid marks the changed cells themselves).

**Review of the work after test build "l" (2026-12-25; one reviewer, React, given the files and the goal only):**
1 critical, 0 high, 1 medium, 3 low, all fixed and the fixes seen in the real window. Critical: the "Edits" view
went back to every field while the saved row was read again after each edit, so a field could leave the panel
while it held the keyboard and typed text. Now what was known of the row stands while it is read again
(`useSavedFields.ts`); the view holds the fields it opened with and takes in those changed meanwhile, so none
leaves it under the keyboard, and another row shows every field again (`RecordPanel.tsx` `only`); how a group's
fields stand is settled when the row is first drawn and kept while it is shown (`FormGroups.tsx` `laidKept`); and
a field that went away with typed text has it written or said when the next field begins (`begin`). Medium: "Put
back" took its own line away and the keyboard fell to the page; the line and the button now stay, the line says
"As saved" and the button is off. Low: one Escape closed Capture's window and left the wide stage too; a Capture
asked for one row could open on another (it is keyed by its row now); the side keys acted with no model drawn.
Seen in the window: typing in one changed field and pressing straight into the next keeps the second field's
keyboard and text, both written; Put back by the keyboard leaves the keyboard on the button and a second Enter
writes nothing; the same on a row opened while the view was on; seven Undos back to a clean table; Escape twice
over the wide stage closes first the window, then the stage.

**Reviews of this stretch (2026-12-24, late night; two reviewers, each given the files and the rules alone):**
the backend reads (a texture's small picture, the saved row): nothing critical or serious; two medium (a list
inside a row could answer with the row at the same place, now answered with none and tested; a picture stored
with one level only went to the page whole, now halved in the host until one more halving would be too small,
tested) and four small (the size asked for is bounded; a saved row's list that cannot be read is an error, never
a row drawn without it; the "no saved values" words also name a row put back; reading the saved row copies the
table once per edit while it is shown, left as it is and not measured slow). The page (the strip, the trial, a
file's quick look): nothing critical; one serious (a tried value that could not be written went unsaid when the
row was left in that moment: now a message that stays, with the row and the text), two medium (the "is now" line
stayed after Undo; a second press could land before the row was drawn again) and eight small (an error of the row
before, the saved row drawn while the next row is read, Show saved coming back unasked after a save, the box
typed into while the next row is read, the keyboard lost when the button went off, the read-only reason only on
hover, Alpha forgotten from file to file, another file's bytes for a frame); all mended. **Found by the
real-window run, not by a reviewer or a test:** two Enter presses arriving in one moment wrote the tried value
twice (two undo steps); the trial now knows at once that a write is under way, and the run shows one step.

**The head over the stage and the stage's tools, built 2026-12-24 (`table/RecordCentre.tsx`, `record/StageTools.tsx`,
`record/stageDisplay.ts`, `ModelViewport.tsx` `face`):** the head of a row carries the reference's ways to see it.
Details is the view itself; Workshop opens what the row draws in the model editor (the table's own F6); Grid shows
the row in the table's grid; Compare opens the row with its number in the other open clients (off, with the reason,
while one client is open); Links opens what uses the row, what it uses and what a change reaches; the last button
opens the row's menu under itself (Alt+.). None is a second implementation: each calls what the menu and the keys
already call. Over the stage: the side the model is seen from (front, three quarters, side, back, top; the turning
stops), Display (without textures, wireframe, ground grid and axes, both sides; "As the game draws it" puts all
back; only the view changes), Parts (each of the model's meshes shown or hidden, the one pointed at tinted), a
fit of the camera, the stage over the whole window (Escape returns), and the model's file as a button into its
editor. Under 700 px of centre the head's words give way to their pictures; under 560 the tools' do. Seen in the
real window at 1500 x 900 and 1100 x 700 with two clients open: every button pressed and its result read (the
model's tab, the grid on the same row, the window on "In other clients", the menu under its button, each side, each
display, a part hidden and shown, Escape giving the focus back to the list's button, the whole-window stage and back).

**Studio and Capture over the stage, built 2026-12-25 (`components/stageStudio.ts`, `stage.ts`,
`ModelViewport.tsx` `studio`, `record/StageTools.tsx`, `RecordStage.tsx`, `legacy/IconFromModel.tsx` `button`,
`tests/ui/stageStudio.test.ts`):** "Studio" between the side and Display is how the stage is lit: Studio (as the
stage opens), Rim (lit from behind) and Even (the same light from every side, no shadow: the texture's colours as
painted), a Brightness from 50 to 175 %, and "As the stage opens". They are the stage's own three lamps and room
light set by other numbers; with no choice made the numbers are the ones the stage always had (tested), and only
the record view's stage is given the choice (the Lineup, the panel's small stage, the model editor and the World
Editor's asset preview pass none and are lit as before). The choice is kept from row to row until the studio is
closed. "Capture" beside Parts is the reference's "Capture icon from model": the row's icon made from the view as
it is turned now, by the model editor's own question and its one change of the icon sheet in the client's change
list (`IconFromModel`, unchanged but for a button the caller may draw and the question drawn over the whole window
when asked from the stage). It is there only where the table's rows have an icon, and says why not while the stage
draws a model that is being tried in the picker or a weapon skin's. Seen in the real window: the list and each
arrangement (pictures side by side), Brightness 150 %, the light kept on the next row, the reset; Capture asking
with the picture and the icon as it is now and the other rows that show it, Cancel changing nothing with the
keyboard back on the button, "Put it in the change list" answering "Icon 2 is the model's picture now, 32x32" with
one change waiting and no file of the client touched; off with its reason while a model is tried, back after
Escape; no Capture on a monster; nothing wider than the window. **Rulings:** the reference's Gallery and Rim are
painted reflections in its own shader, with a strip to turn; the studio arranges the lamps it has and adds no
shader, so its names are Studio, Rim and Even. The reference's capture rig (pose, backdrop, crest, guides) was not
built then; it is now: see "Icon capture" above, which "Capture" opens in the place of the plain question.

**Zoom and ground at the stage's lower left, built 2026-12-25 (`ModelViewport.tsx` `onZoom` and the handle's
`zoomTo`, `record/stageDisplay.ts` `zoomStep`, `StageTools.tsx`):** how near the camera is, in percent of where a
fit puts it, between a step further and a step nearer (25 to 400 %, each off at its end with the reason), a press
on the number going back to 100 %, and beside them the ground grid's switch (the same choice as in Display, whose
count follows). The wheel moves the number as it moves the camera. A viewport that is not asked tells nothing and
is as it was. The hint beside it gives way where the stage is narrower than 700. Seen in the real window: 100,
110, 125 by the button, 111 after the wheel, back to 100 by the number, 90, 25 with "further" off, 400 with
"closer" off, the grid on and off with Display saying 1 and nothing again, each by Enter as well, 100 on the next
row, and the group clear of the model's file at 1100 x 700. The reference's axes cube, turning switch and turntable were added the same
day: see "The stage's axes, turntable and tool column" above.

**Single keys on the stage, built 2026-12-25 (`stageDisplay.ts` `stageKey`, `StageTools.tsx`, `RecordStage.tsx`):**
pressed, the record view's stage has the keyboard (at first it was no Tab stop, every key having its button; since
the arrows go round the model, 2026-12-25, it is one, with a name and a thin ring), and then 1 to 5
choose the side in the list's order, F frames the model, + and - step nearer and further, 0 is 100 %, G the ground
grid. Never with Ctrl, Alt or the Windows key, never while text is composed, and never from a button, a list, a
box or a question of the stage, which keep their own keys; the side list shows its numbers and says the rest, and
each button's hint names its key. Seen in the real window: nothing before the stage is pressed; then 3 (Side), 5
(Top), 6 (nothing), F (Front), + and = (110, 125), - (110), 0 (100), G on and off, Ctrl+G nothing; "g3f" typed
into the field search stayed in the box and moved nothing; 3 on one of the stage's buttons did nothing. **Not
built:** the reference's I (one part alone) and H (hide): the stage has no part chosen by a press on it; parts are
shown and hidden in the Parts list.

**Properties against the reference, found open on 2026-12-25 (the owner set the reference's panel beside the
window; these had not been listed):** the head (the panel's icon and menu, "Edits" with its icon, the review
button, "Find" as a button, the close button); the groups' names, order and icons with the arrow at the right
(General, Requirements, Combat, Stat bonuses, Economy and sockets, Appearance); numbers at the right of their
boxes; a unit after a value; the least and most attack side by side; the classes as six buttons; "Try a loadout"
with "Eligible". The reference's demo names are taken only where the game's file has that field.

**Properties as the reference has it (2026-12-25; `table/RecordPanel.tsx`, `FormGroups.tsx`, `recordForm.ts`,
`record/item.ts`, `form.ts`; seen in the real window at 1500 by 900, 1100 by 700 and with the panel 320 wide).**
*The head:* the panel's icon and name as a menu (all properties, My fields, one group alone with "before", "next"
and "all again" beside it, every column as the table stores it), "Edits N", My fields, "Find" (the field search
is put away until it is pressed or Ctrl+Shift+F; Escape clears it, then puts it away, and the list has the
keyboard again), close or open every group, and the full editor as an icon. Ctrl+Shift+F had been a name on the
command only: it has its own listener now and the grid's Ctrl+F leaves it alone (`isFindKey`, `table/keys.ts`).
*The groups:* General, Requirements, Combat, Stat bonuses, Economy & sockets, Appearance with the reference's
icons, the arrow at the right; then the fields the reference does not have under Use, Sets and drops and Inside
values (closed). Numbers stand at the right of their boxes, a price says "gold" inside its box, and the classes
are six buttons that say the name the row's own side has for each class. Alt with a press on a group's name
shows it alone. *Min attack and Max attack* side by side: the item stores its lowest attack and how far the
highest is above it (the game's tooltip adds them), so "Max attack" shows and takes the sum and writes the
spread, and "Min attack" keeps the highest where it is by shrinking the spread in the same change. A lowest
above the highest, or a highest under the lowest, is refused with the other number named, and nothing changes.
The comparison table, "give this value" and the Balance chart's dot keep working on the two stored numbers
("Min attack" and "Attack spread", `storedField`), each writing only its own place. *A changed number* shows what
it was saved as inside its box ("19 →") where both fit whole. *A number's name dragged sideways* changes it, a
step for every 4 pixels, ten at a time with Shift, as one change when the drag ends; a press that does not move
changes nothing. *Try a loadout* (`record/loadout.ts`, `table/LoadoutDock.tsx`): a test character (race, class,
mode, level; the one the saved row fits until changed, kept until the studio is closed) against the row's own
level, faction, mode and classes, saved and current beside each other, each reason a button that goes to its
field, and the six numbers the reference lists with their change. Its line says "Eligible", "Restricted" or
"Lv 1 → 5", amber when the edit keeps out who could use the saved row. *My fields* (`table/myFields.ts`,
`MyFieldsDialog.tsx`): the fields a person chose, alone and in their order; a right-click on its button or
"Customize" chooses and orders them, any field of the form; kept by the kind of row on this PC. It starts as the
reference's six. **Rulings:** the game's own check of who may wear an item was not read from the client, so the
dock says its verdict is read from the row's own values; "Level" is named "Required level"; Reach and Endurance
keep the game's names (the reference's "Range 2 m" and "Durability" are demo names, and no unit is proven); the
row's kind stays in its head and is no line of the form; the old value is not drawn in a box too narrow for both
numbers. **A fault found on the way:** a field asked into the middle of the view could push the whole workspace
up under the title bar, because a hidden-overflow box still scrolls; the workspace clips now (`App.tsx`).
**The loadout's bars (2026-12-25; `record/loadout.ts` `peerTops`, `meterOf`, `table/usePeerTops.ts`):** under each
number of the open dock a bar says where the row stands among the rows of its kind: from 0 to the highest of them,
grey as saved and blue as it is now. The rows are the ones Balance reads (an item's own type, the first 2,000, a
"???" row left out), read only while the dock is open and again after an edit; the line under the table says how
many were read, and a read that fails is said there with no bars drawn. Seen in the window: 255 one-handed swords
(attack to 426, price to 3,566,900), a helmet with its own four numbers, an edit moving the blue bar alone.
**Narrow windows, found in the same pictures (2026-12-25):** the head of Properties keeps its name whole beside
"Edits 12" at 394, and under 360 the count and Find are their icons alone; the strip under the model no longer
lets "Balance" lie under "Models" (its tabs never shrink; a tab not chosen and "Models" are icons under 420 and
480); and a table's row of filters counts the quick filters as they are drawn (`quick.ts` `leastWidth`), so with
a kind that has filters of its own (Armor: Type, Class, Faction) nothing lies over its neighbour or leaves the
window: the search box gives way first, "Database" is its icon under 1200, and what still does not fit (View,
Columns, the view switch) goes together to a second line at the right while the kinds keep their place. Measured
at 1920, 1500, 1440 (one line) and 1280, 1100, 1024 (two) for All, Weapons, Armor and Lapis: no control over
another, none outside the window. Before, "Names" lay under "View" from 1500 down and the view switch was partly
outside the window at 1100 and 1024.
**The file in the head, the numbers in Game preview, Recovery (2026-12-25):**
*Show in Files.* The reference's head names the row's file as a button ("Reveal in Content Browser", Ctrl+Alt+R).
Here it is the command `file.show` ("Show this table's file in its client's Files", Go menu, Ctrl+Alt+R, also in
the search of commands): the client's tab comes to the front on Files, in the file's folder, with the file chosen
and in view (`railGo.ts` `showTableFile`, `fileShow.ts`, `ClientTree.tsx`). Rulings: "Show in Files", because the
page is called Files here and there is no Content Browser; the button says the file's name alone and its tooltip
the whole path; a table opened from a file on the disk has no client page, so it has its name only and the command
says why; a closed client tab is said, never opened in passing. The key does nothing while a text box, a list of
choices or a dialog has the keyboard, nor with AltGr. Where the head's line has no room (beside "Unsaved" under
900 of the model's width, else under 740) the button is its folder alone; under 620 it is left to its key.
*The numbers beside the tooltip.* The reference draws six tiles beside the tooltip (Attack, Speed, Strength,
Required level, Durability, Lapis slots), each a way to its field. Here they are the row's own fields under the
form's own names, and only those the row holds (`record/readout.ts`): Attack (lowest – highest), Defense,
Resistance, Attack speed, each bonus the row gives with its sign, Required level, Endurance, Lapis slots. A press
or Enter shows the field in Properties and puts the keyboard in it (`pinStore.ts` `askField`). An edited number
is outlined and says how far it moved, or what it was. Rulings: the form's names, not the sample's ("Endurance",
since the client's own word for it is not known to be "Durability"); a helmet says its defense where the sample's
sword says its attack; no tile for a number the row does not have. While the next row is being read, and in the
large view, there are none.
*Recovery.* The reference's status line has "Recovery on" and "N drafts · M staged". Here the two counts were
there already under this studio's names ("N unsaved", "N waiting": a draft is unsaved work, staged is a change
list). Added: "Recovery on" while every unsaved edit of an open client table is in its journal (ADR-03); "Recovery
off: N tables" in red with the table's own reason when a journal cannot be written; "No recovery: N files" for an
edited table opened from a file on the disk, which has no journal (`statusRules.ts` `recovery`). A press goes to
the table that is not kept, else opens Checkpoints. Ruling: no "Session recovery" window of its own; what a
stopped studio left is offered by each table when it is opened, as before. Of tables only: scenes, models and
clips say theirs on their own pages. Seen in the real window (Aurora, 1500 x 900 and 1100 x 700): the file button
and the key both land on Item.SData; tiles for a sword and a helmet, a press and Enter to the field, three edits
marked and gone after undo; "Recovery on" with one edit, Checkpoints on a press, gone after undo. "Recovery off"
is tested by its rule only: a journal that cannot be written was not provoked in the window.
*The list's head.* The reference's list has a head ("Items", its count, "Only items with drafts", "Favorites
only", a "Level" order). Here the record view's list has one that stays while the rows scroll
(`table/ListHead.tsx`, `listHeadRules.ts`): what the rows are ("Items", "Monsters", ...; "Rows" for a list of no
known thing), how many it shows ("255 of 16,949" under a filter), "N edited" while rows of the list hold unsaved
changes (a press opens the table's list of changes, each with Go to and Revert), and "Level": lowest first,
highest first, the file's own order. Until now the record view had no way to order its list.
*Only the rows with unsaved changes (2026-12-25; `table/filters.ts` `withEdited`, `ListHead.tsx`, engine
`tables/session.rs` `EDITED`, `session/changes.rs` `changed_rows`; tests `editedOnly.test.ts`, three engine tests
`filter_edited_*`).* The reference's "Only items with drafts" is a pencil in the list's head here. It is one more
part of the table's filter, `:edited`, read by the table engine itself, so the grid, the tiles, the count, Find and
every action on "the rows the filter finds" see the same rows; the bars show it as a chip "Edited rows" that can be
taken away, and the filter box takes `:edited` typed by hand. A row counts when a value of it or of anything inside
it changed since the last save, when it was added, or when a row was removed from a list inside it; the dots of
the list go by the same rule (`changedRows.ts`). After a save no row counts, and the empty list says "No rows with
unsaved changes here." with "Show every row". The other filter of the reference's head, "Favorites only", is the
star in the toolbar over the list (see the star's record), in one place for the grid and the record view.
**Rulings:** the switch is of this sitting: a stored view does not keep it, and it is no change to a view (a table
would otherwise open on no rows at all); while it is on, "N edited" is not drawn beside it (the count already says
it, and the list's name keeps its room); as a side of `||` or `&&` or in brackets `:edited` is plain text, and the
box says so; in a list of single values it finds none and says why; after a saved copy was taken back it finds the
changes made since and says other rows may differ too; a quote typed in the box and not closed no longer takes the
chips into it. The rows are found once for each state of the table and list, not again for every word typed
beside the switch, and a table with nothing unsaved is not copied to find that out.
**Reviewed (rust-reviewer, one round):** nothing critical or high; four medium and three low, taken in as above,
but one: an action started on rows listed before a save is still refused by the engine as past the view, which
is safe today and is not otherwise enforced. **Seen in the real window** (Aurora, 1500 x 900 and 1100 x 700, two
runs): with nothing edited the switch leaves "0 of 16,949" and the line with "Show every row", which brings every
row back and puts the keyboard on the switch; two rows edited, the list is those two with their dots ("2 of
16,949"); under the kind "Armor" none, under "All" both again; one edit undone, one row; Space on the switch turns
it on and off; the grid and the tiles show the same one row with the chip "Edited rows", and the chip's X turns
the switch off; a quote typed and not closed leaves the one row; `:edited || id=1` in the box finds none and says
why under the box; after "Save to change list" the list is empty and says so; no error in the page. **Found by
that run and mended:** a press on Undo left the keyboard on nothing (the button was switched off with `disabled`
while its own step ran): Undo and Redo now stay in the page when they are off (`aria-disabled`,
`historyButtons.test.ts`), and the second run found the keyboard still on Undo afterwards. **Not measured:** the
time of the first look-up on a table of 50,000 rows with many edits (the list of changes pays the same cost
already). **Not checked in the window:** a list of single values, and a table whose saved copy was taken back
(both have their engine test).
**Reviewed (2026-12-25, one reviewer, the three parts above):** no critical or high finding; four medium and four
low taken in. Show in Files: Details no longer stays on the file selected before; the list takes the keyboard on
the file shown; an ask that cannot be answered ends (folders that cannot be read: said; another tab brought to the
front, another folder opened: dropped) and never moves the Files page on a later visit. The numbers: they are of
the row's own form whether Properties shows it or "Every column" (a press there brings the form back on the
field); a number edited down to nothing keeps its tile and says what it was; a row come to the same place after a
row was added or removed is not shown as the one before; on a table that is not edited the field's line takes the
keyboard, since a box that is off cannot; a press always shows the field or says why not; each tile and the file
button have a name a screen reader says whole. **Left:** on a Windows account with no local profile folder a
client table has no journal and the line would still say "Recovery on"; Windows always sets that folder, and the
fix is in the journal's own code, not taken up here.
**Reviewed (2026-12-25; three reviewers, two rounds):** no critical finding. Taken in: the record editor read a
refused highest attack again while the lowest was still being typed, so "120" could leave 12 in the draft (it is
read when the other number's box is left now, never while it has the keyboard); a change on its way to one row was
drawn on the next row shown, and let go of by its text, so a later change with the same text lost its hold (each
is held by its row and its own number); a name dragged while its box held typed text started from the row's older
number; a bound number was checked against the row as it was when the typing began; a write that would not fit
its two bytes is refused in the writer too; the database's highest attack is shown beside "Max attack" as its two
numbers added; Ctrl+Shift+F leaves text being typed in the grid or a filter alone; the dock stays open from row
to row, says "Not saved yet" for a new row, and its reason goes to the classes' own buttons; "My fields" is one
list for every open pane, and its first set is kept by name whatever the row shown has; a button that goes away
with its press hands the keyboard on. **Left as it is:** Ctrl+Shift+F from one of the panel's own boxes ends that
box's typing as leaving it does; the arrow keys on a closed choice write each value they pass, as before this work.

**Saved views of a model (2026-12-25; `record/stageViews.ts`, `useStageViews.ts`, `RecordStage.tsx`):** the bookmark beside Parts keeps
up to four views of the model as it is turned and zoomed, each with a small picture; Shift+1 to Shift+4 go to
them, B opens the list, and a view is let go with two presses. They belong to the model and its client and last
until the studio is closed; the light is no part of a view. Seen in the real window.

**Quick tools (2026-12-25; `record/quickTools.ts`, `record/QuickWheel.tsx`, command `record.tools`):** the
reference's wheel around the row's name. Q while the stage has the keyboard, a right press on the stage that did
not move (past 4 px it is the stage's own drag), or "Quick tools of the selected row" in the View menu and in the
search of commands open it over the model. Eight tools from the top and clockwise, 1 to 8: Links, Workshop,
Compare, Editor, History, Grid, Find field, Review. Each is a way the studio already had; the wheel adds none.
Arrows, Tab, Home and End go round, Enter or Space runs the tool stood on, Escape or Q closes it.
**Rulings:** "Editor" stands for the reference's "Quick look" and "Grid" for its "Table", each under the name it
has here. Q is the stage's own key and the command has none, so a letter typed in a box, a list or the grid is
never taken. A tool that cannot be used now keeps its place and its number, is dimmed, and says why in the middle
as soon as it is stood on: Compare with one client open, Links and Compare for a row of no list of the table's
own, Workshop for a table opened from a file on the disk, Review with nothing changed, Editor for a list that has
none. A key held down goes round but never closes the wheel or runs a tool (the Q that opened it, the Enter that
chose it in the menu).
*Where the keyboard is afterwards.* Closed on nothing: where it was. After a tool that opens a window (Links,
Compare, History, Review): on the stage again once that window is closed, so Q opens the wheel again. Find field
puts it in the search of fields; the Editor leaves it on the list of rows when it closes, as it always has.
Opened from the menu or the search of commands, where nothing has the keyboard by then, the stage takes it; in a
window too narrow for the model's column the wheel stands in the middle of the window and the list of rows takes
the keyboard. A press outside closes it; a right press outside closes it and opens no menu of the window's; a
right press inside it asks for nothing.
*Seen in the real window* (Aurora and Borea, 1500 x 900 and 1100 x 700, both themes): each line above. A right
drag of 140 px and of 6 px turns the model and opens nothing, 2 px opens the wheel; Compare leads to "In other
clients" (1 field differs, 55 the same); with one client it says why, in four whole lines. On the light wheel the
words stand at 6.1 to 16 to 1 against its surface and a reason at 6.6; the dimmed name of a tool that is off at
2.4 (3.6 on the dark one), which is why the reason is said in full strength beside it.
**Reviewed (2026-12-25; one reviewer, read only):** no critical finding, three high, five medium, six low. The
three high were the keyboard left on nothing: after the window a tool opened was closed, after the wheel was
opened from the menu, and after a press outside. Taken in: all of those; the right press outside; the held key;
the list of tools, not the wheel around it, has the keyboard, so a screen reader says the tool stood on; Workshop
and Review say why instead of closing the wheel on a message; the wheel never stands in a corner; a reason is
said when its tool is stood on and is no longer cut; the wheel is of the selected row, never of the row kept on
the stage while the next is read; the Editor keeps its number where a list has none. **Left as it is:** the tests
of the wheel's own handlers pin its source text, and what they pin was run in the window. **A second reviewer on
the result:** nothing critical or high; one medium and three low, all taken in and seen in the window. The Grid
tool, and with it "Grid" in the head, left the keyboard on nothing because the stage that had it goes with the
change: the grid takes it now, on the row it shows, and its arrows move at once. The words in the middle lay
30 x 14 px over the corner of the tool beside them and took its press: they take none now. A window made narrow
under the open wheel, or a row that goes away under it, gives the keyboard to the list of rows. **Not explained:** in
one of eleven runs History did not open after the Editor had been closed, and the keyboard was on nothing; eight
runs after it, with every change of the keyboard's place written down, did not show it again.
**Looked into again on 2026-12-25, still open.** The failing run's own record (the third of that day's runs): the
wheel was open, 5 was pressed, no window came within 1.8 s, and the keyboard was on nothing during and after.
Ten more times in two windows the Editor was opened by the wheel, closed, and History opened by the wheel, with the
keyboard's place, the stage's own element and the open windows read every 60 ms (scratch `qt6.mjs`, runs g1 and
g2; the first use in a window, when the code of each window is still to be read, was among them twice: 343 ms
from the key to the History window, the keyboard on the stage meanwhile). It did not fail. Ruled out by those
runs and the code: a letter typed on the list of rows does nothing there (the old test typed Q on the list after
the Editor); the stage is not made anew when the Editor closes; the page is not hidden while a window's code is
read (each such window waits behind nothing of the page). **One real fault of that kind was found and mended**
(`ui/focusTrap.ts`): a window drawn in the place of a loading one took the loading window as the way back for the
keyboard, which is gone by then, so it closed onto nothing unless its own close put the keyboard somewhere. It is
not shown to be the cause of the failed run, so the entry stays open: any run that shows it again must keep its
own trace.

**Not taken from the reference yet:** of "Compare models" the two smaller surfaces beside its page (Home's "Compare equipment" window, and "Reference B" inside the model viewer). (A texture's own picture on its tile and "Compare values" as a page with the 3D pair and wipe (Shift+V) were built 2026-12-26: see "A texture's own picture on its Files tile" below and the page's record above. "Compare models" as the reference's own page, the guided first edit from Home, Balance's "Adjust", "Equip on character", the axes cube, the turntable, the tool column, the ruler, probe and lens that take a place by a press on the stage, the surface menu, the parts' labels, the exploded view and the icon capture are built: see their records above.) **Rulings:** a Files tile is 164 high, 12 more than the
reference, because the list is drawn row by row at one height and a name may take two lines; the grid's spacious step
stays 40 (the reference's roomy grid is 33 as well, which would leave the step doing nothing); the view's button says
"Record view", since "Details" is already the name of the window's side panel. Review all says "Before" and "After",
the studio's words, where the reference says Original and Current.

**A texture's own picture on its Files tile, built 2026-12-26 (`texture/TilePicture.tsx`, `tilePeek.ts`,
`peekRules.ts` `tileAlpha`; `legacy/ClientTree.tsx` tiles view; `tests/ui/tilePeek.test.ts`):** in the tiles view
a texture's tile draws the texture itself in the place of its kind's mark, whole and never stretched, at most 85
high in the art's 104. The picture is the backend's own small one (`texture_peek`, the call Properties already
draws from, asked for 160 a side and halved here until it fits that, since the backend answers a level of up to
twice the size): nothing is opened or kept in the backend. **How it is read:** four at a time, the tiles that came
into view last first and of those the upper ones first, and a tile that scrolled away before its turn is not read
at all; a picture is kept while the client's index and the changes that wait in it are the ones it was read under
(a file replaced, a change dropped or a save reads again; a list merely read again reads nothing), 240 at the most,
and a tile that comes back into view draws its kept picture at once. **What a tile never does:** stand empty (the kind's mark
stays until the picture is read and for a file that cannot be drawn) or say a failure (the file's Properties say
it). A texture whose alpha is no see-through (a gloss or a mask: under a tenth of it solid) is drawn by its colours
alone, since with its alpha the tile would be empty; a picture with see-through pixels stands on small squares. The
list view asks for no picture.
**Seen in the real window** (runs t1, t2, debug build, a disposable copy of an Episode 5 client, dark and light,
1500 x 900 and 1100 x 700): of 10,897 `.dds` files found in the whole client the 28 tiles in view all drew within
about 1.5 s, and the 48 after a scroll; DDS, TGA and BMP; cut-out icons on their squares and armour textures by
their colours; a 32 x 32 cursor at its own size; every picture inside its art (the first run drew them 113 high,
over the name: the art is a grid, and a share of its row is a share of the picture, so the height is written in
pixels); the chosen tile keeps its picture beside the larger one in Properties; the list view asked for none; no
error in the console.
**Rulings:** (1) The reference draws a picture on every gallery cell; here only textures show themselves. A model,
an effect or a map on a tile would be a 3D scene per tile. (2) A small picture is drawn at its own size, not blown
up to fill the art.
**Review (one React reviewer, read-only): no critical finding; one high, one medium, four small, all taken in.**
The pictures were kept by which change list object was in the store, so every reading of the list again (the page
shown again, any unrelated change) threw them all away and read each tile twice on a first open: they are kept by
the numbers of the changes now (high). A kept picture could be 256 a side and more, four times what the count
allowed for: it is halved to fit (medium). The tiles under the window's edge were read before the ones in view; an
answer that is no buffer held its turn for good; a screen reader heard the file's name twice; a tile that came back
showed its mark for a moment. Seen in the window afterwards (run t3): a 256 x 256 texture is kept at 128 x 128 and
drawn 85 high; with the page left for Home and shown again, all 48 tiles had their pictures at the first look
(60 ms) and none went back to its mark.
**Not seen in a window:** a tile after its file was replaced (the version rule is pinned by tests only); a file
that cannot be drawn among the tiles; an extracted client folder.

**A texture's base against one of its lower levels, built 2026-12-26** (v31's TEX-003; `features/texture/baseRules.ts`,
`BaseCompare.tsx`, `TextureEditor.tsx`; `tests/ui/textureBase.test.ts`). Beside the level box stands a button that
shows the base and the level chosen as one picture under a divider: the base at the left, the level at the right,
each named with its size. At the base the button is off and says to choose a level first; choosing the base ends
the comparison. Both are drawn at one size, so a place of the picture is at one place of the window on either side,
and the status line reads both values there (the base's pixel and the level's pixel that was made from it), from
the pointer or from a pinned pixel. The divider is a slider: dragged, a double click centres it, and with the
keyboard on it the arrows move it by two parts in a hundred (Shift, Page Up and Page Down by ten, Home and End to
an edge). It changes how much of each is seen and nothing else; zoom, the pin and the level stay. The histogram
stays the chosen level's. Nothing here writes, and an export is made from the level itself, so it holds no
divider, name or grid. The older comparison of a picture with its replacement ("Wipe") has the same slider now,
where its divider could only be dragged.
**Seen in the real window** (debug build, a 256 x 256 DXT1 with nine levels; runs b1 to b3): off at the base, on
at level 2, the two names, both values at one place (base x 83 y 127 beside level x 20 y 31), the keys (50, 60, 50,
0, 100, and up, down and Page Up), dragged to 30, the wheel zooming the picture and not the divider, level 4 with
the comparison kept, a pin read while the pointer is away, the base ending it, light, 1100 x 700, no console error.
**Rulings (mine):** the picture's size on screen is counted in pixels of the level chosen, as without the
comparison, so turning it on or off never changes the size (a small level is therefore shown small: a level's
pixel is at most sixteen screen pixels when fitted); the place of a pixel in the other level is taken at the
pixel's middle. **Review** (one reviewer, React): nothing critical or high; two medium and three low, all taken in
and seen again in run b3 (an explicit zoom jumped when the comparison was switched; Up and Down on the divider
moved the pin instead; a reading of the level before stayed after a level chosen by keyboard; P could pin a
pixel of a side no longer shown; the long bars under "Compare values" had no rail in a contrast theme).
**Not seen in a window:** the same slider between a picture and its replacement (a replacement is chosen in a
Windows file window, which a test does not drive); a texture with one level (the button is not drawn).
**Still not built of the texture page:** layers and history as panels (atlas cells followed the same day, below).

**The final walk, 2026-12-26** (the order's closing audit; private evidence `final-audit-2026-12-26`: the scenario,
its output, 140 pictures and a sheet that sets each stop beside v31's picture of the surface).
One disposable client (Episodes 4 to 6), a fresh profile, the debug build of this tree in the real window. Each
stop was reached the way a user reaches it (the rail, the client's list, Find, a key on the model, the button in
the head) and pictured four times: dark and light at 1500 × 900, dark and light at 1100 × 700. At each stop the
page's width was measured against the window's and the console read.
**The 35 stops:** Home; the client's page; Files as tiles and as a list; an item's record view; its full editor;
Compare values; Compare models; the item grid; the change centre holding one typed edit (never saved); a monster's
record view; the skill table; NPCs and quests; the item mall; a texture that is an icon sheet, a cell pinned; a
sound; a model; an effect; Find with results; Quick edit with results; the rail's Tables, Records, Assets, Lineup
and Shelf; Messages, Jobs and Output; the client's Server and Databases pages with nothing linked; Patches with
"Make patch" open; the client's Effects and Maps lists; the keyboard list (F1); Workspace layouts.
**Measured:** no stop wider than its window at either size (0 px each); no console error in the walk.
**v31's side of the sheet:** 27 stops have a picture of their surface among v31's 292; 8 have none (Quick edit,
Jobs, Output, Lineup, Server, Databases, Patches, the Maps list), because v31 pictures no such page.
**Not in the walk:** Settings (the tests take no picture of it); a connected database and a server folder (none is
set up here, and none is made without the owner); the localization tools (not built); a second window (not
built); a second client open beside the first (seen 2026-12-24 and 2026-12-25 in their own runs); the world editor
(not part of M2's files).
**What the walk does not show:** that a page matches v31. That is the reviewers' and the owner's judgement of the
sheet; what the three independent reviews said is written under it below.

**What the three reviews of the final walk said, 2026-12-26** (each a read-only reviewer given the pictures or the
files and the goal, never the builder's reasoning; their findings are kept privately beside the walk's pictures).
None found a critical fault: no write to a wrong client, no typed work lost.
- *Visual, against v31* (72 pictures): of 35 stops, 0 match their v31 picture, 6 are close (Home, the item record,
  Compare values, the texture page, the change centre, Workspace layouts), 21 differ and 8 have no v31 picture. The
  frame, the rail, the status line and the palette hold; most page bodies are laid out differently from the mock-up.
  **M2 does not match v31 page for page**, and this record says so. Left as they are: Files at 1100 (the client
  list, the tree and Properties leave one tile across); the item and monster record at 1100 (the title cut, the
  model small); the status line's left entries cut on media pages at 1500; tabs cut to fragments when many are
  open; the effect page without v31's sequence list, timeline and property panel; the item grid without a row
  inspector; no type chips or size slider on Files; the monster's balance chart too small to read; the model
  shown without its lit look in this window (software drawing); a literal `\n` in the game's tooltip preview.
- Three of the visual findings were the walk's own and were looked at again on build q: the "second rail entry
  lit" was the pointer left resting on that entry (the editors' pictures of the second walk show none lit);
  Compare values' light pictures were dark because the theme button lay under the page, and the page is now
  pictured in light with the theme chosen first; Skill, NPC and item mall "as plain grids" were the tables, and
  their editors are now pictured too (a skill's levels and classes, an NPC with its model, a mall product with
  its storefront card).
- *Usability* (45 pictures and the source): mended here: Make patch names its client in its title, and one file
  is "1 file". Left for the owner: the full editor's window and Compare values at 1100 do not name the client;
  Find's "unsaved" tag is its table's, and reads as the record's; the write destination is worded three ways and
  in the warning colour before anything is edited; "Save the 1 ticked" for the step into the change list; Delete
  says nothing of Undo in its message (Ctrl+Z works); controls with no words at 1100; raw names in view
  (`SkillTable > skills`, "layout 333"); Find and Quick edit do not say which client they search; Make patch does
  not say that unsaved edits are not in it; Duplicate and Delete give no reason when off.
- *Engineering* (the last day's 32 files): approved, 0 critical, 0 high. Mended: P pressed while a level is read no
  longer pins a place of the level before; a tile pictured before the change list was read is asked again once
  it is; a large level's small picture no longer stays from the texture before; a picture's export goes through
  the studio's one atomic write, so a `<file>.partial` of the user's is never written over; a list of rows to
  compare with that cannot be read says so; a file window that cannot open says so; the forced-colours test
  holds the block to the end of the file. Left: `TextureEditor.tsx` (about 1,000 lines) and four long components
  are over the size this tree aims at.
After the mends: 2,718 interface tests, format, clippy without a warning, 4,115 Rust tests, and the release walk of
38 stops on build q (none wider than its window at 1500 or 1100, no console error).

**An icon sheet's cells, the channels in an export, a fourth backdrop, built 2026-12-26** (v31's TEX-007, TEX-006,
TEX-004; `features/texture/atlasRules.ts`, `AtlasCell.tsx`, `planeRules.ts`, `TextureEditor.tsx`; engine
`crates/studio-tables/src/tables/icon_sheets.rs`, `src-tauri/src/commands/texture_part.rs`, `textures.rs`; tests
`tests/ui/textureAtlas.test.ts`, `texturePlanes.test.ts`, three Rust tests of the sheet rule, three of the part).
*Cells.* A texture that is one of a client's icon sheets has a section "Atlas cell" in its Inspector, between the
pixel inspector and the histogram as the reference has it: the cell the pixel read is in, counted from zero
("Atlas cell 33"), where it stands counted from one ("Row 9 · Column 2"), its size in the level shown, and for a
pinned pixel "Save cell". The cell is outlined on the picture. How a sheet is cut is never read from the picture
or guessed from a name alone: the engine asks the client's own rules (`item_icon`, `skill_icon`, `mall_icon`) which
of them draw from the file and how many icons across each takes it to be, and answers only when all agree
(`sheet_columns`); a cell is as high as it is wide (`Rect::icon`), so the rows follow from the sheet's size. Only a
file directly inside a client's `interface\icon` is a sheet; a picture opened from disk never is. "Save cell"
writes that cell of the level shown as a PNG of its own, through the export that writes one file: its exact
rectangle, margins and clear pixels with it. A level that does not hold whole cells (smaller than a pixel a cell,
or a level rounded down from an odd size) has no save and says why. Nothing of the sheet or the client is written;
a saved cell takes, gives and overwrites no slot.
*Channels.* The PNG of a level, and of a cell, is now the level as it is shown: with a channel switched off the
export leaves it out, and one channel alone is exported as its grey plane, as it stands on screen. The view and
the engine follow one rule (`planeRules.ts` `greyOf`, `texture_part::planes`); the file's name says which ("-red",
"-rgb") and so does the message. With all four shown the level's own pixels are written, as before.
*Backdrop.* "Canvas" beside Checker, Black and White: the page's own surface behind the clear pixels. A backdrop
is the view's and never reaches an export.
**Seen in the real window** (debug build of this tree's engine, Aurora, `interface\icon\12.dds`: 128 x 512, four
across and sixteen down, ten stored levels; runs a5 to a7): the section and its words before anything is read; the
cell under the pointer equal to the one counted from the pixel the inspector reads; a pin keeping the cell while
the pointer is away; Shift+arrow walking the pin through cells 33, 34, 38, 42; level 2, the same place the same
cell, 8 x 8; the engine's save of that cell from level 2 read back as an 8 x 8 PNG; a part reaching past the level
refused with nothing written; the last level (1 x 1) saying "no whole cell" with the save off; the section away
while the base comparison shows two pictures and back after; light; 1100 x 700 with the section inside the
Inspector; a texture that is no sheet (a face texture) without the section; no console error. Of the client's 100
files in that folder the 4-across numbered sheets are recognised; its `.tga` twins and `29.dds` are not, since no
rule of the client draws from them.
**Rulings (mine):** only a pinned pixel's cell can be saved (a cell under the pointer is gone before the pointer
reaches the button; the section says so); the cell is read while the current picture stands alone, not in a
comparison; an export follows the channel switches (before, it ignored them), which the Inspector's line and the
message say. **Reviews** (one React, one Rust, both read-only): nothing critical or high. React: one medium and
three low, all taken in (the save out of reach for a hovered cell; the off button looking on; a rounded-down level
taken for whole cells; a click while another level is still being read). Rust: approved, two low taken in (skill
pages the game never draws were answered as sheets; a costume sheet's name with a leading zero or a sign).
**Not built of TEX-007:** who owns a slot (which rows of the client's tables show a cell). The icon picker of a
row already names the other rows that show an icon; the texture page does not ask it yet.
**Not seen in a window:** "Save cell" and "PNG" through the Windows file window itself (the engine's save was
asked directly with the same arguments); a sheet of an Episode 8 client.
**Also mended here:** in a narrow window (1100 wide) a pixel's value of three digits broke over two lines in the
Inspector ("25" over "5"); a value is one line now, in the smaller size below 1260.

**The window checks that were still open, run 2026-12-26** (debug build, a fresh profile, disposable copies of two
Episode 5 clients; runs o1 to o3, h6, k1). What each showed:
- **Reduced motion, beyond a client's page.** The PC these runs were made on asks for reduced motion itself (its
  Windows has animations off), so this is the real setting and not an emulated one: on Home, Files (tiles), the
  record view of items, "Compare values" and "Compare models" no element of 814, 1,527, 1,796, 2,124 and 2,412 has
  a transition or an animation longer than 20 ms. With motion asked for (emulated), 60, 158 and 175 controls of
  Home, the record view and "Compare models" take the 100 ms token.
- **Contrast themes (forced colours, emulated in the window).** On the same five pages no chosen, pressed or
  current state says itself by a fill alone. Seen and mended: the bars of the two compare pages vanished, leaving
  the values alone, and the value under the models had no mark on its line; a bar keeps a system colour now and that
  line an edge. **A real Windows contrast theme was not switched on:** that is a setting of the PC, not of the test
  window.
- **Messages while a page with its own foot is open.** They stand at the bottom left (8 from the edge, 212 wide,
  growing upwards: 92 high for one, 275 for three), at 1500 x 900 and 1100 x 700, dark and light. There they lie
  over the lower left corner of the page's models and the left end of its foot line (the current value), never over
  a button of the page; with the page closed they are back in their own row above the bottom bar, over nothing.
- **Home's row of a source that is gone.** A client whose folder was moved away is still listed under "Opened
  lately", its reason in the error colour ("… is not there any more"), without the "Keep as a project" button;
  pressing it says that it did not open and the row stays. Seen and mended: in a row 432 wide the reason was cut
  ("… is not there a…"); the path gives way first now and the reason stays whole, with all of it in the tooltip.
- **The grid's three densities.** Rows of 25, 33 and 40 in the item table (44, 39 and 35 rows in view), type 13 in
  each. This is the grid's own setting; one density for the whole studio (B4) is still not built.
- **Forty open documents, measured.** 44 documents open (4 tables, 37 textures, the client, Home): each opened in 52
  to 302 ms after Enter (middle 121 ms); the page's memory 66 MB; the tab strip shows 430 px of 9,680. "Open
  documents" listed all 44 in 0.37 s; a part of a name left one row and Enter brought it to the front in 0.16 s:
  found in two steps. Ctrl+Tab showed the 44 by last use and went back to the document before in 0.38 s.
- **Ctrl+Tab by a real key: not run.** The desktop session of the PC was disconnected, so Windows would not bring
  the test window to the front and no key was sent (the check sends nothing unless the test window is the one in
  front). Ctrl+Tab stays driven through the debugger port.
- **Quick tools** with a second client, a right drag that must not open it, and the light theme were already run on
  2026-12-25 (runs q5, q6); the record's list had not been brought up to date. Its release build is run with test
  build p.
- **Test build "p", 2026-12-26** (a release build of this tree, no installer). Before it, each by itself: the type
  check clean, the interface tests 2,705 of 2,705, the production page built, `cargo fmt --all --check` clean,
  `cargo clippy --workspace --all-targets` without a warning, `cargo test --workspace` 4,109 passed and none failed
  (239 ignored: they need a real client). One test (`a_save_beside_data_sah_does_not_need_the_folder_above_the_client`)
  fails when the tests are started from an administrator's Git Bash, which switches Windows' backup privilege on for
  what it starts, so the folder the test makes unwritable can still be written; started from PowerShell it passes.
  Seen in the release window, on a disposable client: Home, the record view, "Compare models" by C, "Compare
  values" by Shift+V, by the row's menu and by a dropped row (three values taken as one step, Ctrl+Z back to no
  edits), the textures' own pictures on the Files tiles, and Quick tools in the light theme at 1100 x 700, the wheel
  whole inside the window. Against the tree as M2 inherited it, the protected folders differ in three files only:
  `lastSession.ts` and `SessionOffer.tsx` changed, `restoreSession.ts` gone (the owner's yes of 2026-12-24).
**Still not run:** the Windows file windows (E7, E8, E10), a paste (E3: a test may not write the clipboard) and a
database (E9: no test database on either PC).

### The workspace, as built 2026-12-24 (C3, C6; `src/components/panes.ts`, `layouts.ts`, `LayoutsDialog.tsx`)

| Part | What it is now | Where |
|---|---|---|
| One to four areas | one area has the workspace; two stand side by side or one above the other; of three the first is tall at the left and two share the right; four make two rows of two. Any table, file, model, picture or sound stands in any area. A map still has the window to itself, and Home, a client's page and Settings stay in the first area | `panes.ts` (`shownAll`, `placed`, `moved`, `arranged`), `App.tsx` |
| Two dividers | between the columns and between the rows: dragged, moved by the arrow keys, Home and End, put in the middle by Enter or a double click; both places are kept between runs | `App.tsx` (`Divider`), `panes.ts` (`toKeep`, `fromKept`) |
| Which area has the keys | one tab is in front, as before: its area carries the line, the bottom bar says "Keys go to …", Ctrl+1 to Ctrl+4 give an area the focus, Ctrl+\ sends the tab in front beside and back | `App.tsx` (`useAreaKeys`), `Shell.tsx` |
| A tab's place | its menu moves it to any other area in use or to a new one; an area left empty closes and the others move up | `TabMenu.tsx` |
| The arrangements as commands | Two areas side by side, Two areas one above the other, Three areas, Four areas, One area again: in the Workspace menu, the View menu and Find. One that cannot be made says why (the window too narrow; "Four areas show four documents, and only three are open…") | `commandRules.ts` (`inAreas`), `commands.ts`, `stores/app.ts` (`arrange`) |
| Workspace layouts | a window of the five arrangements (the one on screen lit), Equalize areas, the five layouts that come with the studio and the ones the user names. A layout keeps the areas, the dividers and whether Details shows; it names no document, so choosing one opens, closes and saves nothing | `LayoutsDialog.tsx`, `layouts.ts`, `stores/app.ts` (`applyLayout`) |
| The studio's own layouts | **Edit** (one area, Properties beside), **Review** (one area, Changes beside), **Art** (two areas, 62 to 38), **Database** (two tables one above the other), **Compare** (two halves): each a command, "Layout: …", in the Window menu and Find | `layouts.ts` (`PRESETS`) |
| Named layouts | up to 24, a name of at most 40 characters, kept on the computer; a name saved again replaces its layout; what was kept is read back entry by entry, so one bad entry loses only itself | `layouts.ts` (`layoutsFromKept`) |

Seen in the real window, dark and light, at 1500 x 900: a model, the item table, the monster table and a texture in
four areas, each working; three areas and two stacked; both dividers dragged; Ctrl+3; a tab moved by its menu and the
emptied area closing; a layout saved by name, found again after the studio was closed and started, laid over other
tabs and removed; a name the studio owns refused in words; an arrangement refused in a window too narrow, with the
reason. A page on screen stays the same page through every re-arrangement (its node in the document is the same one),
so nothing typed in it is dropped.

**Details has a place of its own** (2026-12-24, C2; `src/features/drawer/place.ts`, `Drawer.tsx`): at the right, at
the left, under the areas, or floating over them; folded, a docked Details is a strip of its four names and a
floating one is its head. The place is chosen in the View menu, in Find and in the panel's own menu, and is kept
between runs apart from the layout (`studio.details.place`, read part by part). A floating panel is moved by its
handle and sized by its corner, or by the arrow keys and Shift with them on the handle; it is never narrower than
its tabs need and never outside the workspace: a kept box from a larger screen is brought inside when drawn, and the
kept numbers stay as they were. Reset layout puts it back at the right. Mended the same day after a review, each
seen in the real window: folded, a floating panel goes down to the workspace's lower edge by what is drawn of it
(it stopped a panel's height above) and comes up into view when opened there; folding and unfolding never leave the
keyboard on nothing (it goes to the name of the tab shown); at the left the panel comes before the areas in the
page too, so Tab reaches it in the order it is seen; a carry cut short leaves nothing behind for the next one.

**Not built yet:** the other panels (Jobs, Output, Review) have no choice of place, and no dock is shared as tabs
by two panels; a strip of tabs for each area (there is one strip, and
a tab's mark says its area); areas and dividers of their own for each kind of document (Details has its own shown
or hidden for each kind, C6); a layout restoring which documents were open. **Rulings:** F6 does not walk the areas, because in a table F6 opens the row's model; Ctrl+1 to Ctrl+4 do. A
layout holds no documents because a tab's number is of one run: a layout that named documents would have to open
them, and opening is the user's act.

### The tab row, as built 2026-12-24 (C4; `src/components/tabRules.ts`, `tabDrag.ts`, `TabWalk.tsx`, `OpenDocuments.tsx`)

| Part | What it is now | Where |
|---|---|---|
| A pinned tab | stands first in the row, after Home, with a pin where the others have their close button (a press lets it go). Close others and Close to the right leave it open, and leave its client open with it. Pinned from the tab's menu, the Open documents window or the command "Pin this tab, or let it go" | `stores/app.ts` (`pinTab`), `tabRules.ts` (`ordered`, `othersOf`, `rightOf`) |
| Close to the right, Close others | by the same rules: Home, the tab itself, the pinned tabs and the clients they are in stay. A tab with work that is not saved stays open and is named in one message; no question is asked for many tabs at once | `TabMenu.tsx` (`closeMany`) |
| The closed tab opened again | Ctrl+Shift+T, the tab's menu ("Open again: …") and the command: the newest closed tab whose client is still open, up to 20 back. A table is opened from its place in its client or its file; a file's viewer comes back as it was. A client's own tab and a 3D scene are not offered. A client that closes takes its tabs' way back with it | `stores/app.ts` (`closedOf`, `reopenTab`), `tabRules.ts` (`withClosed`, `reopenable`) |
| Tabs by last use | Ctrl+Tab goes to the tab used before; held, each Tab goes one further back and Shift+Tab the other way, with the list on screen and the tab reached lit; letting Ctrl go stays there. The order does not change while it is walked. A dialog keeps its own Tab key | `TabWalk.tsx` (`useTabKeys`, `TabWalk`), `stores/app.ts` (`walkTabs`, `endWalk`) |
| Open documents | a window of every open tab: a typed part of a name, a file, a client, a kind ("texture"), an area or a file's number finds it; Up, Down and Enter bring it to the front in the area it is in. Each line says its client, its kind, its area, whether it is pinned and whether it holds work that is not saved, and can pin or close its tab. It opens from the title line's arrow, the Window menu and Find | `OpenDocuments.tsx`, `tabRules.ts` (`foundDocuments`), command `tab.list` |
| A tab moved by the pointer | along the row to another place in its group (a line shows where), or onto an area to show it there; on a window with one area, its right third stands for the second area. By pointer events: the window's own file drop takes the browser's drag and drop. From the keyboard: "Move left in the row" and "Move right in the row" in the tab's menu | `tabDrag.ts`, `stores/app.ts` (`placeTab`, `moveTab`) |
| A look | a file opened from inside another document (an effect's texture, a model's texture or effect) opens as a look, its name slanted: the next file opened that way takes its place. It becomes a tab like the others when it holds work that is not saved, is pinned, is moved to an area, is opened in full from the file list or Find, or "Keep open" is chosen in its menu | `stores/app.ts` (`openAsset` with `asLook`, `keepTab`) |

Seen in the real window (dark, 1500 x 900, six tabs of the disposable client): Ctrl+Tab once and held (the list, "3 of
6"), let go, and back; a table pinned, moved first, and left open by Close others with its client; Ctrl+Shift+T twice
bringing back a model and then a table; "monster" typed in Open documents finding the pinned table among six, Enter
bringing it forward and the keyboard going back to the arrow; a tab dragged before its neighbour; a tab dragged onto
the right of the window making a second area; an effect's first texture opening as a look, its second taking the
look's place, and Keep open making it stay.

**Rulings.** A pin and a look are kept with the workspace and come back with it ("The workspace after a restart"
below; until 2026-12-24 they lasted for one run). A file opened from the file list, Find or a table row is never a look: those are deliberate
opens, and replacing one would surprise. Next tab and Previous tab have no keys: Ctrl+Page Down and Ctrl+Page Up are
a table's own (a page of rows).

### The workspace after a restart, as built 2026-12-24 (`src/features/workspace/lastSession.ts`, `SessionOffer.tsx`, `src/features/session/restore.ts`, `entryNames.ts`)

The owner's order of 2026-12-24: a complete restoration of the workspace, up to 48 documents over four areas, with
the two protected files and their test opened for this purpose only. Nothing else under `src/features/workspace` was
changed (the hashes of the folder before and after say so: two files differ).

**What is kept.** Every open document that can open again, in the order of the tabs, 48 at most: clients (a
`data.sah` or an extracted folder), their tables, table files opened on their own, models, textures, sounds,
effects and world files, text and hex views, the client-and-server pairs, pictures, saved 3D scenes, and the
Settings and Design system pages. Each with its area, whether it is pinned, shown in its area, in front, or a look;
a model drawn from a row with its parts, its row and its table. With them: the dividers, whether two areas stand one
above the other, and whether Home was in front (then the first area's own document is kept as the one it shows). A
document of a client is kept by the client's place on the disk and the file's whole name in it, never by a number of
this run: two clients with a file of the same name each get their own back, and no other client ever answers for
one that is missing.

**What cannot be kept is said, never dropped.** A 3D scene that was never saved to a file (its steps are kept apart
and offered on Home, as before), the tabs of an open project (they come back with the project), the "What's new"
page (the owner's rule of 2026-12-21: it opens from its own button only, since it asks the update server), a tab
that was still opening, and a document a newer version wrote. Each is a line under the offer ("Cannot come back:
..."), twelve lines at most with a count of the rest. More than 48 documents: the first 48 are kept and the rest
are counted ("3 more documents were open and are not in this list"). A kept list that does not read at all (damaged,
or written by a newer version) is said as that, with Dismiss.

**The offer.** Nothing opens by itself: an open client holds its files. Home shows "Where you left off" with what
there is, by client, and two buttons. Reopen opens each client once, then its documents, then puts the row of
tabs, the pins, the areas, the dividers and the tab in front as they stood, after whatever was open already (a
document that is open is not opened twice). It says how far it is and can be stopped. While it runs, each document
opens behind the tab the user is on, so Home with the count and Stop stays on screen; a tab the user opens or
chooses meanwhile is theirs: it comes to the front, the rest opens behind it, and it is still in front at the end.
One reopening runs at a time. Dismiss takes the offer away, and the next start offers nothing.

**When something does not open.** The rest opens, and each one that stayed closed says why: "its client no longer
has this file", the system's own words for a file that is gone, "its client did not open: ..." for every document
of a client that was moved. They stay on offer as "Still closed: N documents" with Try again, which puts each back
at its place in the row and in its area, an area that was missing going back between the others; dividers and
stacking are kept for it. Stopped, or the window closed part of the way: what was not reached stays on offer the
same way, and the list kept on the disk is not written over while a reopening runs, so a window that is closed in
the middle offers everything again.

**Rulings** (the smallest honest choice where the order did not say; the owner can overrule each):
- An offer that is neither taken nor dismissed is not given up when something else is opened: its documents stay
  on offer beside the newer ones until they open or the offer is dismissed ("never silently discard documents").
  Each list holds 48 (open at the close, stayed closed, on offer); what no longer fits is counted and said, the
  newer ones staying. What an offer said is not in its list, or cannot come back, is kept with it until it is answered.
- Where two documents say they were in front, or shown in one area: one that had stayed closed comes first (where
  it stood is what is being put back), then one that was open at the close, then one that was only on offer. A tab
  the user goes to after a reopening takes that claim from the ones that stayed closed, for the front and for that
  area: the user's choice stands when they come back.
- A model opened from a row is drawn from the row again only when the row's table is open and the row still draws
  the same parts; else it opens as the model it was, and a line says so.
- A look that was open comes back as the look; one the user opened in this run is not replaced by it.
- A build before this one reads the clients, tables and table files of what this one keeps (12, in one area, as it
  always did), and this one reads what such a build kept.
- Every document opens the way a click opens it, so what the studio asks or offers on opening is asked and offered
  here too: edits a stopped studio left are offered by the table's own bar and by Home's "Unsaved table edits",
  and are never brought back by Reopen.

**Seen in the real window** (debug build, scratch profiles, disposable copies of four sample clients; each run is
a real restart of the studio, and the buttons are pressed with the pointer). Each "the same" below compares every
tab's title, kind, client, area, pin, shown and front, and the store's dividers, with what stood before the close.
- Four clients, 20 tables and 11 other documents in four areas, two pins: after a restart, Reopen brought all 35
  back the same in 4 to 5 seconds.
- A client's folder away: "29 of 35 documents are open again", its six documents listed with the reason; the folder
  back, Try again: the same. Stopped at 10 with the Stop button, the studio closed and started again: the offer
  lists the 23 that did not open with the reason, and Reopen gives the same.
- A client away, then a tab chosen by the user, then closed; the client back and a restart: the chosen tab is in
  front, and the client's documents are back in their own area.
- The offer left unanswered, a client and a table opened by hand, closed: the list on the disk holds the 3 open and
  the 32 still on offer; the next start offers all 35 and opens them in four areas.
- 48 documents (four clients, 20 tables, 23 files, the Design system page): after a restart the same, in 4 to 6
  seconds. Stopped at 20 with the Stop button: 22 open, 26 on offer; Try again: the same. The window closed at 12
  of 48: the list on the disk still held 48, and the next start gave the same.
- While 48 reopened: a tab chosen at 12 stayed in front to the end with all 48 open in four areas; Settings opened
  from the rail at 8 stayed in front the same way. With Settings open the workspace had 49 documents, and the next
  start said "48 documents are open again... Not among them: 1 more document that was open".
- Every kind at once (two clients, three tables, a row's model pinned, models, textures, sounds, an effect, a world
  file, text, hex, a pair, a picture, a saved scene, a look, two areas one above the other): 21 back in about 2
  seconds, the stacking kept, and the one scene with no file said as not coming back. Stopped early and tried
  again: the same as the plain reopening.
- A kept list written by hand with a table, a file, a picture, a scene and a client that are gone, two documents of
  an unknown kind and "3 more": 4 of 11 opened, each closed one with its own reason, and the offer said the three
  and the two. A list of the builds before: its four documents in one area. A list that does not read: said, and
  gone after Dismiss; the next start offers nothing.
- A monster's level typed and the studio stopped without a save: after the restart Reopen opened the table as the
  file has it ("No edits"), the table's own bar offered "Bring back / Give up...", and Home listed it under "Unsaved
  table edits".
- Dismiss: nothing had opened by itself, the offer went, and the next start offered nothing. A window 760 wide:
  one area, and the four again when it was made wider. The offer in the light theme.
- The release build (the program as it is given out): the 20-table list and the 48-document list put in place,
  the studio started, Reopen pressed: the documents, their order, areas, pins, shown and front tabs and the dividers
  the same, in under 4 seconds each, and the four areas looked at on the screen.

**Reviewed twice, each by one independent reviewer given the files and the goal.** The first: three serious points
(what stayed closed was pushed out by what was opened since; an unanswered offer was written over; a later try
lost the stacking), five medium and three small. The second, on the mended code: three serious (a tab the user went
to during a reopening lost the front at the end; a tab the user opened meanwhile was sent behind; an offer could
grow past what is read back, quietly), two medium and six small, one of which was checked against the search's own
order and is no defect. All are mended and pinned by a test, except the limits below. The real-window runs then
found two more that no reviewer had: the Stop button could not be reached while each document flashed to the front,
and after a stop, a close and a restart two areas showed another tab than before.

**Limits, said plainly.** A server map's tab reopens through the table opener and was not seen (no sample client
here has a server map). A client reopens without the question an extracted folder asks the first time (which
episode): the answer is kept for the folder, and a folder that has none stays closed with that reason. A tab the
user opens during the few seconds of a reopening is not in the kept list if the window is closed within those
seconds. The reopening itself has no test that runs it in node: its rules (`lastSession.ts`, `panes.ts`) are
tested, its own code is pinned by source and exercised by the runs above. The studio has one window, so there is no
second window or monitor to restore. `src/features/workspace/restoreSession.ts`, the opener of the builds before,
was no longer used and was deleted on 2026-12-25 with the owner's yes ("I approve deleting the obsolete
src/features/workspace/restoreSession.ts and its redundant test assertion"). Nothing imported it; a session kept by
an older build is still read by `lastSession.ts` and opened by `session/restore.ts`. The protected folder's changed
files are now three: `lastSession.ts` and `SessionOffer.tsx` (changed, approved 2026-12-24) and `restoreSession.ts`
(deleted, approved 2026-12-25).

### What the redesign may not lose: the reach audit, 2026-12-24

The owner's report: "add enchant material to description" looked gone after the redesign, and more might be. Checked
three ways against the tree as it stood before M2 (kept beside the work, outside the repository):

| Check | What it compares | Result |
|---|---|---|
| The code | every backend command called, every `api.` call, every command of `commandRules.ts`, every component drawn | none gone; 44 commands before, 58 now; two components no longer drawn (`Brand`, `FrontDocument`), both parts of the old frame |
| The words | every label, title and message in `src` outside the World Editor | 39 strings gone: the old side bar's and Home's wording, the menu bar's key hints, two of the texture viewer's |
| The windows | the build from before M2 and the build of today, driven the same way: Home, Find's command list, a client's pages, five tables (tool row, every menu a button opens, the cell, row and column menus, the record panel, the full editor) and seven file viewers; every button, menu line, tab, field and choice by its name | 169 and 130 surfaces read. Nothing a surface had is missing from it now but: the seven menus as a row (now behind the title line's Menu, every line still in it and in Find); the old side bar's four Open buttons, its About, Suggest a feature, Report a bug and Check for updates (the Open menu and the Help menu); "Collapse" (now "Show or hide the Clients list"); the texture viewer's one preview button (now the Levels list) |

So nothing was removed. What changed is the way in: Items and Monsters in the rail open the **record view**, and its
Properties are the grid's plain editors, which had neither the full editor's tools nor a visible way to it. **Fixed:**
the panel's head has **Open editor** (the row's full form, as a double click opens it), and an item's Description has
**Add the enchant material's name…** under it, which opens the same window as the row menu's "Enchant material names
in descriptions…": the text before and after is shown first (`RecordPanel.tsx` `editor`, `more`, `materialNames`;
`menu.ts` `namesMaterials`, one rule for the menu and the panel). Seen in the real window on an item with an enchant
material, and on a monster (the editor button, no such line).

**Rule from now on:** a surface that replaces another is compared with it by this audit before the old one is called
replaced; the scripts and both lists are kept with the M2 evidence.

**Was not in this tree, brought in on 2026-12-24 with the owner's yes:** the newest commit of the released line, "XML
config tables open as tables, an Episode 8 table by its own columns, more fields named" (28 files, seven of them new),
was made after this tree was last brought level with it. It was applied by hand: seventeen files are now the released
ones byte for byte (the seven new ones among them), nine were merged where this tree had changes of its own
(`table_files.rs`, `legacy/route.rs`, `legacy/compare.rs` and its test, `legacy/mod.rs`, `sdata.rs`, `TextEditor.tsx`,
`record/forms.ts`, `tests/ui/formCoverage.test.ts`) and the two documents took its paragraphs; the released line's own
`STATE.md` lines were left out, this tree keeps its own. Two adaptations: `compare::between` takes a `Session` here,
so the new guard and its test read the session's document; and since M7.3 every row type but the new `Columns` has a
form, which the coverage test now says. After it: typecheck clean, `npm run test:ui` 2334 of 2334, `npm run build`,
`cargo fmt --all --check`, `cargo clippy --workspace --all-targets`, `cargo test --workspace` 4082 passed and 239
ignored (14 more than before: the commit's own), and one independent review of the hand-merged Rust places with no
finding. Seen in the redesigned window on a disposable client: a made-up Excel XML workbook beside `data.sah` opens
as a table from the Client folder, a typed cell is in the text and marks the tab unsaved, undo, redo, Add row and
Remove row work and the file on the disk stays as it was until saved; a monster's form has Color mode, hue, saturation
and light; a skill's grid, record panel and form say Effect and Sound. In a debug build of this tree: saving that
workbook asks first, changes the one cell, keeps the line ends and keeps the file as it was in the client's place; a
made-up Episode 8 table no form knows opens by the four columns its file names, with the note above it, a cell past
2^53 exact, and a changed cell saved as one changed byte with the opened file kept beside it as `.bak`. The file
picker is a Windows dialog and was not driven: the path went to the step the picker hands it to.

## 1. What M2 is, and what it is not

**Aim.** The best professional desktop environment that can be built for the public Shaiya Data Studio. The world
editor is the least any screen may be. Matching it is a stage on the way; where a screen can be better than the world
editor is today, it is made better.

**Not enough to call M2 done:** a new accent colour, four panes, saved layouts and one command list. Those are four
tasks of some sixty.

**Kept.** Everything finished stays and keeps its tests: every reader and writer, the crash journal, the review plan
and its pane, Quick edit, the write-target line, the jail around scripts and the `.fbx` reader, the guards on every
edit. The redesign moves, redraws and re-orders; it adds no second way to save and changes no file format.

**The world editor's freeze stays.** Its files (`src/features/servermap`, `src/features/workspace`) are changed only
for what the owner allowed: colour corrections and shared improvements that reach it from outside (tokens, shared
controls). Whether it later joins the shared frame is the owner's decision (task C15).

**What was true when this was written (seen in the real window, 2026-12-22, Episode 5 sample client, 1500 by 900,
dark theme):** the surfaces are already the owner's graphite (window `#0E0F12`, card `#17191E`, field `#22252B`); the
accent is the owner's blue since step B1; the new silver and blue mark is in the window, on Home, in About and in
the program's icon. Everything else below is still to do unless its row says otherwise.

## 2. The identity: an instrument, not a dashboard

Data Studio is a tool people sit in for hours with real game data. Its look follows from that:

1. **Content first.** The data, the model, the map take the room. Chrome is thin, quiet and at the edges.
2. **Dense and exact.** Small controls, tight rows, numbers in equal-width digits. No oversized buttons, no card
   around every group, no decoration that carries no information.
3. **One accent, spent rarely.** Blue means: the main action here, what is chosen, where the keyboard is. Never
   decoration, never a gradient, glow or neon.
4. **Where a save goes is never in doubt.** The destination is on screen all the time, in words and with a mark of
   its kind.
5. **Nothing typed is ever lost, and the screen says so.** Unsaved, recovered, refused and "not known" each have one
   look everywhere.
6. **Four ways to every action**: menu, toolbar, right click, key. Beginners find it; experts never reach for the
   mouse.
7. **The same thing looks and works the same everywhere.** One grid, one form, one history, one way to choose many.

### What is taken from other tools (the pattern, never the look)

| Tool | Pattern adopted | Where it lands |
|---|---|---|
| Unreal Engine | dockable tabbed panels; Details panel with a search box and groups that fold; Content Browser with filters, favourites and a path bar; "choose what to save" | C2, C8, D3, D22 |
| Blender | named workspaces for kinds of work; an area split in any direction; number fields that take arithmetic and drag | C3, C6, B9 |
| Unity | a changed field marked at the field with "put back" there; many things chosen shown as shared or "mixed"; an inspector that can be locked to one thing | D8, C8 |
| Visual Studio, JetBrains | search everywhere; tool windows that pin or hide; breadcrumbs; a Problems list; local history; a keymap editor with search and conflicts; switcher of recent documents; notifications with actions | C12, C2, C5, C10, C13, C4, C11 |
| Photoshop | a History panel that steps to any point; an options bar that changes with the tool | C10, C1 |
| 3ds Max | one, two or four views; a right-click menu sorted by kind of action | C3, B9 |
| Database tools | changes held until submitted; the statements shown before they run; a connection's colour (a live server is red); compare two sides | D20, D22, C14, D15 |

## 3. The design system (tasks B)

One set of tokens, one set of parts, one page that shows them all. No component sets a colour, a size or a time of
its own.

### Colour

| Role | Dark | Light (to be measured to the same contrasts) |
|---|---|---|
| Window (obsidian) | `#0E0F12` | `#F3F5F5` |
| Panel, card (dark graphite) | `#17191E` | `#FFFFFF` |
| Field, raised (elevated graphite) | `#22252B` | `#F9FAFA` |
| Hover, pressed | `#2C3037`, `#373C45` | `#EAEEEE`, `#DDE3E3` |
| Hairline, strong line, edge of a field | `#30333B`, `#505560`, `#6B707C` | `#DDE3E3`, `#C3CCCC`, `#818B8B` |
| Primary blue: fills, the main action | `#4C8FE6` | `#3F86E8` |
| Bright blue: a fill pointed at | `#6AA5F0` | `#5A9BF0` |
| Soft blue: text, links, the ring | `#8FBAF5` | `#1B56B0` |
| Ice blue: strong text on dark | `#A9CBFA` | `#1B56B0` |
| Deep navy: the label on a blue fill | `#04101F` | `#04101F` |
| Unsaved, a warning | amber, with a mark | amber, darker |
| Refused, danger, a live server | red, with a mark | red, darker |
| Saved, confirmed | green, with a mark | green, darker |
| Not known | grey, with a question mark | the same |

Rules: text on its surface 4.5 to 1 or more; lines, marks and the ring 3 to 1 or more; a state is never said by
colour alone; a test measures every pair (`tests/ui/theme.test.ts` does so for the accent today).

### Type, space, shape, motion

| | Rule |
|---|---|
| Faces | one for words (Geist), one for numbers, file names and code (Geist Mono) |
| Sizes | six, each with a named use: document title 18, panel head 13 semibold, label 13, value 13 mono, hint 12.5, small print 12. Nothing under 12. Line heights fixed per size |
| Weights | regular for values, medium for labels that act, semibold for heads. No bold body text, no thin text |
| Numbers | equal-width digits, right-aligned in columns, a thin space between thousands |
| Grid | every gap a multiple of 4 px; panel padding 12; between a label and its field 8 |
| Density | three row heights for every list and grid, chosen once for the whole studio: compact 24, normal 28, roomy 34 |
| Control heights | 24 in toolbars and grids, 28 in forms, 32 only for the one main action of a dialog |
| Corners | 4 for controls, 6 for panels and menus; nothing rounder |
| Depth | five surface steps and a hairline. A shadow only under what floats (menu, floating window, tooltip) |
| Motion | 120 ms for a state, 160 ms for a panel; ease-out; never on first paint; none when Windows asks for less |
| Icons | one set, one stroke weight, drawn on a 16 px grid, sharp at 100, 125 and 150 %; every icon-only button has a name and a tooltip with its key |
| Scrollbars, dividers, handles | a thin bar that widens when pointed at; a divider 1 px to the eye and 6 px to the hand, with a keyboard way to move it |

### States every part draws

Resting, pointed at, focused by keyboard, pressed, chosen, chosen while the window is elsewhere, off (with the
reason on hover and for a screen reader), busy, unsaved, wrong, read-only. Plus three for a whole view: **empty**
(what this is for, and the one action that fills it), **loading** (what is being read, and how far) and **failed**
(what went wrong, what was kept, what to do).

### Tasks

| # | Task | Done when | State |
|---|---|---|---|
| B1 | The blue accent in both themes, dark ink on blue | contrast tests pass; seen in the window | **done** 2026-12-22 (dark seen; light by test) |
| B2 | Colour roles as named tokens (surface, line, text, accent, each state), light theme measured | a test measures every text, line and state pair in both themes | **done** 2026-12-22: every text and state on four surfaces, the strong texts and the accent on the pressed surface, the lines at 3 to 1, the ink on both fills, in both themes; the dark values are pinned to the approved palette (`tests/ui/theme.test.ts`). The sample page shows them live |
| B3 | Type: six named sizes and their line heights; every screen on them | no font size in a component outside the six (a test counts) | **done** 2026-12-22 outside the world editor: six named sizes (12, 12.5, 13, 13.5, 15, 18); 27 sizes written in 19 components and 5 in stylesheets moved onto them; a test counts. Line heights of the four small sizes are still each component's own |
| B4 | Space and density: the 4 px grid, three densities, control heights | density switches the whole studio at once; no row height in a component | open (status checked against the code 2026-12-24): a density exists for a table's view only, three steps kept with the view (`features/table/views.ts`, the More menu); nothing switches the studio as a whole, and components write their own row heights |
| B5 | Surfaces, lines, corners, shadows as rules | no shadow or radius in a component outside the tokens (a test counts) | in work: corners are 3 / 4 / 6 and no component writes another (a test counts, 2026-12-22). **Shadows counted 2026-12-24:** sixteen floating surfaces (menus, pickers, the column and view lists, the item editor) each named a stock shadow; all name the studio's one now (`float-shadow`, which is `--shadow-float`), and a test finds no stock shadow in a component and no shadow written out that is not a line in a colour of the theme (`tests/ui/shadows.test.ts`; the one cast shadow, a table's head over its rows, uses the theme's edge shadow). Seen in the real window on the item editor: its shadow computes to the token. Open: `studio.css` still writes three cast shadows of its own (the main button, the menus of the title line, a window) beside the two tokens. The world editor keeps the shape and type it was approved with (a rule on `.workspace`), not seen in the window |
| B6 | Motion tokens and the reduced-motion rule | every transition uses a token; with reduced motion nothing moves | **done** 2026-12-22: two times (100 and 160 ms) and one curve as tokens; no stylesheet or component outside the world editor writes its own (a test counts); reduced motion stops every transition and animation. **Measured in the real window 2026-12-24** (a client's page, 1500×900, the setting asked for in that window only): without it 389 controls carry the 100 ms transition; with it none of the 5,852 elements on the page has a transition or a running animation. Not measured there: a table, the 3D views, a window that is open |
| B7 | Icon audit: one set, one weight, names, tooltips with keys | a test finds no icon-only button without a name; a look at 100, 125, 150 % | in work: no button that holds only an icon is without a name (a test scans, 2026-12-22); one icon set (lucide) throughout; weights and the look at 100 / 125 / 150 % are not checked; tooltips do not show keys yet. Checked against the code 2026-12-24: the icons are drawn at eight stroke weights between 1 and 2 (most at 1.6 to 1.75), not one. The frame's buttons that run a command with a key do name it in their tip (Find, Quick edit, Save all, Details, Back, Forward, the largest surface), and a test holds each tip to the command list's key (`tests/ui/studioKeys.test.ts`); the tips of the editors' own toolbars were not gone through |
| B8 | The sample page: every token and every part in every state, both themes | reachable in the program; the review (G11) is run on it first | **done** 2026-12-22: "Show the design sample" in Find opens it (`src/features/design`); seen in dark and light in the real window. It names the parts that are not built instead of drawing them |
| B9 | Shared parts redrawn: button (one main per view), field, number field (arithmetic, drag, units), select, combo with search, checkbox, switch, radio, slider, menu, right-click menu, toolbar with overflow, tabs, tree, list, tooltip, banner, message, dialog, progress, empty / loading / failed | each on the sample page, by pointer and by keyboard | in work: an off button, icon button and field are drawn flat as well as paler; the empty-page mark and head are at the studio's scale (2026-12-22, seen on the sample in both themes). The twelve parts not built are listed on the sample page (`src/features/design/tokens.ts`, `MISSING`) |
| B10 | Scrollbars, dividers and resize handles | pointer and keyboard; a divider's place survives a restart | **built in part** (status checked against the code 2026-12-24): scrollbars are themed, thin everywhere and wider in grids (`styles/index.css`); the dividers between areas are separators moved by the pointer and by the arrow keys, and their place is kept (`App.tsx`, `panes.ts`); a floating Details is moved and sized by keys. Open: a column's width is the pointer's only; a docked Details has no width of its own to drag |
| B11 | High-DPI: hairlines and icons sharp at 100, 125, 150 % | screenshots at each scale show 1 px lines unblurred | open. **Mended 2026-12-24:** a 3D view kept the pixel ratio of the screen it was made on, so a window moved to a screen of another scale was drawn soft; the model view, the effect stage, the scene page and the mesh editor now take the ratio again whenever they are sized (`ModelViewport.tsx`, `effectStage.ts`, `legacy/scene/stage.ts`, `legacy/edit3d/scene.ts`). Seen in the window's own view on a model and an effect: the canvas holds 1.5, 1.25 and 1 device pixels a CSS pixel as the scale changes. The scene page and the mesh editor were not opened for it; hairlines were not judged |
| B12 | Accessibility rules written into the parts: names, roles, order, focus trap in dialogs, 200 % zoom | the shared dialog traps focus (it does not today); a keyboard pass over the sample page | open. **Built 2026-12-24, forced colours** (Windows contrast themes; `styles/studio.css`, one block outside every layer, `tests/ui/forcedColours.test.ts`): before it, with the system's colours forced, the open tab, the rail's current page, a pressed view button, a chosen kind and the lit button said nothing, their state being a fill alone. Now what is chosen, pressed or current takes the system's own selection pair, the lit button and a part chosen on a sound an edge, and the focus ring is the text's colour. Seen with forced colours emulated in the test window only (the owner's Windows setting was not touched): the Item grid with a cell selected, the record view, the sound editor with a part and an open menu. **Not seen there:** the dialogs, Settings, the 3D surfaces, a real contrast theme of Windows. 200 % is under G7. **Mended 2026-12-24 (found in review):** a window that put the keyboard on a box of its own (`autoFocus`: the key lists, Layouts, most dialogs) gave it back to nothing when it closed, because where the keyboard had been was read after the box took it; it is read as the window is first drawn now (`ui/focusTrap.ts`, a test holds it). Seen in the real window: F1 from a rail button and Escape, and the item editor closed over a table, each give the keyboard back to where it was |
| B13 | The mark and the artwork | the owner's silver and blue mark in the window, Home, About, the tab icon and the program's icon | **done** 2026-12-22 (window, Home and the icon inside the built program seen) |

## 4. The workspace (tasks C)

**The frame.** Every document sits in the same frame: a thin title line (what it is, where it comes from, where its
save goes), a menu bar for the window, one toolbar that changes with the document and gives way in a set order
(labels fold to icons, then into "More": nothing wraps, nothing is cut), docks left, right and below, and a status
bar.

**The layout as a whole.** Left: the navigator (clients, their pages, pins). Middle: documents, in one to four
panes. Right: the inspector dock (Properties, References, History). Below: the work dock (Problems, Changes, Output,
Jobs, Find results). Any panel moves to any dock, floats, or closes; any dock folds to a strip of names.

| # | Task | Done when | State |
|---|---|---|---|
| C1 | The frame: title line, menu bar (File, Edit, View, Go, Tools, Window, Help), toolbar with overflow, status bar | a table at 1024 wide with a panel beside it: nothing wraps or is cut | in work 2026-12-22: **the title line is built** (`src/components/TitleLine.tsx`): the mark, a menu bar of seven menus fed by the command list (`MenuBar.tsx`), the document in front with where its save writes, Save all, Details and the window's buttons; the tab row is its own line under it; the brand block left the rail. Seen at 1500 and 1024 wide in dark; every menu opened, commands run from it, driven by keyboard (Down, Left, Right, End, Escape, focus back). The table editor's header folds by its own width. Left: a toolbar with overflow as a shared part, the light theme, Alt to reach the menus (checked against the code 2026-12-24: a toolbar with overflow is still no shared part). **Added 2026-12-24:** F10, or Alt pressed and let go by itself, opens the menus from anywhere with the keyboard on File, and closes them again with the keyboard back where it was (`components/menuKey.ts`, `MenuBar.tsx`, `tests/ui/studioKeys.test.ts`). Alt with another key, a drag or the wheel opens nothing; an open window, a value being typed in a table and the 3D map keep those keys. Seen in the real window: F10 and Alt each open and close them, Alt+Left opens nothing, Alt over the key list opens nothing |
| C2 | Docks and panels: dock on three sides, share a dock as tabs, float, close, fold to a strip, pin | every panel in every place; places survive a restart | **built in part** 2026-12-24 (§0, "The workspace"): Details stands at the right, at the left, under the areas or floats, folds to a strip of its names, and closes; six commands, also in the panel's own menu; `tests/ui/detailsPlace.test.ts`. Seen in the real window at 1500 × 900 with a table in front: each place and each fold, the strip's name opening its tab, the floating panel dragged, sized, moved and sized by keys, pushed far out and still inside, kept inside when the window shrank to 1100 × 680; two areas with Details under them and floating over them; the head with "Changes 1" fits in every place (the floating panel's least width was raised from 320 to 392 when the count was seen to cut the tabs); the place and the fold came back after a restart; Reset layout; light and dark, and forced colours on the strip. Beside two areas a side-docked Details still needs a roomy window, as before. **Open:** Jobs, Output and Review have no choice of place; no dock shared as tabs by two panels; no pin. (A named layout holds the place since later that day: C6) |
| C3 | Splits: across or down, up to four panes, any mix of documents; a map still takes the window to itself | four documents; the pane with the keys is marked; F6 walks panes and docks | **built** 2026-12-24 (§0, "The workspace"): one to four areas, across or down, both dividers; Ctrl+1 to Ctrl+4 walk the areas (F6 is the table's "open model"). A tab is dragged onto another area by the pointer since C4. Both dividers dragged to both limits (20 and 80 of 100) and back with four tables open, 2026-12-24: no control past an area's edge after the mend noted under C4 |
| C4 | Document tabs: pin, move between panes, close others / to the right, a searchable list of all open, a preview tab that is replaced until edited, Ctrl+Tab by last use | 40 open documents stay findable in two keys | **built** 2026-12-24 (§0, "The tab row"): pin, drag along the row and onto an area, Close others and to the right, Ctrl+Shift+T, Open documents with a typed filter, a look that is replaced until used, Ctrl+Tab by last use. Seen with six tabs. **Measured 2026-12-24** in the real window (debug build, 1500×900): forty tabs of one client (4 tables, 34 files) hold 76 MB and a tab comes to the front in 14 ms (median; worst 34 ms; from the ask until two frames are drawn); Open documents lists all forty, fits the window, scrolls, and a typed word narrows it. Twenty-two tabs of two clients that share table names: 63 MB and 27 ms in one area, 160 MB and 63 ms (worst 122 ms) in four. Two things found there and mended: with the second client in front, Find listed the first client's table of the same name first, so Enter opened the wrong client's; the client in front now comes first among equal names and another client's open tab goes after the files (`findRules.ts` `frontFirst`, `tabsApart`, `tests/ui/findRules.test.ts`). And in an area 285 px wide (four areas, a divider at its limit) a table's quick filters were cut off; they go to a second line (`QuickBar.tsx`, `.quick-bar`, `tests/ui/panes.test.ts`). Not run: four clients at once, an auxiliary window |
| C5 | Navigator: many clients, each folds; search over all; pin, give a name of your own, a colour tag, order by hand, groups; recent and pinned records | six clients open: any page of any client in three keys; names and order survive a restart | **built in part**: folding, a name of your own, pin, order by hand (2026-12-22/23, `src/components/clientsRules.ts`). **Added 2026-12-24** (`tests/ui/clientGroups.test.ts`): a colour tag of five named colours, shown as a dot that has its name in the tooltip and to a screen reader, chosen in the row from the client's menu; groups by name (a heading with its count where a group begins; the pinned first, then those in no group, then each group by name; a client is moved by hand inside its group only, and the refusal says so); a filter box over the open clients by name, own name, path, profile (in full or as the row's chip writes it), tag or group, with "n of m" in the heading and a line when nothing matches. Tags and groups are kept with the rest, part by part, and what an older run kept still reads. Seen in the real window with two disposable clients: the menu's two lines, a group typed and its heading, a tag chosen, the filter by tag, group and nothing, and all of it back after a restart. **Mended 2026-12-24 (found in review, each seen in the real window or held by a test):** a name or group box left by a click elsewhere keeps what was typed and leaves the keyboard where the click put it (it was pulled back to the client's name); an IME's Enter ends nothing; a press let go outside the list carries nothing later; with the list narrowed, one place up or down passes the next client that is seen; a client opened while the list is narrowed empties the box; a group's only client can change the group's capitals. **Open:** six clients at once were not opened; recent and pinned records; a group cannot be folded or renamed as a whole |
| C6 | Layouts: saved by name, presets (Edit, Review, Art, Database, Compare), remembered per kind of document, reset, restored on start | a layout survives a restart; reset brings the first one back | **built in part** 2026-12-24 (§0, "The workspace"): named layouts that survive a restart, the five presets, reset. **Added 2026-12-24** (`tests/ui/detailsByKind.test.ts`): a named layout keeps where Details stands with it (one kept before Details had places leaves it where it is), and Details is shown or hidden for each kind of document by itself: hiding it beside a table leaves it beside a client's files, and each choice is kept between runs (`drawer/rules.ts` `chosen`; what an older run chose holds for a kind until that kind gets its own). Seen in the real window: hidden beside the client, shown beside the table, both ways round; a layout named with Details at the left brought it back there from under the areas; a preset left the place alone. A layout laid over the tabs sets Details for every kind. **Ruling:** the kinds are the two Details stands beside (a client's files, a table); the areas and dividers are not switched by the kind of the tab in front, because a tab chosen in another area would then rearrange the window under the pointer. **Mended 2026-12-24 (found in review):** a layout keeps Details as it is on screen, chosen or as the studio starts it, and keeps its place whatever tab it shows (with References or Problems in front it kept nothing, though the window said it would); a layout that shows Details unfolds a panel folded to its strip (`layouts.ts` `placingLaid`). Seen in the real window: a layout kept with Problems in front at the left, Details moved right, the layout laid: Details at the left again; the Edit preset over a folded panel: unfolded. Open: restoring which documents were open is the session offer's (`features/workspace/lastSession`, not changed here) |
| C7 | Maximise the editing surface (F11, double click on a tab) and back | every document kind | **built** 2026-12-22 (`src/components/surface.ts`): F11, the View menu, a double click on a tab and a button in the title line; the sidebar, the status line and Details step aside and stay mounted, so nothing open is lost. Seen with a table in the real window, out and back. Not yet tried on each other document kind |
| C8 | The inspector: Properties of what is chosen, with a search box, groups that fold, shared or "mixed" for many, lock to one thing | a row, a file, a model part, a change each fill it; many rows show shared values | **built in part** (status checked against the code 2026-12-24): Properties shows a table's facts and the chosen row's values, and a client file's details (`drawer/PropertiesPanel.tsx`, `Inspector`). **Added 2026-12-24:** a box that finds any of the row's values by the column's name, its key, the value or the name read for it, over all of them and not only the first sixteen (`drawer/rules.ts` `fieldsFound`, `tests/ui/studioKeys.test.ts`); what is typed stays while other rows are chosen. Seen in the real window on an item of 56 values. Open: no groups that fold; several rows chosen say only how many (no shared or "mixed" values); no lock; a model part or a change does not fill it (Details stands only beside a client's files and a table) |
| C9 | References and dependencies: what uses this, what this uses, across tables, models, textures and maps | an item shows its shops, drops, quests, sets, icon and model, each opening beside | **built in part** (status checked against the code 2026-12-24): References in Details lists what the chosen row names, each with Go to (`drawer/ReferencesPanel.tsx`); what uses a row or a file, across tables, files, texts and maps, with its impact, is the Uses window (`features/uses/UsesLayer.tsx`), reached from a row, from Find and from a client's files. Open: "what uses this" is not inside Details; Go to selects in place and does not open beside |
| C10 | Changes, History (steps to any point, by name), Problems (all open documents, filtered to the one in front) | each is a panel; History exists for every editor | **built in part** (status checked against the code 2026-12-24): Changes is a panel over every open document with unsaved work plus the front table's list (`drawer/ChangesPanel.tsx`); a table's named snapshots are the History window (`features/history/HistoryLayer.tsx`), opened from Changes and the Edit menu; Problems is a panel of the front table and its client's checks. Open: History is no panel and is of tables only (a text sheet has undo and redo, no named steps); Problems lists the front table's problems one by one and no other table's (**added 2026-12-24:** under them, every other open table with what the same check found, "No problems" or its errors and warnings, each a press that brings that table to the front; at most twelve are checked and the rest are counted, `drawer/rules.ts` `otherTables`, `tests/ui/problemsOthers.test.ts`; seen in the real window with two tables of one client, each listed under the other); a text sheet, a picture or a sound has no check to list |
| C11 | Output, Jobs and a notification centre: a message that left the screen can be read again; a job shows what, how far, and Cancel where safe | nothing said is lost; a long job never blocks typing | **built in part.** Output (filter, level, follow) and Jobs (what, how far, Cancel while it runs) stood already (`components/jobs/SessionPanel.tsx`). **Added 2026-12-24: Messages** (`messageRules.ts` `saidWith`, `tests/ui/messagesKept.test.ts`): every message is written down when it is said, with its time and kind in words, and read back newest first in a third panel of the bottom bar, also from the View menu and Find; "Warnings and errors only" narrows it; the newest 300 of a run are kept. Before, a message pushed out by newer ones or gone by itself could not be read again. Seen in the real window with a real message. **Added 2026-12-24 (night):** the bar's Messages entry counts the warnings and errors not looked at yet (`messageRules.ts` `unreadOf`; what only informs is not counted); opening the panel reads them, and while it is open nothing is unread. Seen in the real window: none after a note, 2 after a warning and an error, none once opened and while open, 1 after a warning said when it was closed again; 1024 wide. Open: the list is of one run (nothing is kept on disk); that a long job never blocks typing was not measured |
| C12 | The command list: every command, table, record, file and setting; says each key; says why a command is off | a test: no command without a name, a menu place and a reason when off | in work 2026-12-22: 36 commands, each with a name, a menu place, a reason when off and its keys where it has any (`commandRules.ts`; tests hold all four). Find and the menus list the same commands. **Counted 2026-12-24: 65 commands.** Find also lists open tabs, a client's files, records, texts and tasks (`features/findMore.ts`). Left: a setting is not found by its name (only "Open Settings"); the commands' keys cannot be changed (the 3D map's can, `lib/keyBindings.ts`) |
| C13 | Keyboard: a visible ring, a set order, Esc backs out one step, F1 lists the keys of the view in front, keys can be changed, conflicts are said | every surface used start to finish without the pointer | open (status checked against the code 2026-12-24): the focus ring is one rule for every control (`styles/index.css`, a test holds it); F1 lists the keys of a table only (`features/table/shortcuts.ts`); keys can be changed, and a conflict is said, for the 3D map's commands only (`lib/keyBindings.ts`). **Added 2026-12-24:** F1 where no view took the key lists the studio's own keys (`components/studioKeys.ts`, `KeysOfStudio.tsx`): every command that has a key, under its menu, and the few keys that are no command, filtered as you type; also "Keyboard shortcuts of the studio" in the Help menu and Find. The lines come from the command list, so a key is written once. Seen in the real window: on a client's page the studio's list; with a table's grid in hand the table's own list and only that one. Not built: a list of its own for a texture, a sound or a model view; changing the studio's own command keys; (Alt or F10 to the menus is built since, C1); a pass of every surface without the pointer |
| C14 | The write destination, unmistakable: in each document's title line and in the status bar, in words with a mark of its kind (change list, client file, server file, database); a live server in red; said again on the save button | no document without it; a screenshot of each kind | in work 2026-12-22: a table's write destination is in the title line, in the status line's own words and with a mark of its kind ("Save goes to EP5's change list", "Save writes Item.SData", "Read only"); seen for a client's table. Left: the other document kinds (a client's files, a server file, a database row, a map), a live server in red, the words on the save button; 2026-12-22 also a client's page ("Save on this page writes into EP5") and a file of a client ("EP5 is written only by Save on its page"), `statusRules.ts` `pageTarget`, seen in the real window. **Added 2026-12-24:** a 3D scene, which has a save of its own, says it too: "In no file yet: Save asks where" until it has a project file, then "Save writes blade.shmodel" with the warning mark and the whole path in the tip (`statusRules.ts` `sceneTarget`, the tab holds the file the scene's own view names, `tests/ui/commands.test.ts`); both seen in the real window, the second after a save into a disposable file. Its file is set on the scene's own page, so the words are not a button. A table opened from a file on the disk is the "Save writes Item.SData" case above. Open: a server file, a database, a map (the 3D map keeps its own save line, untouched); the words on each save button |
| C15 | The world editor joins the shared frame | the owner's decision: its files are frozen | **owner's decision** |

## 5. Every surface (tasks D)

Each surface gets four things, in this order: a picture of it as it is (both themes), a written assessment, the
redesign, and a check in the real window. "Seen" below means looked at in the real window on 2026-12-22. A surface
not seen yet has no assessment here: none is invented. Its first task is the look (A2).

| # | Surface | Assessed | What is wrong today, where seen | The redesign |
|---|---|---|---|---|
| D1 | Welcome and first launch | seen (Home); **redesigned 2026-12-22**, seen dark and light | a headline and artwork take a third of the window; four "open" links, two lists; nothing says what to do first with a client | a start page of work: carry on (unsaved and recovered first), open a client as the one main action, recent records and pins; first launch walks one edit from search to review. Done so far: the band is half its height with the owner's mark, what was left open and recent clients come first as one-line rows, "Open a client archive…" is the one main button with the other ways under it. The 3D figure is no longer on Home (`Knight.tsx` is kept, unused: the owner's to bring back or remove). Still open: recent records and pins, recovery on this page, the first-launch walk |
| D2 | Project and client management | seen; in work 2026-12-22: the tables list is one line a table; a client's pages are listed once (the rail), and its own line says where the page is ("EP5 › Tables") and holds the Client, Server and Databases menus, seen on all six pages in dark | a client's pages are listed three times (the tree, a Client / Server / Databases strip, and a strip of its pages); its tables are a column of two-line cards, 9 to a screen of 305; the maps list paints an orange "No .svmap" on every row, a warning colour for the ordinary case; the panel at the right shows the client's file counts whatever is chosen; no name of your own, no order, no grouping. Done so far: a table is one line (its name, then its file), Quick edit's ten in two columns without cards: the page that showed 9 tables now shows all its groups on one screen (seen, dark) | the navigator of C5; a client's own page says what it is, what it holds and what is unsaved |
| D3 | Resource browser (Client folder) | seen (top level) | 14 files in a box with two thirds of the page empty; "open as" is a pair of icons with no words; no path bar, no filter, no preview; inside the archive not looked at yet | a path bar, filters as chips, a preview of what is chosen, favourites, right click, many chosen at once |
| D4 | Archive management | seen 2026-12-22 (dark, light); first step: the four-line warning about the old Data File Tools is one line that opens | a folder tree, a file list and the change list under it, already a file manager; a long paragraph stood above it on every client; the tools row is nine icons without names until pointed at | what the archive holds, what is staged and what a save writes, in one view |
| D5 | Global search (Find) | seen 2026-12-22 | a layer over the window; finds a file by its whole name, a record by number or name, a command by its words; says "nothing here is called" with no next step; the commands it lists are the menus' own since 2026-12-22 | part of the command list; results stay as a panel, each opening beside |
| D6 | Quick edit | seen | a card fixed to the left rail, over the page; 12 of 32 fields; cannot stay open | the same search in the command list; the record as a panel that stays, docks and follows what is chosen |
| D7 | Data grids | seen (dark and light); first step 2026-12-22 (the head folds by its own width) | the head breaks into three lines beside a pane, in both themes; the kind filter is cut after two names; two filled buttons; the first row is numbered 0 | the frame of C1; frozen and grouped columns kept with the layout; three densities; filter chips; right click on cell, row and column head; many chosen and changed with a preview |
| D8 | Record forms | seen 2026-12-22 (an item) | a window over the whole workspace: the model turning, the game's shop text, a chart against its peers, and the form in groups with a search box and "Jump to group": the strongest screen of the studio. It hides the table behind it and cannot stand beside anything | a panel and a document; a changed field marked at the field with "put back"; a check at the field with the rule and the game's source; the model, icon and references of the record live beside |
| D9 | Item editor | seen (grid, Quick edit) | as D6, D7 | D7 and D8, with the item's icon, model and where it is used always in sight. **Still open against v31 (seen on the first contact sheet, 2026-12-24; reference `finish31-item`):** the head's Details / Workshop / Grid / Compare / Links and the stage's side, Display, Parts, fit and whole-window tools are built (section 0, "The head over the stage"); what the stage still lacks is listed there; in Properties, a model, a name's colour, a colour by number and a grade have their own pickers since 2026-12-24 (`features/table/FormModel.tsx`, `modelLook.ts`, `FormGroups.tsx`: the model by number, by name or by search over the catalog the game reads for the row, the model under the arrows drawn on the stage beside the panel as a draft that writes nothing, Enter or a press writing it as one change; the ten colours of a name as ten buttons; a colour by its number or by eye, written when the well is left; a grade with the items that have it under it; seen in the real window on an item, a monster and a model catalog's row, at 1500x900 and 1100x700, with Undo taking each change back), a weapon skin's model, which another table keeps, and a picture that is not the row's own are still picked in the full editor, a number a choice has no name for is typed among the columns or in the full editor. (Corrected 2026-12-25: "Try a loadout" is built, section 0, "Properties as the reference lays them"; the count of unsaved fields is the line under Properties, "The line under Properties"; the three-step "Try edit" is section 0, "Try edit in three steps".) **Properties as the row's own form, built 2026-12-24 (`features/table/recordForm.ts`, `useRecordForm.ts`, `FormGroups.tsx`):** where the record editor has a form for the row's type (items, monsters, skills, NPCs, mall products and the small tables; a quest keeps its own), Properties shows that form's groups in place of the raw ones: an item's Name and look, Who can use it, Attack and defense, Bonuses, Slots and endurance, Use, Price and trade, Sets and drops, with choices in words, the classes as buttons and the description as text, and under them the row's identity and the columns no field is stored in. It is the same form definition as the full editor's (`record/forms.ts`), so the two cannot drift. A field the row has no place for is not shown. A change is written at once as one change of the table that Undo takes back, to every place the field is stored in (an item's column and its 134-byte record together, by the full editor's own backend call), queued behind a running save; the form's own changes go one after the other, and each reads the row anew from the table right before it writes, never from what is drawn. It is refused, with the typed text in a message that stays, when the value changed under the typing, when the rows moved, when the row could not be read, or when the text is no value of the field. Text typed and not confirmed goes to the row it was typed on when another row is selected. No field is switched off while the row is read again after a change, so the keyboard stays where Tab put it. One press at the panel's head shows every column under its own name again, per list, and "Add the enchant material's name…" stays under the description. The reference stages fields and writes them together ("Stage 1 field"); the studio keeps its own rule that a value is in the table at once and Undo takes it back, and its "Save to change list" is the staging. Seen in the real window, dark and light: a sword's level (a column and the record), attack (the record's bytes alone, the game preview following), faction, a class, price then selling price by going from one field straight to the next, text that is no number, text left in a field while another row was picked, seven Undos back to no edits, the columns and the form again, the field search, and a monster's groups. Only items and monsters were looked at: skills, NPCs and the other types follow the same rule from the same form definitions and were not opened. Also seen: text typed and a class pressed with no wait between (both written), two fields typed and another row picked at once (both on the row they were typed on, the other row untouched), twelve Undos back to no edits. One independent review (one reviewer): nothing critical; two serious points (a change made during a save or another change was refused where it should wait its turn; some fields had no name for a screen reader), two medium (what was drawn could be a moment old when a change was made from it; a row part that could not be read left a form that wrote the rest alone) and four small; all eight are mended, the first three by the write reading the row anew. The reviewer's remark that stands: the panel's tests are rules and source pins, and nothing mounts the component; the real-window run is what exercises it. **Built 2026-12-24:** the Game preview strip under an item's model (`features/record/GamePreview.tsx`, `previewRules.ts`): the item as the game's shop draws its tooltip, by the rules the record editor already had (`tooltip.ts`), from the row as the table holds it now, following every edit and undo; it only reads, folds to its title line and keeps the fold between runs. Seen in the real window (a sword's attack, speed, level, price and endurance; another row; folded and open). The reference shows six number tiles there (and Balance and Models beside it); the studio shows what the game itself shows, and no tile it has no rule for. **Models beside the strip's tabs, built 2026-12-24 (night):** the reference's third entry under the stage ("Compare 3D models") stands beside Game preview and Balance. It is a way, not a tab: it asks the table for the Lineup of the row, as the rail's Lineup does (the row first, the rows next to it in the other slots), and says the same where a list's rows have no models. Seen in the real window: the Lineup opens with the row as its reference. **Balance, built 2026-12-24** (`record/StageStrip.tsx`, `Balance.tsx`, `balanceRules.ts`, `tests/ui/balance.test.ts`): the strip under the model has tabs, "Game preview" and "Balance" for an item, Balance alone for a monster; the tab shown and the fold are kept between runs. Balance draws one number of the selected row (the Lineup's own: attack, the bonuses, prices, slots, endurance, level; a monster's HP, speed, level; only those some row of the group has) among the others of its type, or of every type, as bars in the order of their level, the middle value as a dashed line and in words, the selected row's column lit. The bar under the pointer or the keyboard is named below (one tab stop, the arrows walk the bars); a press shows that row, and a row the table's filter hides is said, not jumped to. It reads the rows as the table holds them, so an edit moves its bar and Undo moves it back; it writes nothing. Up to 2,000 rows are read and 140 bars drawn, and both limits are said ("every 8th drawn · the first 2,000 of 16,949 rows read"). Seen in the real window: an item (79 one-handed swords; every type), a monster (3,087 rows), an edit and its undo, a filter hiding the row asked for, fold and unfold, 1100 x 700, both themes |
| D10 | Monster editor | seen 2026-12-24 in the redesigned window (Monster.SData, 3,087 rows): the grid, the record panel (Identity, Text, Numbers, Flags, the model turning) and the full editor through "Open editor" (Look with the four colour fields, Movement, Attack motions, Pet and effect sizes, what the server has: Stats, Rewards, Drops, three Attacks, Resistances); nothing lies over anything | the full editor is a window over the workspace, as D8 | D7 and D8, with the model, attack skills, drops and where it stands on maps beside |
| D11 | Skill editor | seen 2026-12-24 (Skill.SData, 244 of 374 rows): the grid with its kinds (Character, Noss, Raw), the record panel, and the full editor with the levels of a skill as numbered steps and "All levels beside each other"; Effect and Sound named | as D8 | D7 and D8, with levels of a skill side by side |
| D12 | Quest editor | seen 2026-12-24 (the quests list inside NpcQuest.SData, 2,244 rows): the grid, the record panel, and the full editor (Quest, Flow with "Every link meets", Who can take it, It is offered, While it runs, It is handed in, What comes after, Items and mobs, Texts, Rewards); the NPCs that give and take it are named under their numbers, each with a way to its record; nothing lies over anything | the full editor is a window over the workspace, as D8 | D8 with the quest's steps as a list, its NPC and rewards linked |
| D13 | NPC editor | seen 2026-12-24 (NpcQuest.SData, 1,548 rows; a merchant): kinds (Standard NPCs, Gate keepers, Merchants), the record panel, and the full editor with the body turning, its clip, the portrait, and Goods as Sold items beside Available items; fits at 1500 × 900 and at the window's least size. **Mended:** in Sold items the ID box was 18 px wide beside its two buttons and showed no number (so since the buttons came, before the redesign); a number box is now never under three digits wide | as D8 | D8 with what the NPC sells and teaches, its quests and its places |
| D14 | The other editors (item mall, set builder, blessing ladder, guild house, Episode 8's small tables, model and action lists) | seen 2026-12-24 on an Episode 5 client: the item mall (Cash.SData: its tabs as kinds, the product's form with Items in it beside Available items), the blessing ladder (KillStatus.SData: a faction's levels as a ladder over the level rows), the guild house (a service's form: Service, Cost, What the level gives), NPC skills (as D11), the priest's talk (Entry, Texts), a monster model list (monster.MON: 638 rows, and a model's own sound list with a name's form). **Not seen:** the set builder and Episode 8's small tables, which no disposable client here holds | as D8; a one-record table opens on a "Field, Value" page with one line, a step that says little | each in the frame, on the shared form parts |
| D15 | Comparison and difference views | seen (Review) | three-value conflict is clear; no way to compare two clients or two versions side by side as a view of its own | one difference view for tables, records and files: two or three sides, changes marked at the value, step to next and previous |
| D16 | Texture and icon tools | seen 2026-12-22 (a .dds) | a head with the facts, a tool row, the picture, and an Inspector at the right with its levels: the layout the other viewers should share. Channels are four small letters; no history | the frame; layers, channels and history as panels; the icon sheet as a grid that picks. **Built 2026-12-24** (`features/texture/pixels.ts`, `PixelInspector.tsx`; v31's TEX-002, 004, 005): a Pixel inspector (the pixel under the pointer with the eleven by eleven round it, x and y, its colour as #RRGGBB with a copy button, R G B A; a click or P pins it, the arrow keys move the pin, Shift by eight, Space or P lets go), a Histogram of every pixel of the level on screen (red, green, blue by the square root of the count; how much is fully opaque and fully clear), the levels as small pictures saying which the file holds and which the studio made, and a grid between the pixels from 12 screen pixels each. All of it reads; nothing writes. Seen dark and light on a 256 x 256 DXT1 face and a DXT3 with clear parts. **Built 2026-12-26:** the base beside a lower level under one divider (TEX-003; section 0, "A texture's base against one of its lower levels"). An icon sheet's cells, the channels in an export and the "Canvas" backdrop (TEX-007, TEX-006, TEX-004; section 0, "An icon sheet's cells…"). **Not built:** who owns a sheet's slot, layers and history as panels |
| D17 | Audio tools | seen 2026-12-24 (a 44.1 kHz mono wave) | a head with the facts, the wave with its play head, Trim and level under it, the Inspector at the right | the frame; a wave with a clear play head; history. **Built 2026-12-24** (`features/sound/spectrum.ts`, `SpectrumView.tsx`; v31's SOUND-002, part of 005 and 007): under the wave its **spectrum**, named "Source" with its channel (a Hann window and a 1,024-point transform of the first channel; time as the wave has it, pitch by octaves with marks the sound can hold, the level as colour between −96 and −8 dB; the pointer reads a time, a pitch and a level), shown or hidden by a button; **Peak and RMS** of the decoded samples beside the name (the peak agrees with Trim and level's "Loudest sample"); **Loop**; on the timeline Space plays and pauses and L loops. The wave is decoded at the sound's own rate and without opening an output device. Reads only. Seen dark and light. **Built 2026-12-24** (`features/sound/part.ts`; v31's SOUND-003 in part, 005 and 007 in part): **a part chosen on the timeline** of the sound a trim acts on. A drag chooses it, a press near an edge takes that edge, Shift inside moves it as long as it is, a click still moves the play head; I and O set its start and end at the play head and Shift with an arrow goes one sample. The part is the two times of Trim and level and nothing else: a drag writes the boxes, a typed time moves the part, and only Build makes a replacement of it. It is counted as the backend cuts (whole milliseconds, the start kept and the end not), so the samples it names are the samples Build keeps (seen: 23,550 named, 23,550 kept). Play and Loop keep to it (only reaching its end sends the play head back: one put outside the part plays on from there), and the spectrum shows the same part at the same places. An edge taken, by the pointer or by I and O, writes its own time and leaves the other as it was typed, also when that one is no time yet. One independent review: four findings of middle weight (a press near an edge that did not move nudged it; I and O wrote over a half-typed time; a part to the sound's end was named a few samples short; a click outside the part stopped the playing), all mended and seen again in the window. Not on a sound replaced from a file (its timeline shows the result, not the sound the times are counted in) nor on a read-only one. Seen dark and light, and at 1024 × 700. **Not built:** an edge that snaps to a zero crossing and a view zoomed into the part (the recipe counts in milliseconds; F), gain and fades as sliders (the recipe has a level and no fade), Original against Output on one switch (the Current and the Replacement are two tracks), the list of a folder's sounds beside it |
| D18 | Model and asset viewers | seen 2026-12-22 (an item mesh); **first step built**: the view takes the page and an inspector stands beside it (under it in a narrow pane) with "Another texture", "This file", "Scale", "Move, turn and UVs" and "How the client draws it", each value a labelled box (`LegacyModel.tsx`, `MeshFile.tsx`) | fifteen number boxes in two rows above the view, named only by a word before each group; the model small in an empty black room with no ground, grid or axes; a paragraph in the client's own terms under it | the frame; Outliner, Details, Materials, Clips, History; one, two or four views; the world editor's camera keys |
| D19 | Localization tools | not built (M5); **its ground is laid 2026-12-22**: a table opens in the code page its own texts tell, a client can be given a page of its own that no other client takes, and a table says where its page came from and when its texts may be shown wrong (`docs/ARCHITECTURE.md` ADR-15). Built with the parts the window already has, so any design direction can restyle it without a change of behaviour | texts of a client in another language were shown as wrong letters, with nothing saying why | its design is set here (section 7); its building is M5's. A code page per language file of Episode 8 belongs to it |
| D20 | Database and server management | seen (nothing linked) | an empty page with five lines of small print in its middle and the buttons that act (Choose…, Add…, Connect…) far away at the top right (first step, 2026-12-22: each empty page now holds its one main button, seen in the window); a connected one not looked at yet | a connection's page: what it is, whether writing is on, in the colour of its kind; the statements before they run |
| D21 | Patch management | seen 2026-12-24 as far as its first dialog (a client's Patches row opens "Make patch": the changes since the last patch, an earlier patch with them, or every file of a folder; the files it would hold; the patch's number and name; a destination outside any client). Closed without making one: the folder is chosen in a Windows dialog, which a test does not drive | | what a patch holds, what it changes in a client, a patch that undoes it |
| D22 | Change review and verification | seen | a pane that stayed beside another tab (corrected 2026-12-22); the plan reads well; the read-again result is a paragraph | a panel of its document; each place a row with its state mark; the record one click away. **Built 2026-12-24 (the reference's Change centre, `center27`):** Review all is a page under the title line (`features/reviewAll/ReviewAllLayer.tsx`, rules in `centre.ts`): at the left the work is narrowed by kind (all, needs attention, tables, other documents, change lists, server values) and by client, each with its count; in the middle stand the documents under their clients, each with its tick, where its save goes and its changes before and after, and each client's change list with what waits in it; a find box looks in names, fields and values; at the right stands the change chosen, with Show in the table and the table's own Review. Every action of the window it replaces is kept (a tick per document, Tick all and none, Save the ticked, the own Review), a ticked document a filter hides is named beside the Save button, and Review all stays lit while a change list holds something though every document is saved. Seen in the real window with two clients, three unsaved tables and a change list: each filter, the find box, a change chosen and shown in its table, a tick taken off, Escape giving the keyboard back to the button, Save the ticked, and the page afterwards with the two change lists alone; dark and light. An independent review (one reviewer) found one serious and seven smaller points; seven are mended and seen again in the window (the note that a hidden ticked document is saved too stands in a place of its own and is whole at 1100 wide; a table with more changes than are listed is never said to hold nothing; Show in the table stays put and says why when its row is no longer known; Tab stays inside past a folded change list; a press on the tab in front closes the page), and one is left as the old window had it (the tick stands inside the folding head of its document). **Still open against v31:** the reference lists one line per change with the record's picture and marks an entry checked without saving; text drafts and copy plans are kinds the studio does not keep as work of their own; session history and file changes are not on this page's head (Checkpoints is, since 2026-12-24: see D24) |
| D23 | Settings and preferences | seen | has sections and a search box (kept); every group is a card with a head; explanations run to three lines of small print; Keys is both a section and a dialog over it; theme is not here but in the left rail | one page with a search box; every key editable; density, theme and motion at the top. **Built 2026-12-24:** the page opens with a group "Look": the theme as two radio buttons (one stop, the arrow keys choose) and a switch "Less motion" of the studio's own, kept on this PC and applied before the first frame (`lib/motion.ts`, `lib/useMotion.ts`, `tests/ui/theme.test.ts`). With it on, nothing slides or fades whatever Windows asks, and a record's 3D preview stands still until it is turned by hand. Seen in the real window: the arrow keys change the theme and the keyboard stays on the chosen one; with the switch on, 0 of 568 parts carry a transition (62 without); the choice is still on after the window is closed and opened again; an item's preview stands still with it and turns by itself without it. Not seen running: a preview that is turning at the moment the switch goes on (the rule is in `ModelViewport.tsx` and held by a test). Open: density for the whole studio (B4), every key editable |
| D24 | Dialogs, notifications and recovery | seen (recovery, the Keys dialog). **Built 2026-12-24:** recovery is among the first things on the start page and on a client's page: the tables that hold edits a stopped studio left are listed before any is opened (seen in the built app: the list, Open the table, Bring back, and the list gone afterwards) | the Keys dialog is three topics in one scrolling box; recovery reads clearly; the row was named by a number the grid counts otherwise (corrected 2026-12-22, with a Show button); messages vanish | questions only in dialogs; every message kept in the notification centre; recovery as the first thing on the start page. **Checkpoints, built 2026-12-24 (the reference's `checkpoint28`; `src/features/checkpoints`).** A page under the title line, reached by its command (Find and the Edit menu) and from the change centre's head; the two pages give way to each other. A new checkpoint keeps each ticked open table under one name (at first the tables that hold unsaved changes are ticked); a checkpoint is every snapshot of that name among the open tables, of any client. It is built on the History the tables already have (`table_history.rs`: one snapshot is one whole table, in the studio's own folder on this PC), with no new store and no new backend call. A checkpoint shown lists its tables with when each was kept, what putting it back would change and a decision (Ready, Same as now, Read-only, Not read), narrowed by decision, by client and by a find box. The ticked ready ones are reviewed at the right, confirmed, and put back one after the other, each as one change of its table at the revision it was looked at; each result has an Undo while the table's last step is still that put-back. A checkpoint is removed after a question asked at its head, with the way out in front. One call of the page runs at a time, also across a page closed and opened again meanwhile, and what a call did after the page was left is said in a message. Seen in the real window, dark and light, 1500 and 1100 wide, with two clients and three tables: kept, both tables changed, both Ready, put back, one taken back, a second checkpoint removed, Escape answering a question before it closes the page, the keyboard staying inside, and the checkpoint still listed and Ready after the studio was started again on the same profile. Two independent reviews (one reviewer each): the first found three serious and seven smaller points, the second none serious and six smaller; all sixteen are mended. **Found, and said on the page before a large put-back:** crash recovery holds 64 MiB of a table's steps since its last save (`table_journal.rs`), and a put-back is a step as large as its table (the item table's snapshot is 18 MiB), so after one or two the table says that recovery holds its steps up to there only; saving the table starts it again. That is the History's own behaviour since it was built. **Still open against v31:** the reference lists every kept field with its current and its kept value and takes a decision per field; a snapshot here is a whole table, so the page says which lists of the table differ and puts a table back whole (a field by field comparison needs a new backend call); a table that is closed is not listed until it is opened; pictures of the records are not drawn |

| # | Task | Done when | State |
|---|---|---|---|
| A1 | "Before" pictures: the last released build (0.1.2, gold), every surface, both themes | a folder of named pictures | **done in part** 2026-12-24: 39 named pictures of the inherited tree's build, 19 surfaces and menus, each in dark and light at 1500 × 900 (private evidence, `before`). Not among them: the record editors, the media pages and the review, which that walk did not open |
| A2 | A look at every surface of D1 to D24 in the real window, both themes, and its assessment written here | no "not seen" left in the table above | **walked 2026-12-26** (§0, "The final walk"): 35 stops in the real window, each pictured in dark and light at 1500 × 900 and 1100 × 700, beside the v31 picture of the surface where v31 has one. Not pictured: D23 Settings (the tests take no picture of it), D19 (not built), a connected D20 and a server folder (none is set up), a second window (not built) |
| D1–D24 | Each surface redesigned as its row says | its own list of checks in the real window, both themes, by keyboard alone, at 1280 and 1920 wide | open |

## 6. The work itself (tasks E)

For each main job the ten questions of the brief are answered in the design, and the job is timed and counted in the
real window before and after (actions and seconds, the same client, the same starting point).

| # | Job | Cut out or made automatic | Stays in sight | Guard against a mistake | Measured |
|---|---|---|---|---|---|
| E1 | Open a client and find one item | the client opens on its start page with its search ready | the client's name and episode | a client of another episode than its tables say is flagged | **measured** 2026-12-24 (§0, "E1 to E10"): 3 actions, 1.28 s before and 1.23 s after |
| E2 | Change one value and save it (the signature job) | no table tab needed; Review opens with the plan made | where the save goes; what is unsaved | the plan; refusal when anything moved; read again after | before: counted on 2026-12-22 as 6 actions from the search to the save. **Measured** 2026-12-24 from a cold start (§0): 10 actions, 3.30 s before and after; the bottom bar now says what waits |
| E3 | Change one value in many rows | choose, type once, preview each row | how many rows, which filter | identity fields never changed in bulk; preview before apply | **measured in part** 2026-12-24 (§0): Batch edit of five rows and one Ctrl+Z, 12 actions, 2.39 s before and 2.40 s after. Not run: the paste (it needs the clipboard, which the tests leave alone) |
| E4 | Make a new item from an old one | Clone with the next free number, its icon and model carried | what was copied and what must still be set | a number or name another row has is said at the field | **measured** 2026-12-24 (§0): Duplicate on a monster's row, 5 actions, 1.20 s before and 1.16 s after |
| E5 | Review, save and confirm | one button; the record kept by itself | each place and its state | nothing sent twice; unknown outcome never tried again by itself | **measured** 2026-12-24 (§0): 17 actions, 5.84 s before; 16 actions, 5.55 s after; both builds wrote the same bytes |
| E6 | Come back after a crash | recovery offered on the start page, not only in the table | what was left, when | "Bring back" is undoable; typed text is copied, never applied by itself | **measured** 2026-12-24 (§0): 4 actions before; 2 after the mend (the client's page lists the table without being asked) |
| E7 | Compare two clients or two versions | pick two; differences only | both sides, in step | read-only unless asked | **not measured**: the route goes through a Windows file window the tests do not drive. Compare values between two rows of one client is built and seen (§0, 2026-12-26) |
| E8 | Bring in a model or a texture | drop it on the part; converted and checked on the way | the game's limits it must meet | refused with the reason before anything is staged | **not measured**: a Windows file window the tests do not drive |
| E9 | Connect a server's database | found from the server folder when it can be | whether writing is on | a live server in red; writing off until switched on | **not measured**: no connection is set up, and none is made without the owner |
| E10 | Make and undo a patch | from the change list in one step | what the patch will change | a patch that undoes it is made with it | **not measured**: a Windows file window the tests do not drive |

## 7. What M3 to M9 inherit

Each later milestone builds on the tokens, parts and frame of M2. Its design is set here; its building stays where
it is planned and is tracked there.

| Milestone | Design requirement set by M2 | Still to build, tracked in |
|---|---|---|
| M3 Proof | evidence levels (documented, tested, real file, game) as one mark with one look everywhere | M3 |
| M4 Search and plans | results as a panel; one plan over several tables in the review panel's form; named history in the History panel | M4 |
| M5 Forms and translation | every family on the shared form parts; a translation editor as a grid of languages side by side with missing and too-long marked | M5 |
| M6 Assets | one asset document in the frame with Outliner, Details, Materials, Clips, History | M6 |
| M7 Modelling | tools in the toolbar's tool slot, options beside it, numbers as number fields, the four-view layout | M7 |
| M8 Restore, batch, patches, mapping | batch work as a job with a preview; "what must start again" as part of every save's result | M8 |
| M9 Command line, packs, installers | the installer and first launch in the studio's look; notices as a page | M9 |

## 8. Proof before M2 is called done (tasks G)

Tests cannot show that a screen is good. Each line below is done on the real desktop program and leaves pictures.

| # | Check | How | State |
|---|---|---|---|
| G1 | The real program runs every surface | the debug build, driven through its DevTools port, with a profile of its own | **run 2026-12-26** for what one disposable client reaches: 35 stops, none with a console error (§0, "The final walk"). Not run: Settings, a connected database, a server folder, an old client's map in this walk (seen 2026-12-22) |
| G2 | Before and after pictures of every surface | A1 against the same list at the end | **in part**: the 19 surfaces of A1 have a picture from before and one from the final walk; the others have the final picture and v31's only |
| G3 | Representative screens beside the world editor | needs a client with a server map to open the world editor: none is among the samples used here | **blocked** until the owner names one |
| G4 | A full workspace: four clients, twenty documents, four panes, docks in use | the sample clients of four episodes | **run in part** 2026-12-24 and 2026-12-26 (§0, "The workspace" and "The window checks that were still open"): two clients of two episodes, 22 documents in one and in four areas, forty documents in one area, each timed; both dividers to both ends. Not run: four clients of four episodes at once |
| G5 | Dark and light | every picture in both | **done** 2026-12-26 for the final walk: each of its 35 stops in both |
| G6 | Small and large windows: 1024 by 700, 1280 by 720, 1920 by 1080, 2560 by 1440, 3440 by 1440 | pictures at each; nothing cut or wrapped | **run in part**: six surfaces at 1280 × 720 to 3440 × 1440 on 2026-12-24 (G7's run); the final walk's 35 stops at 1500 × 900 and 1100 × 700, none wider than its window. Not run: every surface at the five sizes named |
| G7 | Scaling 100, 125, 150 % | in the window's own view at each scale factor; on Windows' real setting only by the owner or with their yes (it is their display's setting) | in work. **Run 2026-12-24** in the window's own view (the page laid out at the screen's size over the scale, never under the window's least size of 1100 × 680): Home, the Item grid, the record view of items, a texture, Files and the sound editor, each at 1280 × 720, 1366 × 768, 1920 × 1080, 2560 × 1440 and 3440 × 1440 at 100 and 125 %, the three larger at 150 %, and 1920 and 2560 wide at 200 %: fourteen layouts a surface, and in every one the page fits its window, no control lies over another, none is cut by the window's edge and no button is too small for its words. **Run later that day,** the same fourteen layouts each: the Clients page, the Tables page, the quest editor's dialog, a model and an effect; nothing over another, cut or too small in any, and the two 3D views' one finding (a canvas at the old screen's ratio) is mended under B11. **Not run:** Settings, the other editors' dialogs, the scene page and the mesh editor; Windows' own setting (the owner's display); and whether hairlines stay sharp (B11) was not judged from these |
| G8 | Keyboard alone, and a screen reader's names | each surface start to finish; names read from the accessibility tree | **in part**: each slice was driven by keys in its own window runs and a test scans for unnamed icon buttons; no pass of every surface by keyboard alone was made, and no screen reader was run |
| G9 | Clipping, overflow, resizing | every divider to both ends; the longest real names in the samples | **run in part**: the areas' two dividers to both ends (2026-12-24); the final walk measured no page wider than its window at either size. Not run: every panel's divider, the longest names as a pass of its own |
| G10 | The jobs of section 6, counted and timed before and after | same client, same start | **run for E1 to E6** 2026-12-24 (§0, "E1 to E10"); E7, E8 and E10 not run (a Windows file window), E9 not run (no connection) |
| G11 | An independent critical review | a reviewer given the pictures and the brief, not the reasoning | **first round run** 2026-12-22 on 13 pictures: 25 findings, listed under this table with what was done about each. **Second round run** 2026-12-26 on the final walk: a visual reviewer (72 pictures against v31), a usability reviewer (45 pictures and the source) and an engineering reviewer (32 files), none given the builder's reasoning; no critical finding; §0 "What the three reviews of the final walk said" |
| G12 | What the review finds is corrected | each finding closed or written down as left | **done as far as it goes** 2026-12-26: the engineering findings but one are mended and tested, two usability findings are mended, three visual findings were the walk's own and were pictured again; every other finding is written down as left in §0, not closed |
| G13 | The closing report: redesigned, improved to the eye, in structure and in function, faster jobs, where it passes the world editor, where it falls short, what is left, what to do next, with pictures | written from the checks above, nothing from memory | **written** 2026-12-26 as the owner's closing report, from §0 "The final walk" and the reviews under it: the pictures and the side-by-side sheet are private; its verdict is that M2 is built and walked, and is not a page-for-page match of v31 |

**Not decided, and not guessed.** Whether the world editor may join the shared frame (C15); which client with a
server map is used to compare against the world editor (G3); whether a layout travels with a project. Each is asked
before its task and blocks only that task.


### The independent review of 2026-12-22 (G11, first round)

A reviewer who saw only the pictures and the owner's brief. Its findings, most serious first, and their state. Three
pictures it was given were older than the title line (Home and a client's Tables), so its finding 7, "two window
frames", is about the pictures, not the studio.

| # | Finding | State |
|---|---|---|
| 1 | A client's page with unsaved changes said nowhere what a save writes | **corrected**: the title line says it (C14) |
| 2 | "Saved", "Changed" and "Auto-save off" at once on a table: is the edit written or not | **corrected in part**: "Changed" reads "In the change list" and says on pointing that the client's own files are not written yet. Open: one state in place of three |
| 3 | A mesh's and a texture's "Replace…" and "Save … as…" named no destination | **corrected in part**: the title line says what writes into the client. Open: the words on each button |
| 4 | The record form dims the destination and "Apply and close" does not say what it applies to | open (D8) |
| 5 | The category strip of a table is cut and has a scroll bar of its own | **corrected**: no scroll bar; an arrow at each end where there is more, clicked in the real window (`table/QuickBar.tsx`) |
| 6 | The notice of text typed before a stop is tall and its buttons stand in two columns | open; it is a safety notice and stays prominent |
| 8 | Each document kind has a header of its own build | **corrected in part**: a table, a mesh, a texture, a sound, a map, a client and Settings have one height (48), margin (12) and name size; they are still five builds. Open: one part |
| 9 | Home's banner is a third of the page | **corrected**: Home is a start page, no banner (`Welcome.tsx`); seen dark |
| 10 | The shop text shows the two letters `\n` | **not changed: no evidence yet of what the game draws for them** (hard rule 3); to be read in the client |
| 11 | Settings is boxed cards | **corrected**: each section is a heading with a hairline and its controls under it (`ui/SettingsPage.tsx`); seen in the real window, dark. Open: one aligned column of names and controls |
| 12 | The mesh view has no ground, axes, view presets or counts | **corrected in part**: a ground grid of round cells under the mesh, the file's axes, a button to hide them, looks from a corner and along X, Y and Z, and a line of vertices, triangles and the box's sides (`legacy/viewGuides.ts`); seen in the real window. Open: the same in a row's model view |
| 13 | The path in a client's header is cut at its end, losing the file's name | **corrected**: the folder gives up its room first (`EntryName`); not yet seen |
| 14 | Two kinds of drop-down arrow | open (B9) |
| 15 | Quiet buttons read as text; no pictures of hover, pressed and focus in the sample | open (B8, B10) |
| 16 | The View menu did not say what is on; keys written two ways | **corrected in part**: Details, Output, Jobs and the maximized surface carry a mark. Open: "Ctrl+B" in menus, "Ctrl B" in the sidebar |
| 17 | A table's tools at 1024 wide lose their names | open (D7) |
| 18 | A client's menus repeat the sidebar | open (D2); the menus are what the keyboard reaches |
| 19 | "305 tables" above "Tables 9" | open (D3) |
| 20 | The empty Server and Databases pages put the step far from the title | open (D19, D20) |
| 21 | "No .svmap" on every map row | open (D15) |
| 22 | The Record column repeats Name; zeros are slashed; rows are 40 high | **corrected in part**: rows are 32 (26 compact, 40 spacious). Open: the repeated name, the zeros |
| 23 | Details shows large figures and a coloured bar | open (C8) |
| 24 | The sample's captions are cut; blue tokens are named "gold"; light blues outside the approved list | open (B1, B8) |
| 25 | A document's name three times in one window | open (C1) |

### The owner's rejection of 2026-12-22, and the rework

The owner looked at the pictures above and rejected the look: too close to the old one, different but generic, and
unfinished, on all four of Home, tables and the grid, a client's pages, and the 3D and picture viewers. The look that
was there is a starting frame only. What changed since, each seen in the real window in dark:

- **Flat planes, hairlines.** No bevel, gradient or raised band anywhere: a plane is one of the three graphites and
  is parted from the next by one line (`--edge-light`, `--raised`, `.studio-panel`, `.studio-heading`).
- **The work goes edge to edge.** No margin, corner or border round the workspace.
- **The frame.** Title line, sidebar and status line are one band of `#0E0F12` round the work; its hovers and lines
  come from `--chrome*` (index.css). A navy frame (`#04101F` as a surface) was tried and taken back the same day:
  that colour is the ink on blue, not a surface.
- **Tabs** are square, as high as their row, with a 2-px blue line on top of the front one.
- **Home** is a start page: what to open at the left, recent work at the right; no banner.
- **Rows** of a table are 32 high, and a client's folder is one flush list.

Not yet: the light theme of all of this; docks and four panes; the second review.

### The independent review of 2026-12-22, second round (G11)

A second reviewer, given 21 new pictures (both themes, 1500 by 900 and 1024 by 700) and the owner's words, not the
builder's reasons. Its verdict: "generic" and "unfinished" still hold; a calm shell round pages that were each laid
out by themselves. Strongest: the texture viewer, the grid's body, the Maps list. Weakest: the mesh page at 1024, a
client's Tables page, the empty Server and Databases pages, Home. Two of its pictures were stale (a dialog over the
light Client folder; the dark Maps list before its columns were lined up).

| # | Severity | Finding | State |
|---|---|---|---|
| 1 | critical | At 1024 a mesh's inspector drops under the view, which shrinks to a strip | **corrected, seen in the window** at 1024 by 700 in both themes: the inspector stays beside the view down to a pane 640 wide |
| 2 | critical | In light, the warning that a page writes into the client, and "unsaved changes", are plain grey | **corrected, seen in the window**: one amber fill and line (`.studio-warn`) with its own values in each theme |
| 3 | high | A table's tools at 1024: the Names choice is printed over, kinds and the search are cut | **corrected, seen in the window** at 1024: under a pane of 860 the strip of kinds is one drop-down and its arrows go; nothing is printed over |
| 4 | high | No shared document header: four builds, four heights and orders | open (B9) |
| 5 | high | No visible docks, splits or an inspector open on the grid | open (C2 to C8) |
| 6 | high | A table's save state is said five ways at once | **in part, seen in the window**: the table's own header says it once, on one line ("Saved", then where a save goes); "Auto-save off" is no longer printed. The title line and the status line still repeat where a save goes |
| 7 | high | The texture's and the mesh's inspectors are unrelated designs | open (C8) |
| 8 | high | A client's Tables page reads as a settings web page; the nine tables are listed twice | **corrected, seen in the window** in both themes: one list edge to edge in groups with heads that stay in sight, a name column of one width, each table listed once (D3 stays open for its keys and its inspector) |
| 9 | high | Empty Server, Databases and Effects pages are centred web empty states, two with the same button twice | **corrected, seen in the window** (dark, Server): set at the top left as the page's own first lines, the button once. Effects is not redrawn (D19, D20 stay open for their filled states) |
| 10 | high | Home is a stock welcome page, two thirds empty, repeating the sidebar | open (D1) |
| 11 | medium | Lists are drawn five ways (row heights 26 to 34, with and without heads); search fields three ways | open (B9) |
| 12 | medium | The dark Maps list's heads stand off their columns | stale picture: lined up since (seen in light) |
| 13 | medium | A table's toolbar mixes six control shapes | open (B9) |
| 14 | medium | The kept-typing notice is two rows with buttons on two baselines | **corrected, seen in the window**: the sentence and Remove on one line, each text on its own line under it, every button at one right edge |
| 15 | medium | At 1024 a tab loses its icon, "Create new Item" becomes a bare plus, the status line loses the client | open |
| 16 | medium | The sidebar's top and foot read as leftovers (two boxes, four unnamed icons, version) | open (C1) |
| 17 | medium | The Client / Server / Databases menus of a client's page read as filters and repeat the sidebar | open (D2) |
| 18 | medium | Every page of a client is one tab named "data.sah" | open (C5) |
| 19 | medium | The Client folder's "Open as" glyphs are unnamed and leave holes | open (D4) |
| 20 | medium | A texture says its format four times and has two status strips | open (D16) |
| 21 | medium | In light the 3D view and the texture's checker stay dark | open: a choice, to be made with the owner's eye (models are judged on dark) |
| 22 | medium | The Make patch dialog is web-form styled; its off main button gives no reason | open (D21) |
| 23 | medium | The Record column repeats Name | open (D7) |
| 24 | low | The Maps list's name column takes the width; the explanation is easy to miss | open |
| 25 | low | The two icons left of the window buttons look off | open |
| 26 | low | Light: quiet text and row lines are too pale | open (B2) |
| 27 | low | The main button's fill is heavy; more than one main button on some pages | open (B9) |
| 28 | low | The mark is small and navy in light; Home shows only a wordmark | open (B13) |

Not shown to it, so not judged: open menus, command search, right-click menus, hover and focus, any split, Settings.
