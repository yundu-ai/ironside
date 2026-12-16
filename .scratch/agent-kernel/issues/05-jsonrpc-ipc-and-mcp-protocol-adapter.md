# 05: 标准 JSON-RPC 2.0 本地 IPC 与 MCP 协议适配器

**What to build:** 让任意外部 AI Agent 宿主能够零定制接入 Ironside 应用：在 `ironside-protocol` 落地基于抽象双工字节流（默认绑定 stdio 与本地 IPC，测试中直连内存双工流）的 JSON-RPC 2.0 帧处理器与锁定规范版本日期的 MCP（Model Context Protocol）服务端 **Protocol Adapter**，自动将 **Semantic Tree** 与审批队列映射为 MCP Resources/Subscriptions，并将当前 **Actor** 获授权的 **Action** 映射为带 JSON Schema 2020-12 契约的 MCP Tools。

**Blocked by:** `04: 按需语义观测、RFC 6902 增量补丁、Action Log 回放与异步 KernelHandle`

**Status:** done

- [x] 在 `ironside-protocol` 实现基于抽象双工字节流的 JSON-RPC 2.0 协议帧收发器（完整处理请求、响应、通知、请求 ID 关联、解析错误、未知方法与畸形参数错误码），默认提供 stdio 与本地 IPC 传输绑定，并保持核心 `ironside-kernel` 零网络与传输依赖
- [x] 实现明确锁定规范版本日期的 MCP 服务端 **Protocol Adapter**（含能力协商初始化生命周期），透传 `traceparent` 至内核 **Action Log**
- [x] 将 **Semantic Tree** 摘要视图、按 **SemanticKey** 寻址的局部子树及挂起 **Approval** 队列暴露为标准 MCP Resources，并支持资源变更订阅推送（含 RFC 6902 增量变更与版本刷新通知）
- [x] 将当前连接 **Actor** 依据 **Capability** 策略获授权的 **Action** 自动映射为标准 MCP Tools，每个 Tool 导出通过 meta-schema 校验的 JSON Schema Draft 2020-12 `inputSchema`；未获授权的动作不越权执行
- [x] 对入参 Schema 校验失败、未知字段、权限拒绝、乐观并发 `expected_revision` 冲突、**EditLease** 冲突与 **Approval** 挂起返回结构化且语义稳定的协议响应或标准错误码
- [x] 基于已确认的**内存双工协议测试 Seam**完成端到端回归：发送真实 JSON-RPC 2.0 / MCP 报文流驱动挂载了测试 **KernelApp** 的 **Agent Kernel**，同步使用标准 JSON Schema Draft 2020-12 校验器验证全部导出 Tool/Resource 描述与真实响应实例
- [x] 全量 Workspace 质量门禁与单文件 ≤ 500 行约束全部通过

## Comments

- 已完成全部实现、双轴 Code Review（Standards + Spec）修复及全量门禁验证（208 tests passed，三目标平台 clippy `-D warnings` 0 警告，workspace publish dry-run 通过）。
