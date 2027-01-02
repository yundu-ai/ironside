# 05: `GPU Renderer` 零拷贝 `ExternalTextureHandle` 与 `NV12`/`P010` YUV 片元着色器管线（ADR-0031）

**What to build:** 打通六大原生平台高清/4K 硬件解码视频帧直通 **GPU Renderer** 的零拷贝合成能力，让视频作为 **RenderScene** 一等公民与圆角裁剪、阴影、组透明度及浮层弹窗无缝混合，同时在不支持零拷贝的驱动或 **Software Renderer** 上安全自动降级至 RGBA8 上传，并完整保留 **MediaTrack** 离线与终端语义真相源。

**Blocked by:** None (can start immediately)

**Status:** resolved

- [x] 在 **GPU Renderer** 新增受控的外部硬件纹理导入抽象（`ExternalTextureHandle`）与平台引用计数释放守卫（绑定 GPU 提交完成回调精确释放一次，杜绝竞态花屏与内存泄漏），公共 API 严禁泄漏底层图形后端或平台原生指针类型
- [x] 按六大原生平台契约封装零拷贝外部硬件纹理导入边界（macOS/iOS `IOSurface`、Windows DXGI Shared Handle、Linux `DMA-BUF`、Android `AHardwareBuffer`、HarmonyOS `OH_NativeBuffer`），且保持核心 crate 零 FFmpeg/GStreamer 重媒体依赖
- [x] 着色器管线新增双平面 `NV12`（8-bit 4:2:0）与 `P010`（10-bit HDR）片元采样管线，支持 BT.709 / BT.2020 色彩矩阵直转线性 sRGB，并完整参与统一圆角裁剪、变换与离屏组透明度合成
- [x] 在不支持零拷贝的驱动、无头环境或 **Software Renderer** 上自动无缝回退至标准 RGBA8 帧上传，且无头与 **Terminal Renderer** 继续保持 **MediaTrack** 字幕与章节语义一致
- [x] 通过无头 `NV12`/`P010` 像素转换精度、圆角裁剪合成、释放守卫精确触发一次及回退契约的集成测试，满足全平台交叉 `clippy` 与单文件 ≤ 500 行门禁
