# 12: 同步全仓单源文档、术语表与实证能力矩阵晋升收口

**What to build:** 完成本次纯原生六端边界与生产加固的全仓单一真相源收口：同步更新领域术语表（增补 **Native Atom**、修订 **Platform Host**）、根目录能力矩阵（严格按真实编译与模拟器/真机端到端验收结果晋升对应平台状态档位）、仓库架构规则、中英文 README 及官网文档口径，并通过全套元数据一致性、分层依赖与双零残留（零 Debug、零 Web DOM）终验收门禁。

**Blocked by:** 01 (`01-wasm-debug-host-isolation-and-zero-web-dom-gate`), 04 (`04-native-view-island-custom-view-and-delegate-events`), 06 (`06-ci-native-metal-dx12-gpu-tests-and-golden-baselines`), 07 (`07-core-i18n-cldr-six-category-plurals`), 09 (`09-ios-120hz-metal-host-xcframework-and-simulator-device-e2e`), 10 (`10-android-ndk-gradle-build-and-emulator-e2e`), 11 (`11-six-native-platforms-distributable-packaging-pipeline`)

**Status:** resolved

- [x] `GLOSSARY.md` 正式增补 **Native Atom** 词条并修订 **Platform Host** 定义，彻底移除将 Web 浏览器作为生产渲染宿主的表述，同时将 ADR-0024 至 ADR-0027 状态更新为已实施/已批准口径
- [x] `FEATURE_MATRIX.md` 严格依据真实 CI 门禁与模拟器/真机端到端运行证据更新六大原生平台、桌面 OS 服务、双向 **IME**、CLDR 国际化与打包分发状态（仅真实通过验收的平台晋升为 `Verified`，未跑通真机的 HarmonyOS 维持诚实标注，Web 浏览器端明确标为生产不支持）
- [x] 仓库架构规则、中英文 README 与官网双语文档（含双语对称性单元测试）全面同步至纯原生六端口径，消除一切过时或矛盾的浏览器生产支持描述
- [x] 全工作区通过 `fmt`、三目标（macOS / Linux / Windows）与无头 WASI `clippy`、测试套件、单文件 ≤ 500 行检查、第 4 层零横向依赖检查、默认构建零 `ironside-debug` 与零 Web DOM 残留终验收门禁
