#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
OUT_DIR="${ROOT_DIR}/examples/web-demo/pkg"

cargo build \
  --manifest-path "${ROOT_DIR}/Cargo.toml" \
  --target wasm32-unknown-unknown \
  --release \
  -p ironside-ui \
  --example web_demo

wasm-bindgen \
  --target web \
  --out-dir "${OUT_DIR}" \
  "${ROOT_DIR}/target/wasm32-unknown-unknown/release/examples/web_demo.wasm"

echo "Built browser bundle into ${OUT_DIR}."
echo "Preview locally with:"
echo "  python3 -m http.server 8080 --directory \"${ROOT_DIR}/examples/web-demo\""
