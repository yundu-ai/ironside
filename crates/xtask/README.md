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
cargo release 0.4.1 --dry-run

# Create local release commit and annotated tag v0.4.1 (without pushing)
cargo release 0.4.1

# Run full release pipeline and push main + v0.4.1 to trigger GitHub Actions release
cargo release 0.4.1 --push

# Pre-release versions are supported (marked Pre-release by GitHub Actions)
cargo release 0.4.1-alpha.1 --dry-run
```

> Pass a bare SemVer string such as `0.4.1` or `0.4.1-alpha.1`; the Git tag `v<version>` is created automatically. `--dry-run` and `--push` are mutually exclusive.

## Pipeline Steps

1. **Git preconditions**: Verifies the current branch is `main`, the working tree is clean (for non-dry runs), and tag `v<version>` does not already exist.
2. **Version sync**: Updates `[workspace.package].version` and all internal `ironside-*` workspace dependency versions in the root `Cargo.toml` while preserving comments and formatting, then refreshes `Cargo.lock`.
3. **Full CI quality gates**:
   - `cargo fmt --all -- --check`
   - `cargo clippy --workspace --all-targets --locked -- -D warnings`
   - Cross-target Clippy for `x86_64-unknown-linux-gnu` and `x86_64-pc-windows-msvc`
   - `cargo test --workspace --locked`
   - `cargo build -p ironside-ui --examples --locked`
4. **Packaging dry-run**: Runs `cargo publish --workspace --dry-run --locked --allow-dirty`.
5. **Commit, tag, and optional push**: Restores files on `--dry-run` (or on any gate failure); otherwise commits `Cargo.toml` + `Cargo.lock`, creates tag `v<version>`, and optionally pushes `main` and `v<version>` to `origin`.

## Testing

```bash
cargo test -p ironside-xtask --locked
```

For full release setup instructions (crates.io token, GitHub `release` environment, and troubleshooting), see [docs/RELEASE.md](https://github.com/yundu-ai/ironside/blob/main/docs/RELEASE.md).

## License

Licensed under the [Apache License 2.0](https://github.com/yundu-ai/ironside/blob/main/LICENSE).
