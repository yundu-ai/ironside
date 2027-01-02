# Ironside Full CI Quality Gate Commands

Run these gates before committing or releasing. Prefer the zero-dependency built-in `cargo gate:*` orchestrator (mirrors `.github/workflows/{ci,web}.yml`, sets `CARGO_INCREMENTAL=0` / `CARGO_PROFILE_DEV_DEBUG=0`, supports `--json` and `--dry-run`):

```bash
cargo gate:crates   # ci.yml `check` (fmt, audit, host/Linux/Win/WASM clippy, tests, examples, bindgen)
cargo gate:web      # web.yml `web` + local oxlint
cargo gate:docs     # ci.yml `docs-check`
cargo gate:native   # ci.yml `native-desktop`
cargo gate:android  # ci.yml `android-check`
cargo gate:all      # full ci.yml + web.yml
```

All individual `clippy` commands below enforce `-D warnings` and `--locked`.

## 1. Formatting, Structure Hygiene & Host Clippy

```bash
cargo fmt --all -- --check
python3 -c 'import pathlib; bad=[(sum(1 for _ in p.open("rb")), str(p)) for p in sorted(pathlib.Path("crates").glob("**/src/**/*.rs"))]; assert not [x for x in bad if x[0]>500], bad'
! grep -rn "module_inception\|#\[path" crates/*/src/ crates/render/*/src/ crates/extras/*/src/
cargo clippy --workspace --all-targets --locked -- -D warnings
```

## 2. Cross-Platform Conditional Compilation Clippy (Linux / Windows)

Platform-gated code (Linux/Win32 `Native View Island`, Windows named pipes, etc.) is not compiled on macOS and must be cross-checked:

```bash
cargo clippy --workspace --all-targets --locked --target x86_64-unknown-linux-gnu -- -D warnings
cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings
```

## 3. WebAssembly Gates (`wasm32-unknown-unknown` / `wasm32-wasip2`)

`wasm32-wasip2` unit tests require `wasmtime` CLI installed locally:

```bash
cargo clippy -p ironside-reactivity -p ironside-debug -p ironside-core -p ironside-kernel -p ironside-engine -p ironside-widget -p ironside-widget-macros -p ironside-protocol --target wasm32-unknown-unknown --locked -- -D warnings
cargo clippy -p ironside-reactivity -p ironside-debug -p ironside-core -p ironside-kernel -p ironside-engine -p ironside-widget -p ironside-widget-macros -p ironside-protocol --target wasm32-wasip2 --locked -- -D warnings
cargo clippy -p ironside-render-terminal --target wasm32-unknown-unknown --locked -- -D warnings
cargo clippy -p ironside-render-terminal --target wasm32-wasip2 --locked -- -D warnings
cargo clippy -p ironside-ui --target wasm32-unknown-unknown --locked -- -D warnings
cargo test -p ironside-reactivity -p ironside-core -p ironside-kernel -p ironside-engine -p ironside-widget -p ironside-protocol --target wasm32-wasip2 --locked
cargo test -p ironside-kernel --features async-handle --target wasm32-wasip2 --locked
```

## 4. Minimal Features, `#![no_std]` Embedded, Audit & Example Builds

```bash
cargo check -p ironside-render-embedded --no-default-features --locked
cargo check -p ironside-render-embedded --no-default-features --target wasm32-unknown-unknown --locked
cargo check -p ironside-platform --no-default-features --locked
cargo check -p ironside-ui --no-default-features --features bitmap --locked
cargo run -p ironside-xtask --locked -- audit
cargo test --workspace --locked
cargo test -p ironside-ui --features debug --locked
cargo build -p ironside-ui --examples --locked
```

## 5. Release Dry-Run & Packaging Verification

```bash
# Built-in release orchestrator dry-run (bumps versions, runs all gates & dry-run publish, restores)
cargo release <version> --dry-run

# Workspace crates.io packaging dry-run
cargo publish --workspace --dry-run --locked

# Official release and tag push (only when explicitly releasing)
cargo release <version> --push
```
