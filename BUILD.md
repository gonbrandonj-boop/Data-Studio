# Building Data Studio

From a clean Windows machine to a program that runs, and the checks to run before a change is kept. `README.md`
has the short form; this is the whole of it.

## What is needed

| Thing | Notes |
|---|---|
| Windows 10 or 11, 64-bit | The Game picture is Direct3D 11; the file dialogs and the drag of files are Windows' own |
| Rust, stable | Edition 2024 (`Cargo.toml`). Installed with `rustup` |
| The MSVC build tools | The "Desktop development with C++" part of Visual Studio's Build Tools, as Tauri 2 asks |
| WebView2 | Part of Windows 11; on Windows 10 from Microsoft's Evergreen installer |
| Node.js with npm | Builds the page. The run below used Node 26 |
| The Tauri CLI, version 2 | `cargo install tauri-cli --version "^2"` |

No other tool, service, key or game file is needed to build or to run the tests that need no real data.

## Build

```powershell
npm install
cargo tauri build --no-bundle
```

The program is `target\release\data-studio.exe`; it holds the page and needs no other file beside it. Without
`--no-bundle` the installers (NSIS and MSI) are also made, under `target\release\bundle`.

For work on the code, `cargo tauri dev` builds a debug program and serves the page from Vite on port 1420, so a
change to the page shows without a rebuild. `npm run dev` alone serves the page in a browser with mock data.

## Checks

All of these pass before a change is kept:

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets
cargo test --workspace
npm run typecheck
npm run test:ui
npm run build
```

`cargo test` and `cargo build` link `target\debug\data-studio.exe` again: close a debug program that is running
first, or the link is refused.

Tests that read real client files are skipped unless `STUDIO_LEGACY_SAMPLES` names a folder holding the clients
`EP4`, `EP5`, `EP6` and `EP8`, each with its `data.sah` and `data.saf`. `STUDIO_REQUIRE_REAL_DATA=1` makes a missing
sample a failure. No test writes a client's file.

Every map of a client is read and tried from the command line, with no window (`README.md`, "Checking a client's
maps"):

```powershell
target\release\data-studio.exe --test-all <client>\data.sah
```

## The last release build that was run

2026-12-18, on one PC, from this source: `cargo tauri build --no-bundle`, 3 minutes 26 seconds from a tree whose
debug build was already made; `data-studio.exe` of 65,070,592 bytes. Run afterwards: it opened an Episode 6
client's `data.sah` given as its argument, and `--test-all` on four clients gave the same results as the debug
build (`TEST_RESULTS.md`) in 4 to 7 seconds each. The installers were not made in that run.
