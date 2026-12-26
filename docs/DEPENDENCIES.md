# What refers to what

Written from the rules (`crates/studio-tables/src/tables/relations.rs`, test `relations_tests.rs`); do not
edit by hand. It says what the studio follows from one record to another, in which tables and episodes,
and what it does not follow. "What uses this" is a whole answer only where nothing of the second list and
no unread table stands in it: the window says so each time, and never shows "none" for what it did not
look at.

## The references that are followed

An episode column says whether the studio has a form of that table for the episode; "-" is a file that is
no `.SData` table of an episode (a server's map, a model list). "Held" says that the made-up client of the tests holds a reference by
this rule, found and missing both, and that the index finds every one of them and nothing else
(`src-tauri/src/checks/graph_tests.rs`).

| Table | Where | Names | How it is followed | 4 | 5 | 6 | 8 | Held |
|---|---|---|---|---|---|---|---|---|
| Items | `Item.fixed_record` | a set | looked up: found or missing | yes | yes | yes | yes | yes |
| Items | `Item.key + model` | a costume | looked up: found or missing | yes | yes | yes | yes | yes |
| Items | `Item.record20` | an item | looked up: found or missing | yes | yes | yes | yes | yes |
| Mall products | `CashItem.item_id` | an item | looked up: found or missing | yes | yes | yes | yes | yes |
| Sets | `Pair16.first + second` | an item | looked up: found or missing | yes | yes | yes | yes | yes |
| Skills | `Skill.previous_skill_id` | a player's skill | looked up: found or missing | yes | yes | yes | yes | yes |
| Sigils (Episode 8) | `Sigil.sigil` | an item | looked up: found or missing | no form | no form | no form | yes | yes |
| A server's monster file | `MonsterEx.attacktype1` | a monster's skill | looked up: found or missing | no form | yes | no form | yes | no: outside a client's index |
| A server's monster file | `MonsterEx.attacktype2` | a monster's skill | looked up: found or missing | no form | yes | no form | yes | no: outside a client's index |
| A server's monster file | `MonsterEx.attacktype3` | a monster's skill | looked up: found or missing | no form | yes | no form | yes | no: outside a client's index |
| NPCs and quests | `ShopItem.type + type_id` | an item | looked up: found or missing | yes | yes | yes | yes | yes |
| NPCs and quests | `Npc.start_quests` | a quest | looked up: found or missing | yes | yes | yes | yes | yes |
| NPCs and quests | `Npc.end_quests` | a quest | looked up: found or missing | yes | yes | yes | yes | yes |
| NPCs and quests | `ItemQuestLink.key` | an item | looked up: found or missing | yes | yes | yes | yes | yes |
| NPCs and quests | `ItemQuestLink.start_quests` | a quest | looked up: found or missing | yes | yes | yes | yes | yes |
| NPCs and quests | `ItemQuestLink.end_quests` | a quest | looked up: found or missing | yes | yes | yes | yes | yes |
| NPCs and quests | `Quest.start_npc_type + start_npc_template_id` | an NPC | looked up: found or missing | yes | yes | yes | yes | yes |
| NPCs and quests | `Quest.end_npc_type + end_npc_template_id` | an NPC | looked up: found or missing | yes | yes | yes | yes | yes |
| NPCs and quests | `Quest.start_item_type + start_item_type_id` | an item | looked up: found or missing | yes | yes | yes | yes | yes |
| NPCs and quests | `QuestItem.type + type_id` | an item | looked up: found or missing | yes | yes | yes | yes | yes |
| NPCs and quests | `Quest.previous_quest_id` | a quest | looked up: found or missing | yes | yes | yes | yes | yes |
| NPCs and quests | `QuestResult.next_quest_id` | a quest | looked up: found or missing | yes | yes | yes | yes | yes |
| NPCs and quests | `Quest.required_mob_id1` | a monster | looked up: found or missing | yes | yes | yes | yes | yes |
| NPCs and quests | `Quest.required_mob_id2` | a monster | looked up: found or missing | yes | yes | yes | yes | yes |
| NPCs and quests | `Gate.map` | a map | named only: no table lists the maps | yes | yes | yes | yes | yes |
| A character's model list (.MLT) | `MappingEntry.mesh` | a mesh of the same file | inside its own file only | - | - | - | - | no: outside a client's index |
| A character's model list (.MLT) | `MappingEntry.texture` | a texture of the same file | inside its own file only | - | - | - | - | no: outside a client's index |
| An item model list (.ITM) | `MappingEntry.mesh` | a mesh of the same file | inside its own file only | - | - | - | - | no: outside a client's index |
| An item model list (.ITM) | `MappingEntry.texture` | a texture of the same file | inside its own file only | - | - | - | - | no: outside a client's index |
| An action list (.ALT) | `ActionEntry.end_mode + next` | an action of the same file | inside its own file only | - | - | - | - | no: outside a client's index |
| A server's map (.svmap) | `AreaMonster.mob_id` | a monster | looked up: found or missing | - | - | - | - | no: outside a client's index |
| A server's map (.svmap) | `MapNpc.type + id` | an NPC | looked up: found or missing | - | - | - | - | no: outside a client's index |
| A server's map (.svmap) | `MapPortal.map` | a map | named only: no table lists the maps | - | - | - | - | no: outside a client's index |

## By the record that is named

### an item

Named by: Items (`Item.record20`); Mall products (`CashItem.item_id`); Sets (`Pair16.first + second`); Sigils (Episode 8) (`Sigil.sigil`); NPCs and quests (`ShopItem.type + type_id`); NPCs and quests (`ItemQuestLink.key`); NPCs and quests (`Quest.start_item_type + start_item_type_id`); NPCs and quests (`QuestItem.type + type_id`).

Not followed:

- The monsters that drop it: drops are the server's, by drop grade (the server's data).
- A monster's quest item (its number is counted within item types 27, 28, 29 and 99) (no rule).
- Episode 8's weapon skins, transformed weapons and sigil effects (no rule).
- Quest and NPC text that names it in words (words in a text).
- Its effect and sound files, and a cloak's cloth profile (files no reader names).

