#!/bin/sh
set -eu
cd "$(dirname "$0")"
cargo build --release --target wasm32-unknown-unknown

if [ -n "${WASM_BINDGEN:-}" ] && [ -x "$WASM_BINDGEN" ]; then
  bindgen="$WASM_BINDGEN"
elif [ -x /tmp/wasm-bindgen ]; then
  bindgen=/tmp/wasm-bindgen
elif command -v wasm-bindgen >/dev/null 2>&1; then
  bindgen=$(command -v wasm-bindgen)
elif [ "$(uname -s)" = "Linux" ]; then
  version=0.2.100
  dest="/tmp/wasm-bindgen-${version}"
  if [ ! -x "$dest/wasm-bindgen" ]; then
    mkdir -p "$dest"
    url="https://github.com/rustwasm/wasm-bindgen/releases/download/${version}/wasm-bindgen-${version}-x86_64-unknown-linux-musl.tar.gz"
    # GitHub release downloads fail now and then; crates.io is the slower fallback.
    if ! (curl -fsSL --retry 3 "$url" | tar -xz -C "$dest" --strip-components=1); then
      cargo install wasm-bindgen-cli --version "$version" --locked --root "$dest"
      cp "$dest/bin/wasm-bindgen" "$dest/wasm-bindgen"
    fi
  fi
  bindgen="$dest/wasm-bindgen"
else
  echo "wasm-bindgen 0.2.100 saknas. Sätt WASM_BINDGEN till binären." >&2
  exit 1
fi

"$bindgen" --out-dir docs --target web --no-typescript \
  target/wasm32-unknown-unknown/release/skogsstig.wasm
cp web/index.html web/style.css docs/
rm -rf docs/assets
cp -R web/assets docs/assets
sed -i 's|skogsstig_bg.wasm|skogsstig_bg.wasm?v=r7|' docs/skogsstig.js
touch docs/.nojekyll
