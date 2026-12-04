#!/usr/bin/env bash
# Build the wasm module into web/. Usage: scripts/build.sh
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --release --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/favicon_run.wasm web/
if command -v wasm-opt >/dev/null; then
  wasm-opt -Oz --enable-bulk-memory --enable-nontrapping-float-to-int web/favicon_run.wasm -o web/favicon_run.wasm
fi
echo "web/favicon_run.wasm: $(wc -c < web/favicon_run.wasm) bytes"
