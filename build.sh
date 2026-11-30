#!/bin/sh
set -eu
cd "$(dirname "$0")"
cargo build --release --target wasm32-unknown-unknown
bindgen="${WASM_BINDGEN:-/tmp/wasm-bindgen}"
"$bindgen" --out-dir docs --target web --no-typescript \
  target/wasm32-unknown-unknown/release/skogsstig.wasm
cp web/index.html web/style.css docs/
touch docs/.nojekyll
