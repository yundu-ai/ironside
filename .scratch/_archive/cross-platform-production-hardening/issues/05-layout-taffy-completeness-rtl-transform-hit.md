# 05: Taffy 布局补齐（边框占位、独立溢出、`margin: auto`、Grid、RTL 与变换命中）

**What to build:** 补齐 **Layout Engine** 与 **Style** 在真实桌面/移动界面中的关键布局能力：将边框宽度真实映射进 Taffy 盒模型占位避免边框盖住内容；支持独立 `overflow-x`/`overflow-y`、`margin: auto`、百分比内外边距/最小最大尺寸、Grid `minmax`/`auto-fit`/`auto-fill` 轨道与 `RowReverse`/`ColumnReverse`、`SpaceEvenly`/`Baseline`；打通 `Direction::Rtl` 布局方向映射；让 **Hit Test** 感知 2D 变换逆矩阵。

**Blocked by:** None (can start immediately)

**Status:** resolved

- [x] **Style** 与 Taffy 映射正确将边框宽度写入 `taffy::Style::border`，验证带边框容器的子节点坐标向内缩进而不被边框遮挡
- [x] 支持独立 `overflow_x`/`overflow_y`（兼容既有 `overflow` 简写），并在子树包围盒剪枝中正确涵盖 `Scroll`/`Auto`
- [x] 支持 `margin: auto` 居中对齐、扩展 Flex 方向与对齐选项（`RowReverse`/`ColumnReverse`/`SpaceEvenly`/`Baseline`）以及 Grid `minmax`/`auto-fit`/`auto-fill` 轨道
- [x] **Style** 暴露 `direction`（LTR/RTL）并接入 Taffy 与水平布局镜像，与 `LocaleId::is_rtl()` 形成完整接线
- [x] **Hit Test** 对带有平移/缩放/旋转 2D 变换的节点执行逆矩阵变换后再判定命中
- [x] 通过布局几何与命中测试集成用例验证全部新布局特性，且满足单文件 ≤ 500 行与 `fmt`/`clippy` 门禁
