# 13: 滚动容器：Overflow::Scroll/Auto 与滚动条

**Phase:** 阶段 2：滚动与覆盖层（缺口 2、4）

**What to build:** 实现可滚动容器。

**Blocked by:** 08, 10

**Status:** ready-for-agent

- [ ] `Overflow` 增加 `Scroll`、`Auto`；运行时持有滚动偏移（视图局部状态）
- [ ] `Wheel` 由最近的可滚动祖先消费，到边界后继续冒泡
- [ ] **Hit Test** 与 **SceneBuilder** 按滚动偏移换算坐标与裁剪
- [ ] GPU 滚动条绘制与终端降级
- [ ] 焦点移到不可见的子节点时自动滚动到可见
- [ ] 离线测试：注入滚轮，断言偏移、命中目标与 **RenderScene** 裁剪
- [ ] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments
