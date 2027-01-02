# 18: 官方组件陈列馆 `ironside-gallery`、三档 1.0 SemVer 契约与全套跨端门禁终验

**What to build:** 交付可实时切换亮暗主题、RTL 方向、动态字号、高对比度与四档视口并联动检视 **Semantic Tree** 与 WCAG 2.2 AA 审计状态的官方交互式组件陈列馆（同步作为视觉黄金回归统一渲染源），完成可发布核心包的公共导出审计与三档 1.0 SemVer 稳定度契约，并执行 ADR-0035 至 ADR-0040 的全套跨端质量与零残留终验，将实证结果准确沉淀至能力矩阵与项目全局上下文。

**Blocked by:** 05, 06, 09, 10, 13, 15, 17

**Status:** resolved

- [x] 官方交互式组件陈列馆收录全部标准控件与重交互组件，支持运行期实时切换亮/暗主题、LTR/RTL、`0.8×–2.0×` 动态字号、高对比度、减弱动效与视口模拟，并内置实时 **Semantic Tree** 与 WCAG 2.2 AA 审计面板
- [x] 陈列馆核心页面全量纳入跨后端视觉黄金矩阵与无头端到端冒烟测试，验证零崩溃、零 WCAG 违规且像素受基线守卫
- [x] 完成可发布核心包的公共 API 导出审计与三档 1.0 SemVer 稳定度分级标注（Tier 1 首批冲刺 1.0 / Tier 2 收敛冻结 / Tier 3 演进实验层），公开清晰的兼容性与弃用政策（`docs/STABILITY.md`）
- [x] 全套提交前门禁全绿：格式校验、全工作区与 Linux/Windows/WASM 交叉 Clippy 零警告、全仓源文件 `<= 500` 行与零非法模块结构、全量测试/视觉黄金/属性模糊/WCAG/六项性能与体积预算，以及发布审计零 Web DOM / 零 WebView / 零 Debug / 零热重载残留
- [x] 核实全仓彻底无等宽估算与 16ms 步进硬编码，按实证证据如实更新 `FEATURE_MATRIX.md` 与 `CONTEXT.md`，确保文档与代码 100% 一致

## Verification

- 2026-12-27: `crates/ui/tests/gallery_goldens_and_wcag.rs`（默认与 `--features debug` 零 WCAG 违规）与 `cargo run -p ironside-ui --example ironside-gallery --locked -- --headless-smoke --json` 连续两次运行哈希逐字节一致；`docs/STABILITY.md` 公开三档 1.0 SemVer 稳定度与弃用政策；`FEATURE_MATRIX.md` 与 `CONTEXT.md` 已同步全量实证证据。
