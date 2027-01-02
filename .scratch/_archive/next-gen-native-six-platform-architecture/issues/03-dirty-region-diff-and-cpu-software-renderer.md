# 03: 帧间 `RenderScene` 局部脏区差分与纯 CPU `SoftwareRenderer` 自动降级（ADR-0029）

**What to build:** 让 Ironside 在无 GPU 虚拟机、远程桌面、容器环境、老旧核显或遭遇不可恢复 `DeviceLost` 时依然能高保真出图并保持低功耗：落地帧间 **RenderScene** 绘制指令包围盒局部脏区差分算法，交付严格遵守五层零横向依赖的纯 Rust `tiny-skia` 生产级 **Software Renderer**，并接入桌面与无头宿主的自动回退协商机制。

**Blocked by:** None (can start immediately)

**Status:** resolved

- [x] 帧间 **RenderScene** 差分算法通过比对连续两帧绘制指令的几何包围盒与内容指纹，产出合并后的有限脏矩形集合（默认上限 8 个，超限自动退化为全屏脏区）
- [x] 新增严格遵守五层单向依赖与第 4 层零横向依赖的纯 Rust **Software Renderer**（不向 `ironside-core` 泄漏后端类型），完整支持线性 sRGB、矩形、独立四角圆角、实线/虚线/双线边框、线性/径向渐变、投影、离屏组透明度层、嵌套圆角裁剪、RGBA8 位图、矢量路径填充、抗锯齿文本与毛玻璃能力降级
- [x] **Software Renderer** 支持按脏矩形集合局部清除并仅重栅化相交图元，验证局部光标闪烁或单行刷新场景下脏区重绘与全屏重绘像素逐字节一致
- [x] 宿主在 **GPU Renderer** 初始化无适配器或运行期连续遭遇不可恢复 `DeviceLost` 时自动降级至 **Software Renderer** 并上报结构化事件，彻底杜绝无 GPU 环境黑屏白屏
- [x] 建立覆盖 **GPU Renderer** 与 **Software Renderer** 的跨后端像素黄金基线测试并全绿，满足单文件 ≤ 500 行与全平台交叉 `clippy` 门禁
