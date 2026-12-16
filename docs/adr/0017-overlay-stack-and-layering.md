# 0017: 覆盖层栈、绝对定位与锚定定位

## 状态

已批准 - 2026-12-16。评审结论：模态覆盖层打开时自动隐藏被遮挡的原生控件岛；覆盖层限制在所在窗口内。

## 背景

布局只有 `Flex` 和 `Stack` 两种模式，没有绝对定位，**RenderScene** 按绘制顺序（`draw_calls`）叠放，也没有覆盖层机制。因此无法实现模态对话框（遮罩、焦点锁定、Esc 关闭）、锚定在控件旁边的下拉框/Popover/右键菜单，以及 Tooltip。`SemanticRole` 已定义 `Dialog`、`AlertDialog`、`Popover`、`Menu`、`MenuItem`、`Tooltip`，但默认映射没有交互实现。

## 决策

1. **绝对定位**：`Style` 增加 `position: Option<Position>`（`Relative`、`Absolute`）和 `inset: Option<Insets>`，直接映射到 Taffy 0.16 的 `position` 和 `inset`。绝对定位只用于覆盖层内部和局部装饰，不用来实现覆盖层本身。

2. **覆盖层是声明式节点**：新增 `WidgetNode::Overlay { spec: OverlaySpec, child: Box<WidgetNode> }`。覆盖层是否打开，取决于它是否出现在 `build` 的输出里，通常由应用的 `Signal` 控制。覆盖层在树中的位置决定两件事：
   - **锚点**：默认锚定到父 **Widget**，也可以锚定到一个点（右键菜单的指针位置）或整个视口（模态对话框）。
   - **生命周期**：父 **Widget** 卸载时覆盖层随之关闭。

3. **覆盖层栈由运行时维护**：运行时在协调时把 `Overlay` 节点移出正常布局流，按打开顺序压入覆盖层栈。每个覆盖层作为独立的 Taffy 根节点，以视口为约束单独布局。
   - **绘制**：**SceneBuilder** 先输出主树，再按栈顺序输出各覆盖层。**RenderScene** 不需要新增 z-index 字段。
   - **Hit Test**：从栈顶向下测试。模态覆盖层会挡住它下面的所有内容，点击遮罩不会落到下层。`OverlaySpec::pass_through`（Tooltip 使用）让覆盖层不参与 **Hit Test**。

4. **锚定定位是纯函数**：`place(anchor_rect, content_size, viewport, placement) -> Rect` 放在 `ironside-engine::layout`。`placement` 包括首选方向（上、下、左、右）和对齐方式。内容超出视口时先翻到对侧，仍超出时沿边缘平移收回视口。它可以脱离运行时单独做单元测试。

5. **关闭由应用决定**：运行时检测到 Esc 或点击覆盖层外部时，向覆盖层根节点发送 `Event::Dismiss(DismissReason)`，`DismissReason` 为 `Escape` 或 `OutsidePointer`。是否真的关闭，由应用修改自己的 `Signal` 决定。`OverlaySpec::dismiss` 控制哪些原因会触发这个事件。

6. **焦点锁定与归还**：模态覆盖层挂载时，运行时记住当前焦点，并把 Tab 循环限制在覆盖层子树内。覆盖层卸载时，焦点还给记住的 **Widget**；如果它已经不存在，就还给覆盖层的父 **Widget**。

7. **Tooltip 延迟依赖 ADR-0016 的运行时时钟**：悬停达到延迟后，控件自行打开 Tooltip 覆盖层。

8. **语义与终端降级**：
   - **Semantic Tree** 中的 `Dialog`/`AlertDialog`/`Popover`/`Menu`/`Tooltip` 节点，由默认映射包装成对应的 `Overlay` 节点。
   - **Terminal Renderer** 按同样的栈顺序把覆盖层绘制到 **CellBuffer** 上，圆角和阴影按 ADR-005 降级。
   - Agent 通过 **Semantic Tree** 观测对话框是否打开，不需要感知覆盖层栈。

9. **模态覆盖层自动隐藏原生控件岛（修订 ADR-0011 的使用约束）**：ADR-0011 规定 **Native View Island** 固定在 GPU 自绘层之上，这一点不变。模态覆盖层打开时，宿主隐藏该窗口内所有 **Native View Island**；覆盖层关闭后恢复显示。隐藏不销毁原生视图，原生控件的输入内容和光标位置都保留。非模态覆盖层（Popover、菜单、Tooltip）与原生控件岛的矩形相交时，同样隐藏相交的那几个原生控件岛。
   - 运行时对外报告「当前是否有模态覆盖层」和「各非模态覆盖层的矩形」，由第 5 层宿主（`ironside-ui`）调用 `ironside-platform` 执行隐藏，第 3 层和第 4 层之间不产生新依赖。
   - 核实结果：`ironside-platform` 的 `NativeTextInputState` 和 `NativeIslandHost` 目前没有可见性字段，`sync` 只能创建或销毁。需要增加 `visible` 字段，并为 macOS（`NSView.setHidden`）、Windows（`ShowWindow`）、Linux（X11 unmap/map）实现隐藏。
   - 原生控件岛被隐藏时如果持有焦点，焦点先交还给 Rust **Runtime**，再由决策 6 的焦点锁定接管。

10. **覆盖层限制在所在窗口内**：覆盖层不会创建独立的系统窗口。锚定定位的视口就是所在窗口的内容区，放不下时靠决策 4 的翻转和平移解决；仍然放不下时，覆盖层收缩到视口大小，内容在内部滚动（依赖阶段 2 的滚动容器）。

## Considered Options

- **命令式 API（`ctx.open_overlay(...)` 返回句柄）**：接近传统 GUI 框架。放弃原因：`Component::build` 是纯函数，事件处理器也拿不到上下文，命令式打开需要额外的句柄传递和生命周期管理；声明式节点直接复用现有的协调与卸载逻辑。
- **覆盖层创建独立系统窗口，可以超出主窗口**：下拉框靠近窗口底部时也能完整显示。放弃原因：要和阶段 4 的多窗口、各平台窗口层级以及 IME 候选框交互一起处理，复杂度高；在窗口内翻转和平移已能满足需要。
- **原生控件岛不处理，由应用自行避让**：零实现成本。放弃原因：模态对话框会被原生控件岛穿透，用户可以在对话框打开时继续操作下层的原生控件，破坏焦点锁定。
- **`Style` 加 z-index，让任意节点浮起**：通用性更强。放弃原因：仍然解决不了焦点锁定、外部点击关闭和锚定定位，而且 z-index 与裁剪（`Overflow::Clip`）的交互复杂，容易出现被父容器裁掉的弹层。

## Consequences

- `ironside-core` 增加 `Position`、`OverlaySpec`、`DismissReason` 等纯数据类型，以及 `WidgetNode::Overlay` 变体，属于破坏性变更（与 ADR-0016 已定事项 2 一并在 0.5.0 处理）。
- `ironside-engine` 的协调、布局、**Hit Test**、**SceneBuilder** 和焦点管理都需要感知覆盖层栈。
- `ironside-platform` 的 Native View Island 宿主增加可见性控制，三个平台都需要实现，Linux 和 Windows 至少通过交叉 clippy。
- GLOSSARY 需要新增 **Overlay**、**Overlay Stack**、**Anchor** 等术语。
