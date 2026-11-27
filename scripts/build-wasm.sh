#!/usr/bin/env bash
# Build the solver for the browser and drop the bindings into web/src/wasm/.
# Requires: rustup target add wasm32-unknown-unknown
#           cargo install wasm-bindgen-cli --version 0.2.130
set -euo pipefail
cd "$(dirname "$0")/.."

# SIMD128 is supported by every current browser (Chrome 91+, Firefox 89+, Safari 16.4+).
RUSTFLAGS="${RUSTFLAGS:-} -C target-feature=+simd128" \
  cargo build --release -p solver-wasm --target wasm32-unknown-unknown
wasm-bindgen \
  --target web \
  --out-dir web/src/wasm \
  --out-name solver \
  target/wasm32-unknown-unknown/release/solver_wasm.wasm

# Optional: shrink further if binaryen is installed.
if command -v wasm-opt >/dev/null 2>&1; then
  wasm-opt -O3 --enable-bulk-memory --enable-nontrapping-float-to-int --enable-simd \
    web/src/wasm/solver_bg.wasm -o web/src/wasm/solver_bg.wasm
fi
ls -lh web/src/wasm/solver_bg.wasm
