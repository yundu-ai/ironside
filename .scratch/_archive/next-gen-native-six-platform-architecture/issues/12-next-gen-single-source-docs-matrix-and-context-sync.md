# 12: 下一代六端架构全仓单源文档、术语表、能力矩阵晋升与 `CONTEXT.md` 终验收收口

**What to build:** 完成 ADR-0028 至 ADR-0031 全部落地成果的单一真相源收口：同步更新领域术语表、实证能力矩阵、架构决策状态、仓库工程规则、中英文 README、官网双语文档及 `CONTEXT.md` 会话成果沉淀，并通过全平台（macOS / Linux / Windows / iOS / Android / 无头 WASI）全量质量与双零残留终验收门禁。

**Blocked by:** 02 (`02-persistent-gpu-pipeline-cache`), 03 (`03-dirty-region-diff-and-cpu-software-renderer`), 05 (`05-zero-copy-external-texture-and-yuv-shaders`), 08 (`08-migrate-control-plane-to-declarative-abi-bindings`), 09 (`09-desktop-updater-platform-adapters-and-xtask-signing`), 10 (`10-android-multimodule-gradle-ci-and-device-e2e`), 11 (`11-harmonyos-deveco-hap-har-and-device-e2e`)

**Status:** resolved

- [x] `GLOSSARY.md` 增补 **Software Renderer** 等新确立的领域术语，并将 ADR-0028 至 ADR-0031 状态更新为已批准/已实施口径
- [x] `FEATURE_MATRIX.md` 严格依据真实 CI、像素黄金基线与真机/模拟器实测证据更新独立渲染线程、`PipelineCache`、**Software Renderer**、声明式 ABI、零拷贝硬件媒体、桌面自动更新及 Android / HarmonyOS 状态档位（未在真实真机/模拟器实跑通过的平台严禁虚标 `Verified`）
- [x] 同步更新仓库架构规则（含新增第 4 层独立包如有变动时的五层拓扑与分层检查）、中英文 README、官网双语文档（通过前端全量 `typecheck` / `test` / `build` / `oxlint` 门禁）与 `CONTEXT.md` 最新成果沉淀
- [x] 全工作区通过 `fmt`、单文件 ≤ 500 行、零 `module_inception` / `#[path]`、第 4 层零横向依赖、三端桌面 + iOS + 无头 WASI `clippy`、`xtask bindgen --check`、默认构建零 `ironside-debug` 与零 Web DOM/WebView 残留终验收门禁
