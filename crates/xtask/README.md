# ironside-xtask

**English** | [简体中文](README.zh-CN.md)

Zero-dependency internal workspace release orchestrator and quality-gate CLI for the [Ironside](https://github.com/yundu-ai/ironside) repository.

`ironside-xtask` sits at **Layer 5** of the Ironside workspace architecture (`publish = false`) and uses only the Rust standard library. It is exposed through `.cargo/config.toml` aliases (`cargo release` and `cargo xtask`) to keep workspace version bumps, quality gates, crates.io dry-run packaging, commits, and tags reproducible in a single command.

## Usage

```bash
# Print CLI help
cargo xtask --help

# Full dry run: bumps workspace version & internal ironside-* deps, runs all gates
# and crates.io packaging dry-run, then restores Cargo.toml and Cargo.lock
cargo release 0.7.1 --dry-run

# Create local release commit and annotated tag v0.7.1 (without pushing)
cargo release 0.7.1

# Run full release pipeline and push main + v0.7.1 to trigger GitHub Actions release
cargo release 0.7.1 --push

# Pre-release versions are supported (marked Pre-release by GitHub Actions)
cargo release 0.7.1-alpha.1 --dry-run
```

> Pass a bare SemVer string such as `0.7.1` or `0.7.1-alpha.1`; the Git tag `v<version>` is created automatically. `--dry-run` and `--push` are mutually exclusive.

## Local CI Gates (`cargo gate:*`)

Mirror `.github/workflows/ci.yml` and `.github/workflows/web.yml` locally (with `CARGO_INCREMENTAL=0`, `CARGO_PROFILE_DEV_DEBUG=0`, `NO_COLOR`/non-TTY awareness, timing summaries, and optional `--json` output):

```bash
cargo gate:crates   # ci.yml `check`
cargo gate:web      # web.yml `web`
cargo gate:docs     # ci.yml `docs-check`
cargo gate:native   # ci.yml `native-desktop`
cargo gate:android  # ci.yml `android-check`
cargo gate:ci       # explicit alias for full ci.yml (docs + crates + native + android)
cargo gate          # full ci.yml (default)
cargo gate:all      # full ci.yml + web.yml
```

## Subcommands (`cargo xtask <subcommand>`)

| Subcommand        | Responsibilities                                                                                                                               |
| ----------------- | ---------------------------------------------------------------------------------------------------------------------------------------------- |
| `release`         | Workspace SemVer bump, unified 7-gate verification, crates.io dry-run packaging, commit, annotated tag `v<version>`, and optional push         |
| `verify-release`  | Runs the single-source-of-truth 7-gate release verification pipeline shared by local `cargo release` and GitHub Actions `release.yml`          |
| `audit`           | Runs the 8-check architecture, zero-residue, governance, and source-structure (`<= 500` lines, zero `module_inception`, zero `#[path]`) audit  |
| `budget`          | Measures and checks binary-size / cold-start / memory budget thresholds                                                                        |
| `bindgen`         | Generates or verifies (`--check`) declarative C/Swift/Kotlin/ArkTS ABI bindings with zero drift                                                |
| `package`         | Packages distributable native desktop/mobile bundles with zero Web DOM and Debug residue verification                                          |
| `update-manifest` | Generates and signs HTTPS `latest.json` Ed25519 update manifests for `ironside-updater`                                                        |
| `gate` / `gate:*` | Runs local CI quality gates mirroring `.github/workflows/ci.yml` and `.github/workflows/web.yml`                                               |

## Pipeline Steps

1. **Git preconditions**: Verifies the current branch is `main`, the working tree is clean (for non-dry runs), and tag `v<version>` does not already exist.
2. **Version sync**: Updates `[workspace.package].version` and all internal `ironside-*` workspace dependency versions in the root `Cargo.toml` while preserving comments and formatting, then refreshes `Cargo.lock`.
3. **Unified 7-gate release verification (`verify-release`)**:
   - **Gate 1/7**: Code formatting check (`cargo fmt --all -- --check`).
   - **Gate 2/7**: Architecture, zero-residue, governance & source-structure audit (`audit` 8/8) + documentation & native validation metadata checks (`check-quickstart.py`, `test_check_quickstart.py`, `scripts/native_validation`).
   - **Gate 3/7**: Full Clippy across host, cross-platform (`x86_64-unknown-linux-gnu`, `x86_64-pc-windows-msvc`), and WebAssembly (`wasm32-unknown-unknown`, `wasm32-wasip2`) targets.
   - **Gate 4/7**: Minimal `--no-default-features` slice checks and zero-`winit` / zero-Web-DOM dependency tree verification.
   - **Gate 5/7**: Full test matrix (workspace, `wasm32-wasip2`, and optional features).
   - **Gate 6/7**: Facade examples build & smoke run (`ironside-ui` `--examples` + `hello-world`) and declarative ABI binding drift check (`bindgen --check`).
   - **Gate 7/7**: Crates.io packaging dry-run (`cargo publish --workspace --dry-run --locked [--allow-dirty]`).
4. **Commit, tag, and optional push**: Restores files on `--dry-run` (or on any gate failure); otherwise commits `Cargo.toml` + `Cargo.lock`, creates tag `v<version>`, and optionally pushes `main` and `v<version>` to `origin`.

## Testing

```bash
cargo test -p ironside-xtask --locked
```

For full release setup instructions (crates.io token, GitHub `release` environment, and troubleshooting), see [docs/RELEASE.md](https://github.com/yundu-ai/ironside/blob/main/docs/RELEASE.md).

## License

Licensed under the [Apache License 2.0](https://github.com/yundu-ai/ironside/blob/main/LICENSE).
