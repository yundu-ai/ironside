# 06: 标准化无头 CLI（--json 与退出码契约）

**What to build:** 为人类运维人员、脚本自动化与非交互式 CLI Agent 提供遵循 POSIX/GNU 与 clig.dev 约定的无头命令行入口：可通过标准子命令观测 **Semantic Tree**、调用带 Schema 校验的 **Action**、查询与裁决 **Approval** 单以及导出/回放 NDJSON **Action Log**，并在启用 `--json` 时输出经 JSON Schema Draft 2020-12 校验的纯机器可读结果。

**Blocked by:** `04: 按需语义观测、RFC 6902 增量补丁、Action Log 回放与异步 KernelHandle`

**Status:** done

- [x] 在 `ironside-protocol` 与 `ironside-ui` 提供标准化无头 CLI **Protocol Adapter** 与命令入口，遵守 POSIX/GNU 参数约定、clig.dev 易用性规范与清晰的 `--help` 说明
- [x] 支持核心无头子命令：观测 **Semantic Tree**（摘要与按 **SemanticKey** 局部查询）、列举可用 **Action** 及其 Schema、提交带 JSON 参数和可选 `expected_revision` 的 **Action**、列举与批准/拒绝 **Approval** 单，以及导出与离线回放 NDJSON **Action Log**
- [x] 严格执行输出流分离与机器契约：启用 `--json` 时 `stdout` 仅输出合法且经 JSON Schema Draft 2020-12 校验的 JSON 载荷，人类可读诊断与进度信息一律写入 `stderr`
- [x] 定义并验证确定性标准退出码映射，清晰区分成功、参数或 Schema 契约错误、权限拒绝、并发/租约冲突、审批挂起与内部故障
- [x] 离线集成测试覆盖全部子命令的人类输出与 `--json` 机器输出、标准 JSON Schema 2020-12 meta-schema 与真实输出实例校验、`stdout`/`stderr` 纯净度断言，以及非法输入/越权/版本冲突时的退出码回归
- [x] 全量 Workspace 质量门禁与单文件 ≤ 500 行约束全部通过

## Comments

- 已完成全部实现、双轴 Code Review（Standards + Spec）修复及全量门禁验证（208 tests passed，三目标平台 clippy `-D warnings` 0 警告，workspace publish dry-run 通过）。
