[English](SKILL.md) | **简体中文**

# Ironside `rsx!` 声明式界面开发指南

编写任何 Ironside 声明式界面视图时，**始终优先使用 `rsx!` 过程宏**（由 `ironside-widget-macros` 提供，经 `ironside::prelude::*` 与 `ironside_widget::rsx!` 直接重导出）。`rsx!` 在编译期通过 `rstml` 解析 XML/JSX 风格树，零运行期开销直编译为原生 `WidgetNode` / `StyledNode` / `Interactive` / `Component` 表达式，完全不依赖 HTML、CSS、DOM 或 WebView。

## 1. 标准组件写法

```rust
use ironside::prelude::*;

struct Counter(Signal<usize>);

impl Component for Counter {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let count = self.0; // Signal<T> 为 Copy 句柄，闭包捕获无需 .clone()
        rsx! {
            <Col surface p={20} gap={12}>
                <Row items-center gap={12}>
                    <Text title_md>"Count: " {count.get()}</Text>
                    <Spacer />
                    <PrimaryButton on_click={count.updater(|n| *n += 1)}>
                        "Increment"
                    </PrimaryButton>
                </Row>
                <Text muted>"通过 rsx! 零开销编译的纯原生界面。"</Text>
            </Col>
        }
    }
}
```

## 2. 编码约定与最佳实践

1. **默认首选 `rsx!`**：所有布局、文本、按钮、卡片与组件组合均首选 `rsx! { ... }`；仅在宏外动态拼装底层节点时再使用原始 `WidgetNode` / `StyledNode` 链式 API。
2. **属性支持短横线与下划线等价书写**：例如 `items-center` 与 `items_center` 完全等价（编译期自动将 `-` 规范化为 `_`）；`p={20}`、`gap={12}` 等无后缀整数字面量自动转为 `f32`。
3. **充分利用 `Copy` `Signal<T>` 句柄**：直接在 `on_click={...}` 中传入 `count.updater(|n| *n += 1)`、`flag.toggler()` 或 `value.setter(...)`，无需 `.clone()`。
4. **动态子节点直接插值 `{expr}`**：返回 `WidgetNode`、`Option<WidgetNode>`、`Vec<WidgetNode>` 或集合的表达式可直接以 `{expr}` 嵌入容器子节点；不支持动态 `{...}` 标签名。
5. **自定义 `Component` 直接作 PascalCase 标签**：任意实现 `Component` 的结构体均可写成 `<MyCard ... />` 或 `<Component value={my_card} />`。
6. **按需启用 `.native()` 原生控件**：6 类标准表单控件默认走 GPU 自绘，显式调用 `.native()` 时切换为对应操作系统的 **Native View Island** 真原生控件。

## 3. 渐进披露参考资料

- [`rsx!` 完整内置标签、属性与语法速查](references/rsx-syntax.md)
- 五层架构规范与一键门禁（`cargo gate:crates`）：参阅 `ironside` 技能。
- 新项目脚手架（`is new`）与 7 面板 Web DevTools（`is dev --devtools`）：参阅 `ironside-cli` 技能。
