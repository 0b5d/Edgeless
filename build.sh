#!/bin/sh
# Builds the installer. The path remaps keep this computer's folders out of the program.
set -e
cd "$(dirname "$0")"
(cd ui && npm ci && npm run build && node --test test/*.test.ts)
cargo test -p edgeless-core -p zones-core
export RUSTFLAGS="--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo --remap-path-prefix=${RUSTUP_HOME:-$HOME/.rustup}=rust --remap-path-prefix=$PWD=edgeless"
RUSTC_BOOTSTRAP=1 cargo build --release -p edgeless -Zbuild-std=std,panic_unwind --target x86_64-pc-windows-gnu
makensis -V2 installer.nsi
