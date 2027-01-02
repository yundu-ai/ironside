# 02: 桌面默认开启 AccessKit 无障碍与浮层富文本一致测量

**What to build:** 让默认配置构建的桌面应用开箱即向操作系统暴露 AccessKit 无障碍树并响应辅助技术操作，同时让弹窗与抽屉等浮层内的多样式富文本按每个样式片段准确测量宽高，消除窄屏折行重叠。

**Blocked by:** None (can start immediately)

**Status:** done

关联规格用户故事 7、8、30，遵循 ADR-0040、ADR-0043 与 ADR-0053。

- [x] 将 `a11y-accesskit` 提升为桌面默认启用特性，通过默认特性构建的桌面应用自动导出携带稳定 **SemanticKey** 的无障碍树，并响应辅助技术触发的交互动作完成状态更新。
- [x] 保持无头环境与移动最小 **Platform Slice** 在 `--no-default-features` 下完全隔离桌面无障碍依赖，零跨平台依赖渗透。
- [x] 补齐引擎浮层布局阶段对 `TextMeasurer` 富文本测量协议的调用，使同一多样式富文本在窄屏约束下置于主树与浮层时产出一致的测量尺寸与排版几何。
- [x] 补充覆盖桌面默认 AccessKit 树导出与动作激活、以及窄屏浮层多样式富文本与主树测量一致性的端到端回归测试，并在全工作区桌面与交叉检查中零警告通过。

## Comments

- 2026-12-30 已完成实施与复验：`a11y-accesskit` 已合入桌面默认特性并通过 `desktop_default_accesskit_e2e`、`--no-default-features` 零渗透隔离；`compute_overlays` 已统一走 `measure_text_leaf` 并通过 `overlay_rich_text_layout` 窄屏一致回归测试。
