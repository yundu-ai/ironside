# 05: 端侧 `DebugEvent` 回流至宿主机 `Inspector` 与 MCP 观测面

**What to build:** 让预览客户端采集的端侧性能与诊断事件（如 GPU 帧耗时、掉帧计数、端侧资产缓存命中率与输入 RTT）通过预览通道回传至开发机，并无缝汇入现有 `Inspector` 实时缓冲与 MCP `2026-07-28` 只读观测接口，使开发者与 AI Agent 可以在开发机侧一站式同时查看宿主机布局耗时与真机渲染指标。

**Blocked by:** 01: 最小端到端 Remote `RenderScene` 握手与帧推送闭环

**Status:** resolved

- [x] 预览协议支持客户端批量上报结构化端侧 `DebugEvent`（带来源客户端标识与单调时间戳），不阻塞主渲染帧通道
- [x] 宿主机收到端侧 `DebugEvent` 后自动写入共享调试事件缓冲，且不改变业务 `Agent Kernel` 状态或推进 `Revision`
- [x] 端到端测试验证客户端上报的真机帧耗时与掉帧指标可通过现有 `Inspector` 查询及 MCP 只读工具检索到完整记录
- [x] 当客户端断开连接后，宿主机调试缓冲清理或标记会话结束，不产生内存泄漏
