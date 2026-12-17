# Builds both fixtures and prints their SHA-256. Needs: rustup target add wasm32-unknown-unknown
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
if (-not $env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR = 'target' }
# Keep local paths (home folder, checkout) out of the modules.
$env:RUSTFLAGS = "--remap-path-prefix=$HOME\.cargo=/cargo --remap-path-prefix=$PSScriptRoot=/real-module"
cargo build --release --target wasm32-unknown-unknown; if ($LASTEXITCODE) { exit 1 }
cargo build --profile big --target wasm32-unknown-unknown; if ($LASTEXITCODE) { exit 1 }
Copy-Item "$env:CARGO_TARGET_DIR/wasm32-unknown-unknown/release/real_module.wasm" ../real-module-release.wasm
Copy-Item "$env:CARGO_TARGET_DIR/wasm32-unknown-unknown/big/real_module.wasm" ../real-module-big.wasm
Set-Location ..
Get-FileHash real-module-release.wasm, real-module-big.wasm -Algorithm SHA256 | ForEach-Object { "$($_.Hash.ToLower())  $(Split-Path $_.Path -Leaf)" } | Tee-Object real-module.sha256
