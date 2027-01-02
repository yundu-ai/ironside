# 12: 标准控件生产级打磨（`ToastHost`、`DataTable`、`ComboBox`、`DropdownMenu`、`Button`）

**What to build:** 修复标准控件库中直接影响真实桌面/终端应用可用性的五大短板：将 `ToastHost` 改造为非阻断角落锚定覆盖层并支持自动消失 TTL；为 `DataTable` 接入 **Pointer Capture** 列宽拖拽、可定制数值/类型比较排序与键盘焦点滚动跟随；为 `ComboBox` 弹层增加限高滚动与空匹配态；让 `DropdownMenu` 方向键自动跳过禁用项并支持悬停高亮；修复 `Button` 忽略调用方自定义文本色的问题。

**Blocked by:** 01 (`01-runtime-dirty-flags-and-event-loop`), 08 (`08-runtime-retained-component-state`)

**Status:** resolved

- [x] `ToastHost` 改为通过非阻断覆盖层锚定在视口角落渲染（不挤占主文档流），并支持按条目 TTL 借助运行时 Sans-I/O 时钟自动移除
- [x] `DataTable` 列宽拖拽支持 **Pointer Capture**（鼠标移出列头不中断），排序支持数值/自定义比较器（修正 `"10" < "2"` 字符串字典序误排），且键盘 `ArrowUp`/`ArrowDown` 移动焦点时同步更新可视滚动区
- [x] `ComboBox` 下拉面板支持 `max_height` 与自动滚动，避免选项较多时撑破视口，并提供无匹配项空态提示
- [x] `DropdownMenu` 键盘上下导航自动跳过 `disabled` 项，鼠标悬停即时更新高亮项
- [x] `Button` 尊重调用方通过样式覆盖传入的文本前景色，不再无条件以主题强调文本色覆盖
- [x] 通过无头控件集成测试覆盖全部 5 个控件的行为契约，满足单文件 ≤ 500 行与 `clippy` 门禁