### a monster

Named by: NPCs and quests (`Quest.required_mob_id1`); NPCs and quests (`Quest.required_mob_id2`); A server's map (.svmap) (`AreaMonster.mob_id`).

Not followed:

- The maps that place it: a server's map files, listed under Maps when they can be read (maps: listed under Maps, and no part of what a change reaches).
- A skill that turns its caster into it (no rule).
- Its effect and sound files (files no reader names).

### an NPC

Named by: NPCs and quests (`Quest.start_npc_type + start_npc_template_id`); NPCs and quests (`Quest.end_npc_type + end_npc_template_id`); A server's map (.svmap) (`MapNpc.type + id`).

Not followed:

- The maps that place it: a client's world files and a server's map files, listed under Maps (maps: listed under Maps, and no part of what a change reaches).
- Quest and NPC text that names it in words (words in a text).

### a quest

Named by: NPCs and quests (`Npc.start_quests`); NPCs and quests (`Npc.end_quests`); NPCs and quests (`ItemQuestLink.start_quests`); NPCs and quests (`ItemQuestLink.end_quests`); NPCs and quests (`Quest.previous_quest_id`); NPCs and quests (`QuestResult.next_quest_id`).

Not followed:

- A quest's second and third earlier quests (no rule).
- Quest and NPC text that names it in words (words in a text).

### a player's skill

Named by: Skills (`Skill.previous_skill_id`).

Not followed:

- The items that teach or cast it, and a monster's "skills that never hit it" (no rule).
- Its effect and sound files (files no reader names).

### a monster's skill

Named by: A server's monster file (`MonsterEx.attacktype1`); A server's monster file (`MonsterEx.attacktype2`); A server's monster file (`MonsterEx.attacktype3`).

Not followed:

