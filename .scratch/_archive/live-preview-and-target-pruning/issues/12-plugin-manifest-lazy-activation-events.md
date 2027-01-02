# 12: `Plugin` 清单 `activation_events` 按需懒激活

**What to build:** 让安装大量运行期 **Plugin** 的 Ironside 应用仍保持极速冷启动——应用启动阶段仅解析轻量的 **Plugin Manifest** 元数据而不立即初始化所有插件沙箱，直到用户或 AI Agent 首次渲染插件贡献的 **Extension Point** 或首次派发插件声明的 **Action** 时，才按需实例化对应插件并严格执行 Default-Deny **Capability** 权限校验。

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] 扩展 **Plugin Manifest** 结构与校验器，新增可选的声明式 `activation_events` 列表（覆盖指定 **Extension Point** 首次渲染、指定 **Action** 首次派发以及显式启动激活项，缺省时保持既有兼容行为）
- [ ] 插件宿主运行时启动阶段仅解析、校验并索引 **Plugin Manifest**，对声明了懒激活条件的插件保持未实例化状态（零 Wasmtime 沙箱创建与内存分配）
- [ ] 当目标 **Extension Point** 首次被查询渲染或目标 **Action** 首次被派发时，运行时自动触发对应 **Plugin** 的一次性按需初始化与挂载，同时完整执行既有版本约束与 Default-Deny **Capability** 策略评估；激活失败时返回结构化错误且不影响宿主及其他插件运行
- [ ] 通过插件运行时集成测试（覆盖冷启动零实例化验证、首次命中 **Extension Point** 激活、首次命中 **Action** 激活、重复触发不重复初始化与无权限拒绝场景）、跨平台 Clippy 零警告与单文件 `<= 500` 行检查
