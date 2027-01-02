# 17: `DockLayout` 停靠工作台、桌面多窗口协同与基于 `RenderScene` 的矢量 PDF/原生打印

**What to build:** 为桌面生产力与商业软件补齐三大企业级形态能力：可自由嵌套分割、五向拖拽停靠、序列化持久化且受 **Agent Kernel** 语义编排的 `DockLayout` 工作台；支持多窗口角色、跨窗口共享实时状态与面板撕离成独立原生窗口的多窗口协调机制；以及直接消费分页 **RenderScene** 输出可检索矢量 PDF 并唤起系统原生打印对话框的可选打印导出管线。

**Blocked by:** 16: `ViewportClass` 自适应多形态导航、多选数据重组件与 AI 流式 Markdown

**Status:** resolved

- [x] `DockLayout` 工作台支持任意嵌套分割条拖拽、Tab 页签组内排序与跨组五向停靠、面板折叠与最大化、布局树 JSON 往返持久化，并向 **Semantic Tree** 暴露标准工作区编排 **Action**
- [x] 桌面多窗口管理区分主窗、文档窗、辅助工具浮窗、模态子窗与弹出窗角色，所有窗口共享同一 **Agent Kernel** 与主题/语言信号并维护各自独立焦点链与无障碍根节点；支持将工作台面板撕离为独立窗口或拖回合并（Wayland 显式声明协议约束与降级行为）
- [x] 基于后端无关的分页 **RenderScene** 提供可选第 4 层矢量 PDF 渲染导出与原生打印桥接（默认不引入重打印依赖，零第 4 层横向依赖），导出文档保留文本可检索性与矢量图形清晰度
- [x] 自动化测试覆盖工作台停靠/拆合/序列化、多窗口焦点与状态跨窗同步、矢量 PDF 结构与内容校验、零默认依赖污染检查以及三端交叉 Clippy 零警告

## Verification

- 2026-12-27: `cargo test -p ironside-render-pdf --locked`（1/1）、`cargo test -p ironside-ui --test dock_and_multiwindow --locked`（2/2）与 `cargo clippy -p ironside-render-pdf --target wasm32-unknown-unknown --locked -- -D warnings` 全绿；`cargo tree -p ironside-render-pdf --edges normal --locked` 实证仅依赖 `ironside-core`（零第 4 层横向依赖、零重打印外部依赖）；全部生产文件严格 `<= 500` 行。
