# Data Studio: notes for Claude

One source builds two programs: a native Linux app and a Windows `.exe`. A change must keep both building.

## Build (Fedora)

```bash
./build.sh all
```

| Command | Result |
|---|---|
| `./build.sh all` | Both programs, the page included |
| `./build.sh linux` | `target/release/data-studio` |
| `./build.sh windows` | `target/x86_64-pc-windows-msvc/release/data-studio.exe` |
| `./build.sh setup` | The container image the others build in. Needed once, and again when `tools/fedora-build/Containerfile` changes |
| `./build.sh run <command>` | Any command in that environment |

- Build with this script, not with `cargo` or `npm` on the PC itself: the tools are in the container (Podman).
- `all` takes a few minutes: run it in the background.
- The Windows program needs Microsoft's libraries in `~/.local/share/devoted-toolchain`, put there by `./dev.sh setup`
  in the devoted repository.
- On a Windows PC, build with `cargo tauri build --no-bundle` (`BUILD.md`).

## Check before a change is kept

```bash
./build.sh run cargo fmt --all --check
./build.sh run cargo clippy --workspace --all-targets
./build.sh run cargo clippy --workspace --all-targets --target x86_64-pc-windows-msvc
./build.sh run cargo test --workspace
./build.sh run npm run typecheck
./build.sh run npm run test:ui
```

`cargo test` runs the Linux tests only; the second `clippy` is what shows that the Windows code still compiles.
`an_array_refuses_what_it_cannot_make` (studio-art) has a time limit and can fail on a busy PC: run it alone before
taking it for a fault.

## Code that is right on both systems

- A client's names use `\` and are found in any letter case. Make a path from one with `studio_base::disk::below`,
  never `Path::join`.
- Open a file that is to be held, or replace one, through `studio_base::share`.
- Put what only one system has behind `#[cfg(windows)]` or `#[cfg(not(windows))]`, and have the other say plainly that
  it is not there.

## Still to fix in the Linux app

Not there yet: the 3D Game picture, dragging files out, scripts, FBX import, "Open with", and signing in to SQL Server
with a Windows account. `ROADMAP.md`, gaps 107 to 112, has the cause and a way for each. When one is done, close it there
and take it out of this list and of `BUILD.md`.

`BUILD.md` has the rest of the build.
