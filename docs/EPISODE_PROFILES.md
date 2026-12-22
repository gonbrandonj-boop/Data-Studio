# Episode profiles

A profile says which form each table (`.SData`) of a client is expected in. The studio checks an open client's
tables against the profile the client was given and lists those in another form. A profile changes how nothing is
read or saved. Code: `crates/studio-tables/src/sdata/profiles.rs` (the registry), `src-tauri/src/legacy/profiles.rs`
(files, commands), `src/features/legacy/EpisodeProfiles.tsx` (the dialog, from a client's Properties).

## Built-in profiles

`ep4`, `ep5`, `ep6`, `ep8`. They are not written down a second time: each table's forms are the formats the
studio's own readers and writers hold for that episode (`sdata/episode.rs`, `targets`), so a built-in profile cannot
say another thing than the code does. Where an episode has two forms of a table (Episode 6's `Item.SData` of 132 and
of 134 bytes a record) both are expected, and a form that is not proven on a real file carries that note.

There is no built-in profile for an episode the studio has no evidenced reader for (Episode 4.5, 7, 9 and later).
The index of a client tells Episode 8 from Episodes 4 to 6 and no more, so no profile is ever chosen for a client:
it is given by hand, and "What its tables say" beside it shows the evidence.

## A profile file

JSON, or TOML with the same keys. No other key is read: a file with one is refused whole.

```json
{
  "registry": 1,
  "id": "my-server",
  "name": "My server",
  "inherits": "ep6",
  "tables": { "Item.SData": "ep4", "Skill.SData": "ep5" },
  "notes": "Episode 6 with older item and skill tables"
}
```

| Key | Meaning |
|---|---|
| `registry` | The registry version the file is written for: `1`. A later one is refused, never half read. |
| `id` | 1 to 40 lower-case letters, digits or hyphens, a letter or digit first. Not a built-in id, not a Windows device name. |
| `name` | 1 to 80 characters, as the dialog shows it. |
| `inherits` | The profile it stands on: a built-in id or another custom profile's id. |
| `tables` | Optional. Table file name to the one form its client keeps it in. The form's short name is shown beside each form in the dialog (`ep4`, `ep6-132`, ...). |
| `notes` | Optional, at most 2,000 characters. |

A table the file does not name has the forms of the profile it stands on. A named table has that one form,
whatever episode the form is of.

## What is refused

Each with its reason, and without touching the other profiles: an unknown key, table or form (the table's forms are
listed); an id that is taken, malformed or a built-in one; a profile standing on itself through others, on more
than 8 others, on one that is not there or on one that is itself refused; a file over 64 KiB or not UTF-8; more
than 64 custom profiles.

A profile holds no key, no path and nothing that runs.

## Where things are kept

- Custom profiles: `%LOCALAPPDATA%\Data Studio\profiles\<id>.json`, one file an id. The folder is read anew each
  time the dialog opens, so a file put right by hand shows at once. A file that does not read is listed with the
  reason.
- A client's profile: `client-profile.json` in that client's work folder under `%LOCALAPPDATA%\Data Studio\places\`
  (or in its project). Never in the client's folder.
- A client kept as a project whose episode was set before profiles existed reads as that episode's profile until a
  choice is made in the dialog. The project's own record is not rewritten; the choice of "None" stands too.

## Not in the registry yet

Text variants and languages, identity representation (packed keys against server ids), widths and limits such as
the enchant cap, enums, code pages, asset roots, server and database mappings, and key handles. None of these is
read from a profile today, so none is a key of the file: a key the studio would not act on is refused instead.
