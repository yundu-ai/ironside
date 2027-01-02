# 07: Workspace 治理、文档同步与全量 CI / 发布门禁验证

**What to build:** 将新增的 `ironside-cli`（`is`）、MCP `2026-07-28` 升级与公开 `skills/` 正式纳入 Ironside 16 包 Workspace 治理、发布清单与对外文档，并在仓库外目录完成真实安装冒烟验证与全量跨平台/WASM/打包门禁校验。

**Blocked by:** 05 (`05-cli-mcp-server`), 06 (`06-public-agent-skills`)

**Status:** resolved

- [x] `xtask` 发布清单与版本同步逻辑纳入 `ironside-cli`（crates.io 发布集合更新为 13 包）
- [x] 同步更新架构规则文档、中英文主 README 与相关 crate README，准确反映 16 包拓扑、MCP `2026-07-28`、`is` CLI 与公开 `skills/` 安装方式
- [x] 完成本地安装与跨目录冒烟测试：安装 `is` 后在 `/tmp` 下执行 `command -v is`、`is --help`、`is --json doctor`、`is --json schema list` 及 `is mcp` 发现帧验证全部通过
- [x] 完整通过仓库质量门禁：`cargo fmt --all -- --check`、本机及 Linux/Windows 交叉 `clippy`、`wasm32-unknown-unknown` 与 `wasm32-wasip2` 门禁、`cargo test --workspace --locked`、`cargo build -p ironside-ui --examples --locked` 以及 `cargo publish --workspace --dry-run --locked`
