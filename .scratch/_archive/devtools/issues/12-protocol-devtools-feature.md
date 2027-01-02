# 12: protocol `devtools` feature、`ActorKind::Inspector` 与 debug 资源

**What to build:** `ironside-protocol` 新增默认关闭的 `devtools` feature，提供一个只读的 `ActorKind::Inspector`，并通过 MCP 暴露 debug 事件相关的资源与订阅；高亮等调试操作不会进入 Action 管线，也不会推进 Revision。

**Blocked by:** 01, 03

**Status:** done

- [ ] `ironside-protocol` 新增 `devtools` feature，默认关闭
- [ ] `ActorKind` 新增 `Inspector` 变体，在 `ActorSelector` 中只有只读能力
- [ ] 新增 MCP 资源用于读取/订阅 Debug Event 流（`resources/list|read|subscribe|unsubscribe`）
- [ ] 新增 `debug/highlight` 操作，验证其不产生 Action、不推进 Revision
- [ ] 不开启 `devtools` feature 时，协议行为和资源列表与现状一致
