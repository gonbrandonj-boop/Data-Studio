# Data Studio: changes

What each release shows in the program: the `- ` lines before the first `### ` are the highlights under "Check for
updates"; each `### ` starts a section of the full changelog, the "What's new" tab. A long line may go on in indented
lines, and may start with a `**short name**`.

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
