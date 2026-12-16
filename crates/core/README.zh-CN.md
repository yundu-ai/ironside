# ironside-core

[English](README.md) | **简体中文**

[Ironside](https://github.com/yundu-ai/ironside) 框架的共享核心纯数据模型与协议层。

`ironside-core` 位于 Ironside 工作区架构的**第 2 层**，承载基础几何、类型化样式、统一 `Semantic Tree`、Agent 治理协议、组件/Widget 模型、与渲染后端无关的 `RenderScene`、`Renderer` trait、文本模型以及无障碍投影。默认仅依赖 `serde` 与 `serde_json`（可选 `schema` feature 引入 `schemars`），不引入布局、GPU、窗口、终端或异步运行时等重依赖。

## 模块概览

| 模块        | 职责                                                                                                                                                                                                                 |
| ----------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `types`     | 核心标识符（`WidgetId`、`ComponentId`、`IdGenerator`）与统一 `Error` 枚举                                                                                                                                            |
| `geometry`  | 二维几何原语（`Point`、`Size`、`Rect`、`Insets`、`Transform`）                                                                                                                                                       |
| `style`     | Rust 类型化样式定义（`Style`、`StateStyle`、`Color`、`Border`、`LayoutMode`、`FlexLayout`、`StackLayout`、`Overflow`），不依赖 CSS                                                                                   |
| `component` | 可组合的 `Component` / `VoidComponent` trait、`BuildContext`、`WidgetNode` 与 UI `Event` 类型                                                                                                                        |
| `widget`    | 运行期 `Widget`、`WidgetKind`、`WidgetTree` 与 `WidgetChanges` 模型                                                                                                                                                  |
| `scene`     | 渲染器无关的 `RenderScene`、`DrawCall`、`Clip`、`PathOp`、`TransformOp` 与 `ImageId`                                                                                                                                 |
| `render`    | 与具体后端解耦的 `Renderer` trait（`render`、`name`、`supports`）                                                                                                                                                    |
| `text`      | `TextStyle`、`TextAlign`、`TextMetrics` 与 `TextEditor` 文本模型                                                                                                                                                     |
| `semantic`  | 统一 `SemanticTree`、`SemanticTreeBuilder`、稳定 `SemanticKey` 路径、8 大标准语义族（`SemanticFamily` / `SemanticRole`）、`ActionBinding`、媒体轨道与矢量图形载荷                                                    |
| `agent`     | Agent Kernel 治理协议：`Actor`、`ActorKind`、`ActionDescriptor`、`ActionRequest`、`ActionOutcome`、`ActionRisk`、`Revision`、`EditLease`、`CapabilityPolicy`、`ApprovalRecord`、`ActionLogEntry` 与 `PluginManifest` |
| `a11y`      | 从 `SemanticTree` 确定性派生的 `AccessibilityTree`、`AccessibleNode`、`Role` 与 `State`                                                                                                                              |

## Feature Flags

| Feature  | 默认值 | 说明                                                                                          |
| -------- | ------ | --------------------------------------------------------------------------------------------- |
| `schema` | 关闭   | 为语义树与 Agent 协议类型启用 `schemars::JsonSchema` 派生，支持导出 JSON Schema Draft 2020-12 |

## 使用示例

```rust
use ironside_core::semantic::{
    ActionBinding, SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTreeBuilder,
};
use serde_json::json;

let mut builder = SemanticTreeBuilder::new();
let root = builder
    .set_root(
        SemanticNodeDraft::new(SemanticKey::new("demo.app")?, SemanticRole::Document)
            .with_label("Demo App"),
    )?;

builder.add_child(
    root,
    SemanticNodeDraft::new(SemanticKey::new("demo.app/save")?, SemanticRole::Button)
        .with_label("Save")
        .with_action(
            ActionBinding::new("demo.save")
                .with_trigger("press")
                .with_default_params(json!({})),
        ),
)?;

let tree = builder.build()?;
assert!(tree.get_by_key(&SemanticKey::new("demo.app/save")?).is_some());
# Ok::<(), Box<dyn std::error::Error>>(())
```

## 测试

```bash
# 默认 feature 测试
cargo test -p ironside-core --locked

# 启用 JSON Schema 派生测试
cargo test -p ironside-core --features schema --locked
```

## 许可证

遵循 [Apache License 2.0](https://github.com/yundu-ai/ironside/blob/main/LICENSE) 开源许可。
