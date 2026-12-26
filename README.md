# Data Studio

A desktop tool for Shaiya game data: it opens a client's `data.sah`/`data.saf` (or an extracted client folder), lets you
browse, inspect, extract and edit its files, and writes the changes back into the client or into a patch. Built with
Rust, Tauri 2 and React.

## What it does

- **Clients:** open `data.sah`/`data.saf` or an extracted folder; browse, inspect and extract files, drag them out to
  the desktop, and replace, add, rename and remove files. Saves are checked and written through a temporary file, with
  backups of what they replace. Some encrypted clients open too (see `docs/SAH_RECIPES.md`), and a `data.spk` opens to
read: an official client's with the keys built in, a private server's with the key file you set under Keys.
- **Tables:** the client's `.SData` tables (items, monsters, skills, NPCs, quests, sets, merchants, kill status and
  more, Episodes 4 to 8) in a grid and in forms, with names beside ids, filters, batch edit, find and replace, import
  and export, undo across tables, checks before saving, and comparison with another file or client.
- **Models, clips and effects:** view meshes, characters, cloaks, clips and effects; export them as GLB, glTF, FBX
  or OBJ and put a model back from any of the four; edit effects; change the format of clips, effects and meshes.
- **Textures and sounds:** view and replace DDS, TGA, BMP, PNG and JPG pictures in the formats the game reads; play and
  replace WAV sounds.
- **Maps:** an old client's maps and the server's `.svmap` files, with their monster areas, NPCs and portals.
- **Old server files:** link a server's `Data` folder to a client to open its files, and connect to its database
  (SQL Server, PostgreSQL or SQLite) to read and compare its tables. Nothing is written to a database unless you turn
  writing on.
- **Patches:** make a `.patch` of your changes for a client.
- **Checks:** find ids no row has, and models or textures that tables name but the client lacks.

## Build

Needs Windows, Rust (stable, edition 2024), Node.js, the Tauri 2 prerequisites and the Tauri CLI
(`cargo install tauri-cli --version "^2"`).

```powershell
npm install
cargo tauri build --no-bundle
```

The program is `target\release\data-studio.exe`. For development, `cargo tauri dev`. `BUILD.md` has the whole of it: what a clean
machine needs, the checks, and the last release build that was run.

On Fedora, `./build.sh all` builds the Windows program and a native Linux one from this same source (`BUILD.md`).

## Test

```powershell
cargo test --workspace
npm run typecheck
npm run test:ui
```

The tests that read real client files (144 of them) are marked `#[ignore]`: a plain `cargo test` reports them as
ignored and says nothing about real client files. To run them, name a folder holding the clients `EP4`, `EP5`, `EP6`
and `EP8` (each with its `data.sah` and `data.saf`) in `STUDIO_LEGACY_SAMPLES` and ask for the ignored tests
(`BUILD.md`, "Checks"). Asked for without the folder, they fail. No test writes a client's file.
`SHAIYA_CORPUS_DIR` names one more local client (a folder holding its `data.sah` and `data.saf`) for the map, model and
server-map checks. A real `data.spk` check also needs `STUDIO_SPK` (and `STUDIO_SPK_KEY` for a private server's key
file). No game files are in this repository.

## Layout

| Path | What |
|---|---|
| `crates/studio-sah` | `data.sah`/`data.saf` and client folders: read, write, encrypted clients |
| `crates/studio-tables` | `.SData` tables, the table editing model, server maps |
| `crates/studio-art` | Models, clips, effects and maps of the old clients |
| `crates/studio-media` | Textures and sounds |
| `crates/studio-formats` | One front for the format crates |
| `crates/studio-*` | Smaller pieces: base types, crypto, patches, scripts, the view and drag helpers |
| `src-tauri` | The desktop program: commands, state and jobs |
| `src` | The interface (React) |

## The 3D map view

The 3D view of a client's maps is drawn by the studio itself with Direct3D 11 (`crates/studio-worldview`), in a
process of its own: the studio's exe started with `--world-view`. It reads old clients only. No other program is needed.

The map editor built on it (the "map tab": look around, move and place things, terrain, dungeons, water, monsters and
NPCs, undo, safe saving) has a guide for its users: [`docs/WORLD_EDITOR.md`](docs/WORLD_EDITOR.md).

## What is not the studio's own

The fonts are Geist (its licence is shipped with it), IBM Plex Sans and JetBrains Mono, all under the SIL Open Font
Licence 1.1. The interface's small icons are from `lucide-react` (ISC). The page is built with React, three.js and the
other packages `package.json` names, and the program with the crates `Cargo.toml` names, each under its own licence.

## Proposed map changes (Claude, or any other tool)

Every action of a map tab (move, turn, resize, add, remove and paste rows of both halves, set a value, terrain
strokes, paint, roads, scatter, walls, atmosphere, stamps, notes) is a named command. A tool outside the studio, such as
a Claude session, can propose changes; the studio holds no model and no API key. Two starts of the exe only read, and
print JSON (redirect it to a file, as the exe has no console):

```
data-studio.exe --map-commands > commands.json
data-studio.exe --map-read <client's data.sah, or -> <server map .svmap> > map.json
```

The first lists the commands with their arguments, ranges and words. The second prints both halves' rows as saved,
numbered as the commands name them, and the map's `proposals` folder. A proposal is a JSON file in that folder (or one
opened by hand in the Proposals panel): `{ "title", "plan", "commands": [{ "name", "args" }] }`. The panel shows the plan,
draws each command's result on the map as a pending change, and applies nothing until it is approved: per command or all
at once, each as one undo step. A command the studio would refuse shows why and cannot be approved.

## Checking a client's maps

One start reads every `.wld` of a client, of a folder (and the folders below it) or one file, and prints JSON:

```
data-studio.exe --map-check <data.sah | data.spk | folder | file.wld> [ep6 | ep8] > maps.json
```

The same start under other names runs a part of it: `--inspect` and `--validate` read each map and try nothing (what
each holds is printed; the exit code is 1 when one is refused), `--roundtrip` makes the unchanged save alone,
`--test-structural` the 400 added buildings alone, and `--test-all` is `--map-check`.

Each map is read by its client's own rules: field or dungeon, its size, its water layout or `.dg`, and how many rows
each list holds. A map that reads is then tried on a copy: it is saved as it is and read again by the client's
reader; its first place is moved and moved back; and 400 buildings of a new file are added and taken out. Every step
is saved to a scratch file, flushed and read again before it is checked, and each trial must end byte for byte as the
file. No file of the client is written: the scratch folder is a new one under the system's temporary files and is
removed (one that could not be is named in the report). The exit code is 1 when a map is refused or a trial fails,
2 for a wrong start.
In a folder, a link is not followed and a folder more than 64 deep is not walked: each is listed as refused.

A `data.sah` tells its episode. Loose files do not, and most read by both rules, so name it: `ep6` for Episodes 4 to
6, `ep8` for Episode 8.

## Contributing

Bug reports and pull requests are welcome. Please keep changes small and include a test.

## Licence

MIT: see `LICENSE`.
