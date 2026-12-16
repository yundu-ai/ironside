# 26: WinitHost 多窗口

**Phase:** 阶段 4：桌面宿主（缺口 6、7、8）

**What to build:** `WinitHost` 支持运行期创建、关闭、隐藏、显示多个窗口，每个窗口一个独立组件根。

**Blocked by:** 10

**Status:** ready-for-agent

- [ ] 窗口句柄类型与按窗口路由事件、渲染器生命周期
- [ ] 关闭窗口时可改为隐藏（由应用决定）
- [ ] 离线测试覆盖窗口注册表与事件路由；示例手动验证
- [ ] 在浏览器宿主上，创建第二个窗口返回明确的「不支持」结果，不 panic（ADR-0018 决策 4）
- [ ] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments
