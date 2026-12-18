# Data Studio

A desktop tool for Shaiya game data: it opens a client's `data.sah`/`data.saf` (or an extracted client folder), lets you
browse, inspect, extract and edit its files, and writes the changes back into the client or into a patch. Built with
Rust, Tauri 2 and React.

## What it does

- **Clients:** open `data.sah`/`data.saf` or an extracted folder; browse, inspect and extract files, drag them out to
  the desktop, and replace, add, rename and remove files. Saves are checked and written through a temporary file, with
  backups of what they replace. Some encrypted clients open too (see `docs/SAH_RECIPES.md`).
- **Tables:** the client's `.SData` tables (items, monsters, skills, NPCs, quests, sets, merchants, kill status and
  more, Episodes 4 to 8) in a grid and in forms, with names beside ids, filters, batch edit, find and replace, import
  and export, undo across tables, checks before saving, and comparison with another file or client.
- **Models, clips and effects:** view meshes, characters, cloaks, clips and effects; export them as GLB and put a GLB
  back; edit effects; change the format of clips, effects and meshes.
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

The program is `target\release\data-studio.exe`. For development, `cargo tauri dev`.

## Test

```powershell
cargo test --workspace
npm run typecheck
npm run test:ui
```

Some tests read real client files and are skipped unless you point them at a copy: `STUDIO_LEGACY_SAMPLES` names a
folder holding the clients `EP4`, `EP5`, `EP6` and `EP8` (each with its `data.sah` and `data.saf`). Set
`STUDIO_REQUIRE_REAL_DATA=1` to make a missing sample a failure instead of a skip.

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

## Contributing

Bug reports and pull requests are welcome. Please keep changes small and include a test.

## Licence

MIT: see `LICENSE`.
