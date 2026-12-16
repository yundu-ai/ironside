# 27: 宿主扩展点：原生句柄、自定义事件、窗口控制

**Phase:** 阶段 4：桌面宿主（缺口 6、7、8）

**What to build:** 按 spec 缺口 7 暴露宿主扩展点。

**Blocked by:** 26

**Status:** ready-for-agent

- [ ] 暴露 `raw-window-handle`（`HasWindowHandle`/`HasDisplayHandle`）
- [ ] 应用自定义事件类型注入事件循环（托盘点击、菜单命令）
- [ ] 窗口控制 API：显示、隐藏、聚焦、标题、任务栏进度（平台不支持时返回明确结果）
- [ ] 三目标交叉 clippy 通过
- [ ] 浏览器宿主上的窗口控制与原生句柄返回明确的「不支持」结果
- [ ] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments
