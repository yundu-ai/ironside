# 01: 统一 `RuntimeDirtyFlags` 重绘真相源与桌面/覆盖层/焦点闭环

**What to build:** 修复桌面与终端交互链路中的静默断路，使 `:hover`/`:pressed` 样式切换、滚动条拖拽与声明式过渡动画插值帧全部稳定触发重绘；让 `Dialog`/`Popover`/`DropdownMenu`/`ComboBox`/`DatePicker` 在真实桌面与终端宿主支持点击外部关闭；令聚焦 **Widget**（含 `CodeEditor`）优先消费 `Key::Tab` 仅在继续传播时切焦点；禁用控件自动跳过 Tab 循环且焦点切换自动滚入视野；`Tooltip` 接入 `TooltipDelay`；指针局部坐标计入节点自身滚动偏移；终端宿主接入滚轮滚动与滚动/覆盖层感知 **Hit Test**。

**Blocked by:** None (can start immediately)

**Status:** resolved

- [x] **Runtime** 维护统一的 `RuntimeDirtyFlags`（结构变更、悬停/按下交互态、滚动/滚动条拖拽、活跃过渡动画、覆盖层变更、焦点变更），桌面与终端宿主统一按此驱动 `needs_redraw`，验证 `:hover`、滚动条拖拽与 `advance_time` 过渡帧均触发重绘
- [x] 桌面与终端宿主的指针按下路径接入覆盖层外部点击关闭，验证点击弹层外部时向覆盖层派发关闭事件
- [x] `Key::Tab` 先派发给当前聚焦 **Widget**，仅返回 `EventPropagation::Continue` 时执行焦点轮转，验证 `CodeEditor` 在真实宿主路径下可触发缩进/反缩进
- [x] 禁用节点从可聚焦序列排除，焦点切换按需调用 `scroll_into_view` 将新焦点滚入可视区
- [x] `Tooltip` 控件接入 `TooltipDelay` 时钟逻辑，不再在 `Enter` 时零延迟弹出
- [x] 指针局部坐标 `local_position` 扣除目标节点自身滚动偏移，滚动后的多行输入与代码编辑器点击不错行
- [x] 终端宿主收到滚轮时驱动滚动容器，指针命中改为经过覆盖层与滚动偏移感知的 **Hit Test**
- [x] 新增无头宿主集成测试覆盖全部 7 项行为，且满足单文件 ≤ 500 行与工作区 `fmt`/`clippy` 门禁
