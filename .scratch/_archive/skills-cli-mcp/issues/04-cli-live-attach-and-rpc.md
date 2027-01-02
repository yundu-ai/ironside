# 04: `is` CLI 在线附着命令与原始逃生舱（`apps` / `observe` / `actions` / `invoke` / `rpc`）

**What to build:** 让 `is` CLI 能够发现并附着本机运行中的 Debug Mode Ironside 应用：开发者与 AI Agent 可列出或按名/PID 解析应用端点，观测 **Semantic Tree**（支持按 **SemanticKey** 子树分页与全量快照），查询已授权 **Action** 与 Schema，调用类型化 **Action**（支持乐观并发 **Revision** 与 `--dry-run` 校验），并通过 `is rpc` 原始 JSON-RPC 2.0 逃生舱直接调试任意协议方法。

**Blocked by:** 03 (`03-cli-crate-offline-commands`)

**Status:** resolved

- [x] `is apps list [--prune] [--json]` 列出本地发现目录中的 Debug Mode 应用并支持清理失效记录；`is apps resolve <query> [--json]` 按 PID 或应用名解析出稳定端点
- [x] `is observe [--pid | --endpoint] [--key] [--offset] [--limit] [--full] [--json]` 附着目标应用并返回 **Semantic Tree** 摘要、子树分页或全量快照
- [x] `is actions [--pid | --endpoint] [--json]` 返回目标应用对当前 **Actor** 授权的 **Action** 列表及 Draft 2020-12 参数契约
- [x] `is invoke <action> [--params] [--target] [--expected-revision] [--dry-run] [--json]` 支持前置参数 Schema 校验、乐观并发版本校验与 `--dry-run` 预演，且返回映射一致的确定性退出码（成功/契约错误/权限拒绝/冲突/审批挂起）
- [x] `is rpc <method> [--params] [--pid | --endpoint] [--json]` 作为原始 JSON-RPC 2.0 逃生舱工作，复用统一 JSON 信封、错误分类与脱敏输出
- [x] 进程级端到端测试在临时目录启动真实本地 `McpServerAdapter` 端点与发现文件，覆盖上述全部命令（零 mock 传输），所有生产源文件 ≤ 500 行
