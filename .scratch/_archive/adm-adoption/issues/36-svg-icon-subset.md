# 36: SVG 导入：currentColor、线帽线连接、多边形与圆角矩形

**Phase:** 阶段 5：样式、文本、测试与性能（缺口 9–14 与新发现缺口）

**What to build:** 让阶段 0 核对的 63 个 ADM 风格图标全部通过 `Strict` 导入。

**Blocked by:** 06

**Status:** done

- [x] `currentColor`：`VectorPrimitive` 颜色改为可表达「继承」的类型，绘制时取 **Widget** 的 `color`（破坏性变更，随 0.5.0）
- [x] `stroke-linecap`/`stroke-linejoin`
- [x] `polyline`、`polygon`、`ellipse`、`rect` 的 `rx`/`ry`
- [x] 终端降级保持不变
- [x] 离线测试：用虚构的等价图标样本断言导入结果与光栅化
- [x] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments

### 2026-12-17 完成记录
- `crates/core/src/semantic/media.rs` 与 `crates/core/src/scene/scene.rs`：新增 `VectorColor`（`Fixed(Color)` / `Inherit(CurrentColorKeyword::CurrentColor)`，保持旧 RGBA JSON 兼容）、`StrokeLineCap`、`StrokeLineJoin`；扩展 `VectorPrimitive`（`Rect` 增加 `rx`/`ry`，新增 `Ellipse`/`Polyline`/`Polygon`，全图元支持 `stroke_linecap`/`stroke_linejoin`）；`DrawCall::VectorGraphic` 携带 `current_color`。
- `crates/engine/src/vector/{style.rs,svg.rs,validate.rs}`：Strict 模式下支持 `currentColor`、`stroke-linecap`/`stroke-linejoin`、`rect rx/ry`、`ellipse`、`polyline`、`polygon`（拆出 `validate.rs` 保持各文件 ≤ 500 行）。
- `crates/render-gpu/src/vector/{mod.rs,rasterize.rs,shapes.rs}`：缓存键纳入 `current_color`，实现 `currentColor` 解析、圆角矩形/椭圆/折线/多边形光栅化与线帽线连接映射；`TerminalRenderer` 降级行为不变。
- 补充 `strict_imports_current_color_linecap_linejoin_rounded_rect_ellipse_polyline_and_polygon` 与 `headless_gpu_resolves_current_color_and_rasterizes_extended_svg_shapes` 离线测试。
