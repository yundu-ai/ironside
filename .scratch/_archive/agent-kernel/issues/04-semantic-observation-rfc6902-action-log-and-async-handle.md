# 04: 按需语义观测、RFC 6902 增量补丁、Action Log 回放与异步 KernelHandle

**What to build:** 让 **Agent Kernel** 能够高效服务大规模界面与多客户端长期连接：支持低开销 **Semantic Tree** 摘要视图、按 **SemanticKey**/角色过滤的子树与分页查询、基于 **Revision** 的 RFC 6902（JSON Patch）增量差异流、带 W3C Trace Context（`traceparent`）的可插拔 **Action Log** 与快照存储（含 NDJSON 导入/导出、确定性离线回放与 `last_revision` 断线追赶），以及可选跨线程异步 `KernelHandle`。

**Blocked by:** `02: 8 大标准语义节点族、无障碍投影与 JSON Schema Draft 2020-12 契约闭环`, `03: 乐观并发、TTL EditLease、统一 Capability 策略与原生 Approval 审批状态机`

**Status:** done

- [x] 实现三种粒度的 **Semantic Tree** 观测接口：摘要视图（仅展开地标、当前焦点、活跃浮层与折叠长列表的计数/分页句柄）、按 **SemanticKey** 或角色过滤的局部子树与分页查询，以及基于 **Revision** 推进生成的标准 RFC 6902（JSON Patch）增量补丁
- [x] 验证客户端将连续 RFC 6902 补丁依次应用到初始快照后，所得 **Semantic Tree** 与内核当前最新快照完全一致
- [x] 在 `ironside-kernel` 定义无重依赖的 `EventStore`（持久化 **Action Log**）与 `SnapshotStore` Trait，并提供内置有界内存环形窗口实现与标准 NDJSON（JSON Lines）导入/导出能力
- [x] 每条 **Action Log** 记录完整包含 **Revision**、**Actor**、**Action**、参数、执行结果、**Approval** 裁决与透传的 W3C Trace Context（`traceparent`），并支持从导出的 NDJSON 在干净内核实例中确定性离线重放得到完全一致的最终状态与 **Revision**
- [x] 实现基于 `last_revision` 的断线重连追赶协议：客户端上次版本仍在日志窗口内时补发连续 RFC 6902 增量补丁，超出窗口时返回显式同步重置响应并附带最新摘要视图
- [x] 通过可选异步特性在 `ironside-kernel` 提供 `Send + Sync` 的轻量 `KernelHandle`，支持多线程客户端并发提交 **Action**、管理 **EditLease** / **Approval** 及订阅增量变更广播，同时保持默认 Sans-I/O 构建零异步运行时依赖
- [x] 离线测试覆盖摘要折叠与分页、RFC 6902 补丁应用等价性、NDJSON 导出与确定性回放、窗口溢出重连重置、多线程 `KernelHandle` 并发提交与全部门禁

## Comments

- 已完成全部实现、双轴 Code Review（Standards + Spec）修复及全量门禁验证（208 tests passed，三目标平台 clippy `-D warnings` 0 警告，workspace publish dry-run 通过）。