- A monster's attack skills in the client's own monster table (only the server's monster file has a rule) (no rule).

### a set

Named by: Items (`Item.fixed_record`).

Not followed:

- Nothing but an item's set number names a set in the rules (no rule).

### a costume

Named by: Items (`Item.key + model`).

Not followed: nothing is listed.

### a map

Named by: NPCs and quests (`Gate.map`); A server's map (.svmap) (`MapPortal.map`).

Not followed:

- Which maps there are: no table lists them, so a map's number is named and never looked up (no rule).
- The portals that lead to it: a client's world files and a server's map files (the server's data).

## Files, texts and maps

What a record leads to that is no row of a table. "What uses this" lists these under Files, Texts and
Maps, and a file's "What names this file" lists them the other way. A file is found as the game finds it,
by the name a row gives; nothing is linked because a number, a file name or a translated name happens
to match. The made-up clients of the tests hold each supported route with its edges and its non-edges
(`src-tauri/src/checks/files/uses_tests.rs`, `maps_tests.rs`, `graph_tests.rs`).

| From | To | Coverage | How |
|---|---|---|---|
| an item | Its icon sheet | supported | found, missing, or the sheet the game takes in its place |
| an item | The model it picks, and that model's mesh and texture files | supported | the list its type reads; an item worn on the body, its row in every body's list; a wing or a pet, through its monster template |
| an item | A cloak's cloth profile | unsupported | a profile's control records are no rows of a table |
| an item | Its name and description | supported | Episode 8 keeps each language in a file of its own, and every one that is read is listed, with the languages that have no text; an older client's table holds one language |
| an item | Texts that mention it in words | unsupported | Find searches the texts for words; a hit is words that match, never a reference |
| an item | The monsters that drop it | blocked | drops are in the server's database, by drop grade: the item's grade is shown as not connected |
| a monster | Its model, and that model's mesh, texture and animation files | supported | the record of the monsters' model list it picks |
| a monster | Its name | supported | Episode 8 keeps each language in a file of its own, and every one that is read is listed, with the languages that have no text; an older client's table holds one language |
| a monster | The maps that place it | blocked | the server maps inside the client and those of a linked server Data folder; with no folder linked the window says that a server's maps are not known |
| an NPC | Its model, and that model's mesh, texture and animation files | supported | the record of the NPCs' model list it picks |
| an NPC | Its name and its talk | supported | Episode 8 keeps each language in a file of its own, and every one that is read is listed, with the languages that have no text; an older client's table holds one language |
| an NPC | The client's maps that place it | supported | the NPC rows of every world file of the client |
| an NPC | A server's maps that place it | blocked | the server maps inside the client and those of a linked server Data folder; with no folder linked the window says that a server's maps are not known |
| a quest | Its name and its texts | supported | Episode 8 keeps each language in a file of its own, and every one that is read is listed, with the languages that have no text; an older client's table holds one language |
| a quest | Texts that mention it in words | unsupported | Find searches the texts for words; a hit is words that match, never a reference |
| a player's skill | Its icon sheet | supported | found, missing, or the sheet the game takes in its place |
| a player's skill | Its name and description | supported | Episode 8 keeps each language in a file of its own, and every one that is read is listed, with the languages that have no text; an older client's table holds one language |
| a player's skill | Its effect and sound files | unsupported | no reader of the studio names them from a skill |
| a costume | Its six part rows, and their mesh and texture files | partial | on each body an item wears it on; a costume no item wears draws nothing and lists nothing |
| a map | The records a map file names | partial | from the file: a world file's NPCs, a server map's monsters, NPCs and portals; a map has no row, so nothing is listed from a map's number |

A file a row names stands as one of: found; in the change list, not saved (the list adds it); found as
the file the game takes in its place; missing. A model stands as found, missing (its list was read and has
no such record) or not indexed (its list is not in the client or could not be read). A text stands as its
words, or as missing in a language whose file was read. A list is called whole only when every table was
read; a table that could not be read is named with why.

## Coverage in numbers

| Kind | Supported | Partial | Unsupported | Blocked |
|---|---|---|---|---|
| References by number (the first list) | 26 looked up | 2 named only (maps), 5 inside its own file | 8 with no rule, 3 inside a text | 2 the server's |
| Files, texts and maps | 11 | 2 | 4 | 3 |

Supported means: found by the game's own route, both ways, every state said, and all of the made-up
client's edges found with none added. It does not mean that the game was run: what the game does with a
reference is the owner's check (`docs/GAME_CHECKS.md`).

## How a reference stands

| Word | What it means |
|---|---|
| found | a row of the client answers it |
| missing | the table it names was read and has no such row: the check of links lists it too |
| not indexed | the table it names is not in the client, or could not be read: nothing is known of the row |
| named only | a map: its number is named, and no table says which maps there are |
| not connected | a drop grade: only a server's items have one |

## How far a change reaches

| Word | What it means |
|---|---|
| breaks | it names the changed record itself: after the change the reference leads nowhere |
| follows | it names a record that breaks, or one that follows such a record |

What the game does with a reference that leads nowhere is not established here: the list says what the
tables hold, and the owner's checks in the game say what happens (`docs/GAME_CHECKS.md`).

## What a repair writes

A repair points the references to one record at another record, or at nothing. It writes every reference
listed under "The references that are followed", with these limits:

- A field that says which row a row is (an item's own type and number, a sigil's number, the item a quest
  link is of) is never written: changing it is renumbering the row, not repairing a reference.
- An item's set is two bytes of the item's record, and a costume is the item's model: only those two bytes,
  or the model, are written. The rest of the record and the item's own number stay as they are.
- "Nothing" is written as zeros, and only where the studio reads zeros as no reference.
- A reference that names another record by the time of the write than when the change was shown is not
  written, and then no table of that repair is.
- What is listed as not followed is not repaired either: the studio does not know where it is.

A repair changes open tables only. Each table is saved by its own save, into its client's change list.
