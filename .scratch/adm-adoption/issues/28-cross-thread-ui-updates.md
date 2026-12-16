# 28: 不依赖 Kernel 的跨线程界面更新 API

**Phase:** 阶段 4：桌面宿主（缺口 6、7、8）

**What to build:** 提供 `Send + Clone` 的 UI 代理，从任意线程投递闭包或类型化消息到 UI 线程执行并触发重绘。

**Blocked by:** 26

**Status:** ready-for-agent

- [ ] 桌面、终端、`AppController` 三个宿主都支持
- [ ] tokio 示例：后台任务每秒推送数据更新界面（tokio 只作为示例 dev-dependency）
- [ ] 离线测试：从另一个线程投递后 UI 线程状态更新
- [ ] 在 wasm 单线程环境下 API 保持一致：经事件循环代理投递，不创建线程（ADR-0018 决策 3）
- [ ] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments
