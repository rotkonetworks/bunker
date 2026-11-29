#!/bin/sh
# Build the companion to WebAssembly into sdk/wasm/. Needs wasm-pack and the
# wasm32-unknown-unknown Rust target.
set -eu
cd "$(dirname "$0")"
RUSTFLAGS='--cfg getrandom_backend="wasm_js"' wasm-pack build ../rust/companion \
  --release --target web --out-dir ../../sdk/wasm --out-name bunker_companion
rm -f wasm/.gitignore wasm/package.json wasm/README.md
