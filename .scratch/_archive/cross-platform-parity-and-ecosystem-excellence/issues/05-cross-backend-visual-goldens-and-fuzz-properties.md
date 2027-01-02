# 05: 跨后端视觉像素黄金回归矩阵与随机属性模糊测试

**What to build:** 构建覆盖 **GPU Renderer**（Metal / DX12 / Vulkan / Mesa lavapipe）、**Software Renderer** 与 **Terminal Renderer** 的跨后端视觉黄金回归体系，对核心标准控件在亮暗主题、不同 DPI、LTR/RTL、中文与彩色 Emoji 下的视觉渲染自动把关，失败时产出直观看差异三联热力图；同时为布局差分、文本编辑与 **IME**、手势与虚拟滚动以及并发 **Agent Kernel** 建立确定性种子属性模糊测试套件，主动拦截崩溃、NaN 坐标与状态分裂。

**Blocked by:** 02: 双通道彩色 Emoji 字形图集与低 DPI 子像素定位渲染, 04: 语义优先无头 UI 端到端测试工具箱（`TestHarness`）与轨迹录播

**Status:** resolved

- [x] 落地跨后端黄金视觉对比器：确定性 **Software Renderer** 与 **Terminal Renderer** 严格零差异比对；跨 GPU 驱动结合感知色差 ΔE、差异像素占比与 SSIM 校验，失败时在临时目录自动输出期望图、实测图与差异热力图，并支持显式环境变量刷新基线
- [x] 仅在测试资产中固化专用开源字体消除宿主机字体漂移，为标准控件建立覆盖亮/暗主题、`1×`/`2×` DPI、`LTR`/`RTL`、中文与彩色 Emoji 及聚焦/禁用态的黄金基线矩阵
- [x] 建立四大高危领域的固定种子可复现属性模糊测试：深层随机增删与极端尺寸布局差分、随机 UTF-8/Emoji ZWJ/RTL/撤销重做与 **IME** 乱序序列、随机多指手势与变高虚拟列表插入、随机并发 **Action**/**EditLease**/**Approval** 交错执行
- [x] 接入 CI 执行视觉回归与属性测试，验证全套测试稳定零误报且能准确拦截人为注入的色彩、缺字或布局回归

## Verification

- 2026-12-27: `cargo test -p ironside-testing --locked`（13/13，含 `visual_goldens` 3/3、`property_fuzz` 4/4、`perf_budgets` 4/4、`harness_e2e` 2/2）与 `cargo clippy -p ironside-testing --all-targets --locked -- -D warnings` 零警告通过；已验证测试专用开源字体 `Tuffy.ttf`、`verify_or_update_golden` 基线刷新、聚焦/禁用态、三联差异热力图及 4 领域固定种子属性模糊测试。
