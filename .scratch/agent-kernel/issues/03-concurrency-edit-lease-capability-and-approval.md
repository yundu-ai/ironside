# 03: 乐观并发、TTL EditLease、统一 Capability 策略与原生 Approval 审批状态机

**What to build:** 为无头 **Agent Kernel** 补齐多主体并发协作与安全治理全链路：对修改类 **Action** 强制执行 `expected_revision` 乐观并发校验、支持渲染面声明与续约带逻辑时钟 TTL 的软性 **EditLease**、落地覆盖 Agent 与 **Plugin** 的默认拒绝 **Capability** 策略引擎，并实现高风险动作挂起为原生 **Approval** 单后的完整审批裁决状态机。

**Blocked by:** `01: 11 包 Workspace 拓扑与最小无头 Agent Kernel 垂直贯通`

**Status:** done

- [x] 在 `ironside-kernel` 落实固定顺序的 **Action** 执行管线：参数校验 → `expected_revision` 乐观并发检查 → **EditLease** 冲突检查 → **Capability** 策略评估 → 必要时挂起 **Approval** → 单写者状态提交与 **Revision** 递增
- [x] 支持修改类 **Action** 携带 `expected_revision`：当内核当前 **Revision** 已前进时拒绝提交并返回包含最新 **Revision** 的结构化冲突错误，且不产生部分状态修改
- [x] 实现带逻辑时钟 TTL 的 **EditLease** 管理（申请、续约、显式释放与时钟推进自动过期回收）：有效租约期间拦截其他 **Actor** 对冲突 **SemanticKey** 或其祖先的覆写与删除操作，按策略返回租约冲突错误或升级为 **Approval**
- [x] 实现覆盖 AI Agent 与 **Plugin** 的统一默认拒绝 **Capability** 策略引擎，支持按动作名、风险等级（只读/写入/破坏性/外部副作用）与目标 **SemanticKey** 前缀精细配置放行、拒绝或需审批策略，并让 `ironside-plugins` 复用该统一 **Capability** 协议
- [x] 实现原生 **Approval** 状态机（`Pending -> Approved / Rejected / Expired / Cancelled`）：高风险动作挂起后生成含归因 **Actor**、目标、参数与影响摘要的审批单；人类批准后先复核状态一致性（过时则拒绝防误执行）再提交；无头无人类附着场景支持按策略自动超时拒绝或显式白名单裁决
- [x] 使用 Sans-I/O 逻辑时钟离线单测完整覆盖乐观并发冲突、租约拦截与 TTL 过期自动释放、默认拒绝越权拦截、审批批准/拒绝/取消/超时/过时版本拒执行全部路径
- [x] 全量 Workspace 质量门禁与单文件 ≤ 500 行约束全部通过

## Comments

- 已完成全部实现、双轴 Code Review（Standards + Spec）修复及全量门禁验证（208 tests passed，三目标平台 clippy `-D warnings` 0 警告，workspace publish dry-run 通过）。
