#!/bin/sh
# Builds both fixtures and prints their SHA-256. Needs: rustup target add wasm32-unknown-unknown
set -e
cd "$(dirname "$0")"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-target}"
# Keep local paths (home folder, checkout) out of the modules.
export RUSTFLAGS="--remap-path-prefix=$HOME/.cargo=/cargo --remap-path-prefix=$(pwd)=/real-module"
cargo build --release --target wasm32-unknown-unknown
cargo build --profile big --target wasm32-unknown-unknown
cp "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/real_module.wasm" ../real-module-release.wasm
cp "$CARGO_TARGET_DIR/wasm32-unknown-unknown/big/real_module.wasm" ../real-module-big.wasm
cd .. && sha256sum real-module-release.wasm real-module-big.wasm | tee real-module.sha256
