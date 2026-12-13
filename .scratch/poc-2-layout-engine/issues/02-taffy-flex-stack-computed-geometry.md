# 02: 接入 Taffy 实现 Flex / Stack 布局、ComputedGeometry 与 TextMeasurer

**What to build:** 将 `ironside-layout` 中与术语表冲突的 `BoxConstraints` 修正为 `ComputedGeometry`，接入 `taffy` 引擎实现逻辑坐标系下的 Flex 布局、Stack 布局与盒子模型计算，并提供可注入的 `TextMeasurer` 协议（支持单行与按最大宽度自动折行），按功能拆分为清晰的源码子模块。

**Blocked by:** 01

**Status:** ready-for-agent

- [ ] 将 `ironside-layout` 原 `BoxConstraints` 重命名为 `ComputedGeometry`（包含逻辑坐标 `rect: Rect<f32>` / `position` / `size` 与可选 `baseline: Option<f32>`），对齐 `GLOSSARY.md` 并同步 `ironside-ui` 门面重导出
- [ ] `ironside-layout` 接入 `taffy`，按职责拆分为几何输出、文本测量、布局树引擎与门面导出子模块
- [ ] 定义 `TextMeasurer` trait，接收文本内容、字号/样式与 `max_width: Option<f32>` 返回测量 `Size<f32>`；提供默认等宽估算实现（支持单行测量与按 `max_width` 自动折行）
- [ ] 支持 Flex 布局（`Row` / `Column`、主轴/交叉轴对齐、`gap`、`flex_grow`、`flex_shrink`）、尺寸约束（`width` / `height` / `min_*` / `max_*`）、`padding`、`margin` 与 `Overflow::{Visible, Clip}`
- [ ] 支持 `StackLayout`（容器内子项按对齐方式层叠在容器区域内，尺寸由最大子项或显式尺寸决定）
- [ ] 支持 `Constraints` 输入约束（含定宽/定高/松散视口约束），输出每个节点的**全局逻辑坐标** `ComputedGeometry`（已累加父节点偏移）
- [ ] 集成测试覆盖：嵌套 Flex（Row + Column）、`flex_grow` 剩余空间分配、`padding`/`margin`/`gap`、`StackLayout` 层叠对齐、单行与自动折行文本测量、以及视口尺寸变化重新计算
