# ironside-xtask

[English](README.md) | **简体中文**

[Ironside](https://github.com/yundu-ai/ironside) 仓库的零外部依赖内部发布编排与质量门禁 CLI。

`ironside-xtask` 位于 Ironside 工作区架构的**第 5 层**（`publish = false`），仅基于 Rust 标准库实现。它通过 `.cargo/config.toml` 配置的别名（`cargo release` 与 `cargo xtask`）调用，将工作区版本号同步、全量质量门禁、crates.io 打包干跑、提交与打 Tag 收口为一条可复现命令。

## 用法

```bash
# 查看 CLI 帮助
cargo xtask --help

# 全流程演练：更新工作区与内部 ironside-* 依赖版本、运行全部门禁与 crates.io 打包干跑，结束后自动还原 Cargo.toml 与 Cargo.lock
cargo release 0.7.1 --dry-run

# 创建本地发版提交与附注 Tag v0.7.1（不推送）
cargo release 0.7.1

# 执行完整发版流程并推送 main 与 v0.7.1，触发 GitHub Actions 自动发布
cargo release 0.7.1 --push

# 支持预发布版本号（GitHub Actions 会自动勾选 Pre-release）
cargo release 0.7.1-alpha.1 --dry-run
```

> 请传入纯 SemVer 版本号（如 `0.7.1` 或 `0.7.1-alpha.1`），Git Tag 会自动生成为 `v<version>`。`--dry-run` 与 `--push` 互斥。

## 本地 CI 门禁（`cargo gate:*`）

在本地 1:1 复刻 `.github/workflows/ci.yml` 与 `.github/workflows/web.yml`（自动注入 `CARGO_INCREMENTAL=0` / `CARGO_PROFILE_DEV_DEBUG=0`，遵循 `NO_COLOR`/非 TTY 检测，支持耗时汇总与 `--json`）：

```bash
cargo gate:crates   # 对应 ci.yml `check`
cargo gate:web      # 对应 web.yml `web`
cargo gate:docs     # 对应 ci.yml `docs-check`
cargo gate:native   # 对应 ci.yml `native-desktop`
cargo gate:android  # 对应 ci.yml `android-check`
cargo gate:ci       # 显式复刻完整 ci.yml（docs + crates + native + android）
cargo gate          # 完整复刻 ci.yml（默认）
cargo gate:all      # 全仓门禁（ci.yml + web.yml）
```

## 子命令一览（`cargo xtask <subcommand>`）

| 子命令            | 职责                                                                                                                     |
| ----------------- | ------------------------------------------------------------------------------------------------------------------------ |
| `release`         | 同步工作区 SemVer 版本、执行统一 7 道发版门禁与 crates.io 打包干跑、提交并创建附注 Tag `v<version>`，支持可选推送        |
| `verify-release`  | 运行本地 `cargo release` 与 GitHub Actions `release.yml` 共享的单一真源 7 道发版校验门禁                                 |
| `audit`           | 执行 8 项架构边界、零残留、治理与源码结构审计（`<= 500` 行、零 `module_inception`、零 `#[path]`）                        |
| `budget`          | 度量并校验产物体积、冷启动耗时与内存预算门禁                                                                             |
| `bindgen`         | 生成或校验（`--check`）声明式 C / Swift / Kotlin / ArkTS ABI 绑定，确保零漂移                                            |
| `package`         | 打包可分发桌面/移动原生产物，并执行零 Web DOM 与零 Debug 残留校验                                                        |
| `update-manifest` | 生成并签名面向 `ironside-updater` 的 HTTPS `latest.json` Ed25519 更新清单                                                |
| `gate` / `gate:*` | 在本地运行与 `.github/workflows/ci.yml` 及 `.github/workflows/web.yml` 对齐的质量门禁                                    |

## 执行流程

1. **Git 前置校验**：检查当前处于 `main` 分支、正式发版时工作区干净，且本地尚未存在同名 Tag `v<version>`。
2. **版本号同步**：在完整保留注释与格式的前提下，更新根 `Cargo.toml` 的 `[workspace.package].version` 与所有内部 `ironside-*` 依赖版本，并同步刷新 `Cargo.lock`。
3. **统一 7 道发版门禁（`verify-release`）**：
   - **Gate 1/7**：代码格式校验（`cargo fmt --all -- --check`）。
   - **Gate 2/7**：架构、零残留、治理与源码结构审计（`audit` 8/8）+ 文档与原生校验元数据一致性检查（`check-quickstart.py`、`test_check_quickstart.py`、`scripts/native_validation`）。
   - **Gate 3/7**：全量 Clippy（宿主 + Linux `x86_64-unknown-linux-gnu` / Windows `x86_64-pc-windows-msvc` 跨平台 + `wasm32-unknown-unknown` / `wasm32-wasip2`）。
   - **Gate 4/7**：最小 `--no-default-features` 裁剪构建与零 `winit` / 零 Web DOM 依赖树校验。
   - **Gate 5/7**：全量测试矩阵（Workspace、`wasm32-wasip2` 与可选特性组合）。
   - **Gate 6/7**：Facade 示例构建与冒烟运行（`ironside-ui` `--examples` + `hello-world`）及声明式 ABI 绑定零漂移校验（`bindgen --check`）。
   - **Gate 7/7**：crates.io 打包干跑（`cargo publish --workspace --dry-run --locked [--allow-dirty]`，不上传）。
4. **提交、打 Tag 与可选推送**：`--dry-run` 模式或任一步骤失败时自动还原文件；否则提交 `Cargo.toml` 与 `Cargo.lock`、创建 Tag `v<version>`，并在指定 `--push` 时推送至 `origin`。

## 测试

```bash
cargo test -p ironside-xtask --locked
```

完整的 crates.io Token 配置、GitHub `release` 环境设置与故障排查，请参阅 [docs/RELEASE.md](https://github.com/yundu-ai/ironside/blob/main/docs/RELEASE.md)。

## 许可证

遵循 [Apache License 2.0](https://github.com/yundu-ai/ironside/blob/main/LICENSE) 开源许可。
