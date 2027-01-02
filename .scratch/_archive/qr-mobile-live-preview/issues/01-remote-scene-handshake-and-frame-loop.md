# 01: 最小端到端 Remote `RenderScene` 握手与帧推送闭环

**What to build:** 打通从开发机到预览客户端的最小端到端 Remote `RenderScene` 预览链路。真实 `KernelApp`、`Runtime` 与场景构建器产出的 `RenderScene` 能经由宿主机 `PreviewServer` 在 loopback TCP 连接上完成带 128-bit 一次性随机 Token 校验与编解码能力（`encoding`）协商的握手，并将结构化场景帧无损推送至 `PreviewClient` 还原；错误或缺失 Token 的连接必须被立即拒绝，且全链路通过 `ironside-debug` 零外部依赖埋点记录序列化耗时与帧载荷大小。

**Blocked by:** None (can start immediately)

**Status:** resolved

- [x] `RenderScene`、`DrawCall`、`SceneTextStyle`、`SceneCursor` 及其关联几何/样式类型支持完整的序列化与反序列化，往返对比零字段丢失
- [x] 版本化长度前缀帧协议支持握手阶段协议版本与 `encoding`（首期 JSON）协商，畸形报文或不支持的版本返回明确协议错误并断开
- [x] `PreviewServer` 每次启动生成至少 128-bit 熵的一次性会话 Token；携带正确 Token 的客户端可建立持久会话，缺失或错误 Token 立即拒连
- [x] 集成测试通过真实 `KernelApp` + `Runtime` + loopback TCP `PreviewServer` ↔ `PreviewClient` 验证首帧推送与还原等价
- [x] `ironside-debug` 保持零外部依赖红线，且场景编码耗时与帧字节数可通过现有调试宏在开发态被记录
