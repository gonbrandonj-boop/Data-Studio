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
change to the page shows without a rebuild. `npm run dev` alone serves the page in a browser, where it has no
program behind it: the page holds no made-up data, so nothing that asks the program answers there.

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

The tests that read real client files (144) are marked `#[ignore = "needs STUDIO_LEGACY_SAMPLES, …"]`: a plain
`cargo test` counts them as ignored, never as passed. They run when asked for, with `STUDIO_LEGACY_SAMPLES` naming a
folder that holds the clients `EP4`, `EP5`, `EP6` and `EP8`, each with its `data.sah` and `data.saf`; asked for
without that folder, each fails with "STUDIO_LEGACY_SAMPLES is not set". No test writes a client's file.

```
cargo test --workspace --no-fail-fast -- --ignored
```

runs every ignored test: these 144, and with them the long fuzz and timing runs and the tests of other folders
(each says what it needs, and fails without it; about ten minutes more). From Git Bash, these 144 alone:

```
cargo test --workspace --no-fail-fast -- --ignored $(grep -rhA1 'ignore = "needs STUDIO_LEGACY_SAMPLES' crates src-tauri | grep -o 'fn [a-z0-9_]*' | cut -c4-)
```

Tests that read other real folders (`STUDIO_NOTORIOUS_DATA`, `STUDIO_FOLDER_CLIENT`, `STUDIO_EP6_DATA` and the
like) are not all marked so: some of them still return at once when their folder is missing (`ROADMAP.md`, gap 106).

Every map of a client is read and tried from the command line, with no window (`README.md`, "Checking a client's
maps"):

```powershell
target\release\data-studio.exe --test-all <client>\data.sah
```

## The last release build that was run

2026-12-20, on one PC, from a clean copy of this source (the files git tracks and the new ones, with no `target`,
`node_modules` or `dist`), by the two commands above without `--no-bundle`:

- `npm ci`: 50 seconds. `cargo tauri build` (with `-- -j 6`): 5 minutes 18 seconds, the page's build included.
- `target\release\data-studio.exe`, 68,033,536 bytes; `target\release\world-editor.exe`, 422,912 bytes (the
  console launcher, `README.md`, "Checking a client's maps").
- `target\release\bundle\nsis\Data Studio_0.1.2_x64-setup.exe`, 17,324,508 bytes, and
  `target\release\bundle\msi\Data Studio_0.1.2_x64_en-US.msi`, 24,608,768 bytes. Both carry
  `world-editor.exe` beside the studio's exe, with nothing set for it: the bundler takes every exe of the package.
  Read from the two built here, not from an installed copy: the MSI's file list names it with 422,912 bytes, and
  the NSIS script (`target\release\nsis\x64\installer.nsi`) copies it in and takes it out on uninstall.

Run afterwards with that exe: `--test-all` on four clients gave the debug build's results (`TEST_RESULTS.md`), and a
map of a scratch client was opened, searched, edited, saved and opened again after a restart.

What that run does not show: the PC already had Rust, Node, the Tauri CLI, WebView2 and the two installer tools
Tauri uses (NSIS and WiX, which `cargo tauri build` downloads when they are missing), so these steps were not
tried on a machine without them. The installers were built and not installed, and they are not signed: Windows
will warn about an unsigned installer.
