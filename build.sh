#!/bin/bash
# Builds both programs from this one source, on Fedora, in a Podman container.
#   ./build.sh setup                 once: make the container image
#   ./build.sh linux                 the native Linux app:  target/release/data-studio
#   ./build.sh windows               the Windows program:   target/x86_64-pc-windows-msvc/release/data-studio.exe
#   ./build.sh all                   both
#   ./build.sh run <command>...      a command in the build environment
set -euo pipefail
root="$(cd "$(dirname "$0")" && pwd)"
image=data-studio-build
# The MSVC libraries and Windows SDK, copied from a Windows drive by the devoted repository's "./dev.sh setup".
windows="${WINDOWS_TOOLCHAIN:-$HOME/.local/share/devoted-toolchain}"
# Downloaded crates and npm packages, kept between runs.
cache="${XDG_CACHE_HOME:-$HOME/.cache}/data-studio-build"
podman=(podman)
# Inside a Distrobox container Podman is the host's.
if ! command -v podman >/dev/null && command -v distrobox-host-exec >/dev/null; then podman=(distrobox-host-exec podman); fi

in_container() {
    mkdir -p "$cache/cargo" "$cache/home"
    local mounts=()
    if [ -d "$windows/msvc" ]; then mounts=(-v "$windows:/windows:ro"); fi
    "${podman[@]}" run --rm --init --userns=keep-id --security-opt label=disable \
        -v "$root:$root" -v "$cache:/cache" "${mounts[@]}" -w "$root" "$image" \
        tools/fedora-build/enter.sh "$@" </dev/null
}

# The page is the same in both programs.
page() { in_container bash -c '{ [ node_modules/.package-lock.json -nt package-lock.json ] || npm ci; } && npm run build'; }
program() { in_container cargo build --release --locked -p data-studio --features tauri/custom-protocol "$@"; }
windows_program() {
    [ -d "$windows/msvc" ] || { echo "build.sh: no Windows toolchain in $windows: run ./dev.sh setup in the devoted repository" >&2; exit 1; }
    program --target x86_64-pc-windows-msvc
}

case "${1:-}" in
setup) "${podman[@]}" build -t "$image" -f "$root/tools/fedora-build/Containerfile" "$root/tools/fedora-build" </dev/null ;;
linux) page; program ;;
windows) page; windows_program ;;
all) page; program; windows_program ;;
run) in_container "${@:2}" ;;
*) echo "usage: ./build.sh setup | linux | windows | all | run <command>..." >&2; exit 2 ;;
esac
