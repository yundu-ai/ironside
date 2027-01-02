# 03: GPU 线性 sRGB 管线、窗口 MSAA、全着色器圆角裁剪与路径填充

**What to build:** 修复 **GPU Renderer** 的核心视觉正确性与标准合规缺口：窗口与离屏渲染统一采用 sRGB 线性光混合空间；开放窗口级可选 MSAA 采样配置；字形与图片着色器全部支持圆角裁剪，裁剪栈在嵌套 `PushClip` 时保留多层圆角边界交集并消费独立四角圆角元数据；为 `DrawCall::Path` 增加可选填充样式并解除矢量缓存键对窗口尺寸的强绑定。

**Blocked by:** None (can start immediately)

**Status:** resolved

- [x] 窗口与离屏 **Surface** 优先选择 sRGB 格式并在颜色上传/着色器端统一线性解码，消除非线性混合暗边与二次 gamma 失真
- [x] 窗口模式 **GPU Renderer** 开放可选 MSAA 采样配置（如 1×/4× 与设备能力协商），不再写死禁用 MSAA
- [x] 字形着色器与图片着色器接入圆角裁剪蒙版，圆角 `overflow: clip` 容器内的文字与图片不再从圆角溢出
- [x] 嵌套 `PushClip` 保留外层与内层圆角裁剪交集，并正确消费四角独立圆角元数据
- [x] `DrawCall::Path` 支持可选填充色，路径光栅化同时支持填充与描边，且路径缓存键解耦窗口尺寸避免调整窗口大小时全量失效
- [x] 通过无头 `GpuRenderer::render_to_rgba` 像素测试验证上述全部视觉契约，且满足单文件 ≤ 500 行与 `fmt`/`clippy` 门禁
