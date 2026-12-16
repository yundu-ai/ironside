# ironside-xtask

[English](README.md) | **简体中文**

[Ironside](https://github.com/yundu-ai/ironside) 仓库的零外部依赖内部发布编排与质量门禁 CLI。

`ironside-xtask` 位于 Ironside 工作区架构的**第 5 层**（`publish = false`），仅基于 Rust 标准库实现。它通过 `.cargo/config.toml` 配置的别名（`cargo release` 与 `cargo xtask`）调用，将工作区版本号同步、全量质量门禁、crates.io 打包干跑、提交与打 Tag 收口为一条可复现命令。

## 用法

```bash
# 查看 CLI 帮助
cargo xtask --help

# 全流程演练：更新工作区与内部 ironside-* 依赖版本、运行全部门禁与 crates.io 打包干跑，结束后自动还原 Cargo.toml 与 Cargo.lock
cargo release 0.4.1 --dry-run

# 创建本地发版提交与附注 Tag v0.4.1（不推送）
cargo release 0.4.1

# 执行完整发版流程并推送 main 与 v0.4.1，触发 GitHub Actions 自动发布
cargo release 0.4.1 --push

# 支持预发布版本号（GitHub Actions 会自动勾选 Pre-release）
cargo release 0.4.1-alpha.1 --dry-run
```

> 请传入纯 SemVer 版本号（如 `0.4.1` 或 `0.4.1-alpha.1`），Git Tag 会自动生成为 `v<version>`。`--dry-run` 与 `--push` 互斥。

## 执行流程

1. **Git 前置校验**：检查当前处于 `main` 分支、正式发版时工作区干净，且本地尚未存在同名 Tag `v<version>`。
2. **版本号同步**：在完整保留注释与格式的前提下，更新根 `Cargo.toml` 的 `[workspace.package].version` 与所有内部 `ironside-*` 依赖版本，并同步刷新 `Cargo.lock`。
3. **全量 CI 质量门禁**：
   - `cargo fmt --all -- --check`
   - `cargo clippy --workspace --all-targets --locked -- -D warnings`
   - Linux（`x86_64-unknown-linux-gnu`）与 Windows（`x86_64-pc-windows-msvc`）交叉目标 Clippy 检查
   - `cargo test --workspace --locked`
   - `cargo build -p ironside-ui --examples --locked`
4. **打包干跑**：执行 `cargo publish --workspace --dry-run --locked --allow-dirty`。
5. **提交、打 Tag 与可选推送**：`--dry-run` 模式或任一步骤失败时自动还原文件；否则提交 `Cargo.toml` 与 `Cargo.lock`、创建 Tag `v<version>`，并在指定 `--push` 时推送至 `origin`。

## 测试

```bash
cargo test -p ironside-xtask --locked
```

完整的 crates.io Token 配置、GitHub `release` 环境设置与故障排查，请参阅 [docs/RELEASE.md](https://github.com/yundu-ai/ironside/blob/main/docs/RELEASE.md)。

## 许可证

遵循 [Apache License 2.0](https://github.com/yundu-ai/ironside/blob/main/LICENSE) 开源许可。
