# 02: MCP 传输：多连接 accept 与 Windows named pipe

**What to build:** MCP 的本地传输能同时接受多个客户端连接（而不是像现在这样只 accept 一个连接就不再接受新连接），并新增 Windows 上的 named pipe 传输，与现有 Unix socket 传输行为对齐。

**Blocked by:** None (can start immediately)

**Status:** done

- [ ] Unix socket 传输支持多个客户端同时连接，每个连接独立收发，互不影响
- [ ] 新增 Windows named pipe 传输，支持与 Unix socket 相同的多客户端语义
- [ ] 同一组 MCP 协议测试（resources、tools 等）分别在多客户端场景和 named pipe 场景下通过
- [ ] 一个客户端断开不影响其他已连接客户端的会话
