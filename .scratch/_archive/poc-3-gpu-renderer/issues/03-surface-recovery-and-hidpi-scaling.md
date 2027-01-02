# 03: Surface 生命周期恢复与高分屏倍率缩放

**What to build:** 在 **GPU Renderer** 中落实 `ADR-004` 的 **Surface** 状态机（`Ready / Resizing / Lost / Paused`）与逻辑像素到物理像素的 `scale_factor` 缩放，使高分屏界面清晰锐利、窗口缩放平滑重建、以及画布丢失或最小化恢复后自动全量重绘而不崩溃。

**Blocked by:** `01: 图形栈升级与无头 GPU 矩形/边框/圆角/裁剪离屏闭环`

**Status:** done

- [x] **GPU Renderer** 接收逻辑尺寸与 `scale_factor`，按物理分辨率正确缩放矩形顶点、圆角半径、边框宽度、裁剪区与字形光栅化
- [x] 落实 `Ready`、`Resizing`、`Lost`、`Paused` 状态转换：窗口尺寸或倍率变化时安全重建绘制配置；最小化/暂停时跳过提交不报错
- [x] 检测到 **Surface** 丢失或过期时，按 `ADR-004` 流程释放旧目标、重建绘制目标并触发全量重绘标记
- [x] 自动化测试覆盖：高分屏倍率（如 `1.0` vs `2.0`）离屏物理像素尺寸与内容对齐验证、`Resizing` / `Lost` / `Paused` 状态机恢复验证

## Comments

- 已新增 `SurfaceLifecycle` / `SurfaceState` 与窗口 `new_with_surface` / `render_to_surface` 自动恢复逻辑，通过 2× HiDPI 与状态机测试。
