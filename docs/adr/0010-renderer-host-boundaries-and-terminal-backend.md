# 0010: Platform Host 与 GPU Renderer 边界澄清及 Terminal 自研 CellBuffer 选型

面向 POC-3（GPU Renderer）与 POC-6（Terminal Renderer），我们明确两项难以逆转的边界与技术选型：第一，桌面窗口与 **Surface** 唯一归属 **Platform Host**，**GPU Renderer** 仅消费 **RenderScene** 并升级至 `wgpu 24+` + `winit 0.30`；第二，**Terminal Renderer** 采用自研纯内存 **CellBuffer** 配合 `crossterm` 驱动 TTY，而非封装 `ratatui`。

## 决策细节

1. **窗口与 Surface 归属（澄清 ADR-008 措辞）**：`ADR-008` POC-3 验证项曾写作「GPU Renderer 能创建窗口」，与 `GLOSSARY.md` 和四层架构冲突。现明确由 `ironside-platform` 的 `WinitHost` 管理窗口、事件循环与 **Surface** 生命周期，`ironside-render-gpu` 专注将 **RenderScene** 渲染至给定 **Surface** 或无头离屏纹理（用于自动化像素测试）。
2. **桌面图形栈与刷新节奏**：升级至支持 `Arc<Window>` 持有 `Surface<'static>` 的 `wgpu`（`24+`）与 `winit 0.30`（`ApplicationHandler` 模型），彻底解决早期 `wgpu 22` 的借用生命周期阻塞；采用按需全量重绘（输入、Resize 或 `Signal` 变化时触发），文字排版使用 `cosmic-text`（系统字体优先 + 可注册兜底字体以保障 CI 无头测试稳定）。
3. **Terminal 后端架构**：新建 `crates/render/ironside-render-terminal`，底层实现纯内存二维 **CellBuffer**（配合 `unicode-width` 精确处理中日韩宽字符与越界截断，按 `ADR-005` 支持 16 / 256 / TrueColor），再由轻量 `crossterm` 终端宿主在 macOS / Linux / Windows 驱动真实 TTY 输入与输出。

## Considered Options

- **继续锁定 `wgpu 22` + `winit 0.29`**：避免升级改动。放弃原因：源码已因 `Surface<'static>` 生命周期问题停滞注释，且旧事件循环与移动端/新桌面模型不兼容。
- **封装 `ratatui` 作为 Terminal Renderer**：快速获得终端控件与渲染能力。放弃原因：`ratatui` 自带 Widget 与布局模型，与 Ironside 自有的 **Widget Tree** / **Layout Tree** / **RenderScene** 概念重叠，且离线单测与自定义降级契约不如自研 **CellBuffer** 直接清晰。

## Consequences

- `ironside-render-gpu` 可以在无图形界面的 CI runner 上通过离屏纹理执行真实着色器与像素级回归测试。
- `ironside-render-terminal` 的核心渲染器零 TTY 依赖，可 100% 在单元测试中断言任意坐标的字符、宽字符占位与颜色码。
