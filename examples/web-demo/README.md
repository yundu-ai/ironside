# Ironside Browser WebAssembly Demo (ADR-0018)

Minimal browser bundle built directly with `cargo` and `wasm-bindgen-cli` (no `trunk` or `wasm-pack`).

## Prerequisites

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli
```

## Build & Local Preview

```bash
chmod +x examples/web-demo/build.sh
./examples/web-demo/build.sh
python3 -m http.server 8080 --directory examples/web-demo
```

Then open <http://127.0.0.1:8080> in a WebGPU/WebGL2-capable browser.

## Runtime Font Loading

Per ADR-0018 Decision 4, no font binaries are checked into this repository. `index.html` fetches an
OFL-licensed subset CJK font on demand at runtime and passes the bytes into
`register_font_bytes(bytes)`, which updates Ironside's `SharedFontRegistry`.

## Manual Verification Checklist

- Chinese IME composition & commit inside the `TextInput`
- Clipboard paste (`Ctrl+V` / `Cmd+V`)
- Drag-and-drop of a local file or browser URL onto the `<canvas>`
- Light / dark theme toggle button
