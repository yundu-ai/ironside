# 08: **Runtime** 托管组件局部状态槽与核心控件状态迁移

**What to build:** 在 **Runtime** 中为每个已挂载的 `WidgetId` 引入类型化局部状态槽（经 `BuildContext` 访问），使协调复用后的子 **Widget** 在父 **Component** 重建时完整保留其局部交互状态，卸载时随 **Scope** 自动清理；同步迁移全部带内部状态的标准控件，彻底消除父级刷新清空焦点/弹层/高亮/滚动的系统性缺陷，并清除 `ColorPicker` 在 `build()` 中直接写信号的反模式。

**Blocked by:** 02 (`02-reactivity-glitch-free-and-zero-copy`)

**Status:** resolved

- [x] **Runtime** 按已挂载 `WidgetId` 维护类型化局部状态槽与关联 **Scope**，在 `BuildContext` 提供受控状态获取/初始化入口（支持按键索引并在调试期诊断类型冲突）
- [x] 父 **Component** 触发重建且子 **Widget** 被协调复用（同位置或同 Key）时，托管局部状态槽值保持不重置；子 **Widget** 卸载时自动释放状态槽与关联 **Scope**
- [x] 迁移 `TextInput`、`CodeEditor`、`DatePicker`、`ComboBox`、`DropdownMenu`、`Tooltip`、`DataTable` 的内部局部状态至 **Runtime** 托管槽（保留外部受控 Signal 模式不受影响）
- [x] 移除 `ColorPicker` 渲染期 `build()` 直接写外部 **Signal** 的反模式，改为事件驱动或派生读取
- [x] 新增父组件频繁重建下子控件状态持续性集成测试，覆盖焦点、弹层开关、高亮项、滚动位置与卸载回收，满足单文件 ≤ 500 行与 `clippy` 门禁
