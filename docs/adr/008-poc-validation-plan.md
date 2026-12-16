# ADR-008: POC 验证计划

## 状态

已批准 - 2026-09-22

> **当前进展（2026-12）**：POC-1 ~ POC-6 均已完成实现与全量验证（具体演进与边界修订见 [ADR-0009](0009-self-contained-styled-widget-tree.md)、[ADR-0010](0010-renderer-host-boundaries-and-terminal-backend.md)、[ADR-0011](0011-native-island-zorder-and-mobile-app-controller.md)）；POC-7（Plugin API）待后续迭代推进。下文保留原始计划清单以供追溯。

## POC 目标

验证核心架构决策是否可行，识别技术风险，为 Phase 1-8 实施提供依据。

## POC 清单

### POC-1: Widget Tree + Reactive Runtime

**目标**: 验证 Component/Widget Tree 与响应式系统集成

**验证项**:

- [ ] Component trait 定义合理
- [ ] WidgetNode 能表达基本 UI 结构
- [ ] Signal 更新触发 Widget Tree 重建
- [ ] Event 传递流程正确

**测试用例**:

```rust
#[test]
fn widget_tree_updates_with_signal() {
    let (tx, rx) = channel();
    let signal = signal(0);

    let widget = create_widget(move || {
        signal.read(); // 依赖信号
        WidgetNode::text(format!("Count: {}", signal.read()))
    });

    signal.set(1); // 触发更新
    assert!(tx.recv().is_some()); // 验证更新传递
}
```

**通过标准**: 单元测试覆盖率 > 80%

---

### POC-2: Layout Engine 验证

**目标**: 验证 Taffy 作为 Layout Engine 的可行性

**验证项**:

- [ ] Taffy 能处理 Ironside 的 Constraints
- [ ] FlexLayout 实现正确
- [ ] StackLayout 实现正确
- [ ] 布局计算性能可接受 (< 1ms for 1000 nodes)

**测试用例**:

```rust
#[test]
fn taffy_flex_layout() {
    let mut layout_tree = LayoutTree::new();
    let root = layout_tree.add_node();
    let child1 = layout_tree.add_node();
    let child2 = layout_tree.add_node();

    layout_tree.set_flex_direction(root, FlexDirection::Column);
    layout_tree.add_child(root, child1);
    layout_tree.add_child(root, child2);

    let constraints = BoxConstraints::tight(Size::new(800.0, 600.0));
    let size = layout_tree.measure(root, constraints);

    assert!(size.width <= 800.0);
    assert!(size.height <= 600.0);
}
```

**通过标准**: 性能测试 P99 < 5ms

---

### POC-3: GPU Renderer + RenderScene

**目标**: 验证 wgpu + RenderScene 架构

**验证项**:

- [ ] RenderScene 能描述基本绘制命令
- [ ] GPU Renderer 能创建窗口
- [ ] GPU Renderer 能提交绘制命令
- [ ] Surface Lost 处理正确

**测试用例**:

```rust
#[test]
fn gpu_renderer_draw_call() {
    let renderer = GpuRenderer::new();
    let mut scene = RenderScene::new();

    scene.add_draw_call(DrawCall {
        geometry: Geometry::Rectangle(Rect::new(0, 0, 100, 100)),
        color: Color::rgb(255, 0, 0),
        ..Default::default()
    });

    renderer.render(&scene).unwrap();
}
```

**通过标准**: 窗口能显示红色方块

---

### POC-4: GPU + Native View Island

**目标**: 验证混合渲染架构

**验证项**:

- [ ] GPU Renderer 能与 Native View 共存
- [ ] 视觉一致性（位置、大小匹配）
- [ ] 事件传递正确（跨后端）
- [ ] 性能开销可接受

**平台测试**:

- [ ] Windows: Win32 HostWindow
- [ ] macOS: NSView
- [ ] Linux: Wayland/X11

**通过标准**: 混合 UI 显示正确，无明显性能下降

---

### POC-5: Mobile/HarmonyOS Host

**目标**: 验证移动平台支持

**验证项**:

- [ ] Android: JNI桥接，Surface 创建
- [ ] iOS: UIKit 桥接，UIView 创建
- [ ] HarmonyOS: ArkUI 桥接（最小验证）

**测试用例**:

```rust
#[cfg(target_os = "android")]
#[test]
fn android_surface_creation() {
    let host = AndroidHost::new();
    let surface = host.create_surface();
    assert!(surface.is_some());
}
```

**通过标准**: 移动端窗口能创建并显示内容

---

### POC-6: Terminal Cell Renderer

**目标**: 验证终端渲染能力

**验证项**:

- [ ] TerminalRenderer 实现 Renderer trait
- [ ] Text 渲染正确
- [ ] Container 布局正确
- [ ] 颜色支持 (16/256/TrueColor)
- [ ] 输入事件处理（键盘、鼠标）

**测试用例**:

```rust
#[test]
fn terminal_renderer_text() {
    let renderer = TerminalRenderer::new(80, 24);
    let mut scene = RenderScene::new();

    scene.add_draw_call(DrawCall::text(0, 0, "Hello", Color::white()));

    let output = renderer.render(&scene);
    assert!(output.contains("Hello"));
}
```

**通过标准**: 终端能正确显示文本和基本布局

---

### POC-7: Plugin API

**目标**: 验证插件系统架构

**验证项**:

- [ ] Plugin trait 定义合理
- [ ] Extension Registry 工作正常
- [ ] Capability 权限模型正确
- [ ] Static Plugin Loader 工作

**测试用例**:

```rust
#[test]
fn plugin_extension_registration() {
    let registry = ExtensionRegistry::new();

    let plugin = TestPlugin::new();
    registry.register_extension(&plugin, "button_factory");

    let extensions = registry.get_extensions("button_factory");
    assert_eq!(extensions.len(), 1);
}
```

**通过标准**: 插件能注册和查询扩展

---

## POC 执行计划

| POC   | 优先级 | 预估时间 | 风险等级 |
| ----- | ------ | -------- | -------- |
| POC-1 | P0     | 1周      | 低       |
| POC-2 | P0     | 1周      | 低       |
| POC-3 | P0     | 2周      | 中       |
| POC-4 | P1     | 3周      | 高       |
| POC-5 | P1     | 4周      | 高       |
| POC-6 | P0     | 1周      | 低       |
| POC-7 | P2     | 2周      | 中       |

## 风险应对

### 高风险 POC (POC-4, POC-5)

- **风险**: 平台兼容性问题
- **应对**:
  - 优先使用成熟框架的桥接方案
  - 准备降级方案（纯 GPU 渲染）
  - 获取平台专家支持

### 中风险 POC (POC-3, POC-7)

- **风险**: API 变更，性能问题
- **应对**:
  - 保持接口抽象，易于替换
  - 性能基准测试驱动迭代
  - 定期重新评估技术选型

## 通过标准

所有 POC 通过需满足：

1. 代码审查通过
2. 单元测试 > 80% 覆盖率
3. 性能测试达标
4. 文档完整

## 失败标准

任一 POC 未通过：

1. 重新评估架构设计
2. 调整技术选型
3. 更新 ADR 文档

## 参考

- Rust Testing Book: https://doc.rust-lang.org/book/testing.html
- wgpu examples: https://github.com/gfx-rs/wgpu/tree/trunk/examples
