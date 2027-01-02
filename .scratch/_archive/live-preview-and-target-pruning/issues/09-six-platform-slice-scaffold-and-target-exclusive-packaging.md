# 09: `is new --template six-platform` 标准 `Platform Slice` 脚手架与 `is package` 目标独占打包

**What to build:** 让使用 Ironside 创建多端业务项目的开发者从第一天起就开箱拥有「单端打包绝不编入其他平台代码、依赖、原生壳或资源」的官方标准工程形态——通过 `is new --template six-platform` 生成带清晰 **Platform Slice** 分层的工程，在运行 `is package --target <target>` 时严格仅编译该单一目标架构并仅打包对应平台底座与专属资源。

**Blocked by:** 06: 门面层按能力全量 Feature 化、移动端极简构建与 `xtask audit` 六端零串台硬门禁

**Status:** ready-for-agent

- [ ] 升级 `is new --template six-platform` 生成官方标准单包 **Platform Slice** 工程：独立共享业务核心目录（零平台 SDK 依赖）、按目标操作系统条件编译隔离的平台切片模块、按目标条件声明的三方依赖配置，以及清晰示范编译期原生 SDK 隔离与运行期 `TargetPlatform` 布局差异的示例与多包 Workspace 演进指引
- [ ] 新生成的 `six-platform` 工程能够直接与 `is dev --qr` 协作预览，且在单平台构建时零跨平台依赖泄漏
- [ ] 强化 `is package --target <target>`（覆盖 macOS / Linux / Windows / iOS / Android / HarmonyOS），确保打包单一目标时仅编译对应 Rust target triple、仅收集该目标对应的原生壳工程与该目标声明的专属资源，并在打包输出阶段接入六端零串台与零预览残留审计
- [ ] 通过脚手架生成编译集成测试、六端 `is package --dry-run` 审计测试、全工作区 Clippy 零警告与单文件 `<= 500` 行检查
