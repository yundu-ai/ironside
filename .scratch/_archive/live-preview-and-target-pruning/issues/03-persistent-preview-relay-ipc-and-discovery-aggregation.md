# 03: 长驻 `Preview Relay`、全双工本机 IPC 与稳定 `DiscoveryRegistry` 汇聚

**What to build:** 打通开发机端到端实时预览与 AI Agent 联调主链路——运行 `is dev --qr` 并指定目标应用（`--package` / `--bin` / `--example`）后，长驻 **Preview Relay** 打印可逆扫描二维码并持有局域网/回环预览端口，通过本机回环 TCP 全双工 IPC 实时将运行中的业务进程画面与资产推送给所有已连 **Preview Client** 并回注真机交互事件；同时由 **Preview Relay** 持有跨子进程生命周期不变的本地发现端点，使既有 `is observe`、`is actions`、`is invoke`、`is mcp` 与 **Inspector** 自动观测并操控真机预览会话及手机回传的 **Debug Event**。

**Blocked by:** 02: 多视口无头运行器与运行时 `TargetPlatform` 布局上下文

**Status:** ready-for-agent

- [ ] 移除 `is dev` 中不存在的硬编码演示目标，支持通过 `--package`、`--bin` 与 `--example` 显式选择开发机运行的业务目标（提供可运行的默认目标）
- [ ] 建立业务子进程与长驻 **Preview Relay** 之间的全双工本机回环 TCP IPC（随机端口 + 一次性本机 Secret 经环境变量注入），复用版本化长度前缀帧协议，在 macOS / Linux / Windows 上双向实时转发 `ViewportMetrics`、合并后的输入事件、去重 **RenderScene**、资产载荷与统一 `.native()` 快照
- [ ] 长驻 **Preview Relay** 持有单一稳定的 `DiscoveryRegistry` 注册项，在同一本地发现端点上统一提供：① `Debug Mode` 只读调试能力（将手机端上报的帧耗时、掉帧与 RTT 等 **Debug Event** 实时写入共享事件缓冲供 **Inspector** 读取）；② 透传至当前活跃业务进程的 **Agent Kernel** MCP 语义观测与治理调用，且保持 Layer 4 `ironside-protocol` 零局域网二进制帧流依赖
- [ ] 通过单条真实 loopback 端到端集成测试验证：手机参考客户端完成 Token 握手 → 上报异构视口 → 收到真实业务首帧并触发点击/输入交互推进 **Revision** → 经 `LocalAttachSession` 调用 `is observe`/`is invoke` 等价语义方法与 **Inspector** 调试接口均能实时观测到最新状态与真机 **Debug Event**
- [ ] 通过全工作区格式化、本机与 Linux/Windows 交叉 Clippy 零警告、单文件 `<= 500` 行检查以及现有 CLI 测试零回归
