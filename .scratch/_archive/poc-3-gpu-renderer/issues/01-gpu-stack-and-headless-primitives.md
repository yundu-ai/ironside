# 01: 图形栈升级与无头 GPU 矩形/边框/圆角/裁剪离屏闭环

**What to build:** 升级桌面图形栈至现代 `wgpu` 与 `winit 0.30`，建立 **GPU Renderer** 的离屏渲染核心，使带背景色、抗锯齿圆角、边框与溢出裁剪的 **RenderScene** 能在无实体显示器的环境下完整渲染到 RGBA 离屏画布并通过像素回读自动验证。

**Blocked by:** POC-2 `04: 共享 SceneBuilder（WidgetTree + ComputedGeometry → RenderScene）`

**Status:** done

- [x] 桌面图形栈升级至支持共享窗口句柄持有静态 **Surface** 的现代 `wgpu`（`24+`）与 `winit 0.30`
- [x] **GPU Renderer** 实现矩形绘制管线（支持纯色背景填充、描边边框与抗锯齿圆角），暂未实现的图片与矢量路径指令被安全跳过不崩溃
- [x] **GPU Renderer** 正确消费 **RenderScene** 的裁剪栈，按当前有效裁剪区交集设置 GPU scissor 矩形
- [x] 提供与窗口 **Surface** 解耦的无头离屏纹理渲染入口，支持将指定逻辑尺寸的 **RenderScene** 渲染并回读为 RGBA 像素数据
- [x] 无头离屏集成测试覆盖：纯色矩形填充色断言、圆角与边框区域像素断言、溢出裁剪区内外像素隔离断言

## Comments

- 已升级至 `wgpu 24.0.5` + `winit 0.30.13`（均满足 Rust 1.85 MSRV），实跑通过 Metal 无头离屏 SDF 圆角矩形/边框/裁剪像素测试。
