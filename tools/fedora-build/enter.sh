#!/bin/bash
# Runs a command inside the build container (build.sh), with what cargo needs to build the Windows program there.
set -euo pipefail
export HOME=/cache/home CARGO_HOME=/cache/cargo
if [ -d /windows/msvc ]; then
    here="$(cd "$(dirname "$0")" && pwd)"
    overlay=/cache/windows-overlay.json
    if [ ! -f "$overlay" ] || [ /windows/msvc -nt "$overlay" ] || [ /windows/sdk -nt "$overlay" ]; then
        python3 "$here/windows_overlay.py" "$overlay" /windows/msvc/include /windows/msvc/lib/x64 /windows/sdk/include /windows/sdk/lib
    fi
    flags="--target=x86_64-pc-windows-msvc -Xclang -ivfsoverlay -Xclang $overlay -imsvc /windows/msvc/include"
    for part in ucrt shared um winrt cppwinrt; do flags+=" -imsvc /windows/sdk/include/$part"; done
    export CC_x86_64_pc_windows_msvc=clang-cl CXX_x86_64_pc_windows_msvc=clang-cl AR_x86_64_pc_windows_msvc=llvm-lib
    export CFLAGS_x86_64_pc_windows_msvc="$flags" CXXFLAGS_x86_64_pc_windows_msvc="$flags /EHsc"
    export RC_x86_64_pc_windows_msvc=llvm-rc
    export CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER=lld-link
    export CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS="-Clink-arg=/vfsoverlay:$overlay -Clink-arg=/libpath:/windows/msvc/lib/x64 -Clink-arg=/libpath:/windows/sdk/lib/ucrt/x64 -Clink-arg=/libpath:/windows/sdk/lib/um/x64"
    # Where Windows' own headers are for the resource compiler, which reads this variable.
    export INCLUDE="/windows/msvc/include;/windows/sdk/include/ucrt;/windows/sdk/include/shared;/windows/sdk/include/um"
fi
exec "$@"
