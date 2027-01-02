# 03: `is` CLI 骨架与离线命令闭环（`doctor` / `schema` / `trace` / `completions`）

**What to build:** 新增第 5 层可发布纯 Rust crate `ironside-cli`（对外二进制名为 `is`），让开发者与 AI Agent 在无运行中应用、无网络的环境下即可通过统一短命令完成环境自检、全部核心 JSON Schema Draft 2020-12 契约的离线列出/导出/校验、`.ironside-trace` 汇总与 Perfetto 导出、**Action Log** 只读 **Revision** 时间旅行回放，以及主流 Shell 补全生成，并全面遵守 `clig.dev` 人类可读与 `--json` 机器可读双模式契约。

**Blocked by:** 02 (`02-protocol-mcp-http-and-cli-clig`)

**Status:** resolved

- [x] 新增第 5 层可发布 crate `ironside-cli`，二进制名 `is`，仅依赖已发布 crate，严禁依赖 `ironside-ui`
- [x] 全局支持 `--json`（复用 `CliJsonEnvelope` Draft 2020-12 契约）、确定性退出码 `0`–`5`、`stdout` 纯数据与 `stderr` 诊断分离、`NO_COLOR` / TTY 感知、`-h` 简明帮助与 `--help` 详尽帮助
- [x] `is doctor [--json]` 离线可用，输出工具链/协议版本/发现目录状态，无运行中应用时不崩溃且退出码为 `0`
- [x] `is schema list|export|validate [--json]` 支持列出全部核心 Schema、导出至标准输出或 `--out` 文件，以及离线校验 JSON 实例
- [x] `is trace summary|export|replay [--json]` 复用 `ironside-devtools` 完成 `.ironside-trace` 汇总、Perfetto JSON 导出与指定 **Revision** 的只读 **Action Log** 回放
- [x] `is completions <bash|zsh|fish|powershell>` 输出可用补全脚本
- [x] 通过真实 `is` 子进程边界的集成测试覆盖全部离线命令、退出码与 JSON Schema 信封校验，所有生产源文件 ≤ 500 行
