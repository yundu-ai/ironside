# 05: 120Hz 弹簧物理动画、2D 变换与列表重排/Coverflow 过渡引擎

**What to build:** 在引擎、GPU 渲染与控件层沉淀一等公民的 120Hz 物理动效基础设施，使所有 Ironside 应用都能做出类似 `popday` 般“丝滑不卡顿”的原生交互动效：提供基于质量/刚度/阻尼且支持初始速度注入的确定性临界阻尼弹簧求解器（`SpringPhysics`）；扩展 `RenderScene` 与 **GPU Renderer** 支持按锚点组合的 2D 变换（平移、缩放、旋转）与环形弧线/斜纹图案填充原语；落地按稳定业务 `ItemKey` 驱动的列表自动重排 FLIP 过渡动画（`AnimatedReorder`）、页面横向 Push / 底部 Sheet 弹性转场，以及跟手拖拽缩放倾斜并按速度吸附的透视卡片轮播（`CoverflowCarousel`）与形变分页胶囊指示器。

**Blocked by:** 01: 确定性手势仲裁器与分轴滚动物理（Gesture Arena & Axis Locking）

**Status:** done

- [x] 确定性弹簧求解器支持自定义刚度/阻尼/初始速度，按单调时间戳 `now_ms` 推进并在收敛至静息阈值后立即停止请求重绘（静态零 GPU 空转）
- [x] `RenderScene` 与 **GPU Renderer** 支持按元素中心或自定义锚点的 2D 变换（`translate` / `scale` / `rotate`）以及环形进度弧与斜纹进度条绘制原语，在桌面与 iOS Metal 上像素清晰抗锯齿
- [x] 列表项排名或顺序变化时自动按稳定 `ItemKey` 执行 FLIP 弹簧位移动画，支持中断重目标（动画中途数据再次变化时保留当前速度平滑转向，不跳帧）
- [x] `CoverflowCarousel` 支持跟手水平拖拽实时计算相邻卡片的缩放与倾斜角度，松手后按拖拽速度弹簧吸附至目标卡片，同步驱动分页圆点形变为激活胶囊
- [x] 底部 Sheet 弹性弹出/下拉关闭与页面横向 Push 转场全程接入 120Hz 步调，无头确定性动效时间步进单测与跨平台 Clippy 全量通过
