# 04: 桌面 WinitHost 窗口、按需重绘与共享 Todo List 桌面闭环

**What to build:** 在平台层落地遵循 `GLOSSARY.md` 边界的桌面 `WinitHost`（管理窗口、事件循环与 **Surface**），接通高分屏坐标换算、**Hit Test** 派发、焦点键盘路由与按需全量重绘，并直接挂载 POC-6 的平台无关共享 Todo List 组件，在 macOS / Linux / Win11 桌面窗口跑通完整交互闭环。

**Blocked by:** `02: 桌面字体测量器与 GPU 文字离屏绘制`、`03: Surface 生命周期恢复与高分屏倍率缩放`、POC-6 `03: Runtime 最小焦点管理与 crossterm 终端宿主（键鼠与 Resize）`、POC-6 `04: 共享 Todo List 组件、终端可交互示例与 POC-6 验收收尾`

**Status:** done

- [x] 平台层实现基于 `winit 0.30` 的 `WinitHost`，负责窗口创建、**Surface** 供给、系统事件循环、Resize/倍率变更通知与原始键鼠事件转换
- [x] 实现按需全量重绘调度：仅在输入引发非空树变化、窗口缩放/倍率变更或 **Surface** 重建时请求重绘，静止时零空转
- [x] 鼠标点击物理坐标除以 `scale_factor` 换算为逻辑坐标后经 **Hit Test** 命中目标 **Widget**，切焦点并派发 **Event**；键盘输入按焦点路由并支持 `Tab` 轮转
- [x] 提供桌面 GPU 版可运行 Todo List 示例，零改动复用共享 Todo List 组件，验证新增、勾选、删除、All/Active/Done 筛选与窗口缩放响应
- [x] 离线调度与坐标换算集成测试覆盖：按需重绘触发条件、高分屏点击坐标换算命中与键盘事件闭环

## Comments

- 已交付 `WinitHost` + `DesktopApp`、`examples/todo-list-gpu.rs`（复用同一份 `TodoApp`）及 2× Retina Metal 无头端到端集成测试 `desktop_gpu_todo.rs`。
