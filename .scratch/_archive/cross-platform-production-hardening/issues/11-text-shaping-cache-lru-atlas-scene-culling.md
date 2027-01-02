# 11: 文本排版 LRU 缓存、Skyline/LRU 字形图集与 **SceneBuilder** 视口剔除

**What to build:** 消除文本渲染与场景构建在长文本、CJK 与大列表页面下的 CPU 瓶颈及字形失真：为 **GPU Renderer** 文本子系统增加有界 LRU 排版缓存与 Skyline/LRU 多页字形图集驱逐，补齐逗号分隔字体回退链、9 档字重、`letter_spacing` 与按行宽计算的多行对齐；在 **SceneBuilder** 启用基于 `SubtreeBounds` 的滚动视口剔除并将省略号截断与富文本折行从逐字符测宽升级为二分搜索。

**Blocked by:** 03 (`03-gpu-srgb-msaa-rounded-clip-path-fill`)

**Status:** resolved

- [x] **GPU Renderer** 文本子系统维护按 `(text, style_fingerprint, wrap_width, font_generation)` 索引的有界 LRU 排版结果缓存，静止文本连续帧命中缓存不再重建排版缓冲
- [x] `GlyphAtlas` 以 Skyline/LRU 策略替代超 4 页直接全清抖动，并在动态字体注册同步时正确复位页面打包游标
- [x] 补齐逗号分隔字体回退链解析、9 档 `FontWeight` 精确映射、`letter_spacing` 应用以及按实际折行宽度计算的多行 `Center`/`Right` 对齐偏移
- [x] **SceneBuilder** 在遍历滚动容器时结合子树包围盒剔除视口外不可见子节点，并将省略号截断与富文本折行改为二分搜索消除 $O(N^2)$ 测宽
- [x] 通过高密度 CJK/多字号无头渲染测试、缓存命中验证与大滚动列表视口剔除测试，满足单文件 ≤ 500 行与 `clippy` 门禁
