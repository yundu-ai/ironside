# 10: GPU 持久缓冲池、ROI 降采样毛玻璃与紧包围盒离屏层池

**What to build:** 消除 **GPU Renderer** 的三大高频性能与显存瓶颈：引入按帧游标复用的持久动态增长顶点/实例缓冲池与批次状态去重，停止每批次向驱动新建并销毁 `wgpu::Buffer`；将 `backdrop_blur` 改造为局部 ROI 拷贝 + 1/4（大半径 1/8）降采样 Dual-Kawase 模糊（含不支持源拷贝表面的中间目标回退）；将离屏 `LayerSlot` 改为按紧包围盒尺寸分桶池化并闲置回收，且对多子节点半透明容器默认启用组透明度隔离。

**Blocked by:** 03 (`03-gpu-srgb-msaa-rounded-clip-path-fill`)

**Status:** resolved

- [x] **GPU Renderer** 持有持久动态增长顶点/实例缓冲池（按 `Rect`/`Glyph`/`Image`/合成四边形分类，每帧复位游标复用容量），常规帧编码不再为每次提交创建新 `wgpu::Buffer`；复用编码期临时 `Vec` 容量并在批次循环中去重冗余管线/绑定组/裁剪状态切换
- [x] `backdrop_blur` 仅拷贝并模糊目标元素（含扩散边距）的局部 ROI，采用 1/4（大半径 1/8）降采样 Dual-Kawase 管线并按圆角蒙版合成回主目标；当窗口 **Surface** 不支持 `COPY_SRC` 时自动切入中间渲染目标而非静默跳过
- [x] 离屏 `LayerSlot` 按图层包围盒尺寸分桶池化并支持连续闲置自动回收，不再按全物理视口尺寸无限常驻
- [x] 包含多子节点且 `Style::opacity < 1.0` 的容器自动执行组透明度离屏隔离合成，消除重叠子元素双重半透混合伪影
- [x] 通过无头 RGBA 视觉回归测试与多帧复用压力测试（含 Surface 重建/resize 清理路径）验证正确性与无内存泄漏，单文件 ≤ 500 行且 `clippy` 零告警
