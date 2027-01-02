# `.scratch/_archive/` 历史规格与工单归档索引

本目录存放已完成或已被后续 ADR / 规格正式承接的 `.scratch/<feature>/` 历史目录，以保持 `.scratch/` 顶层仅保留当前活跃推进的工作流。

当前活跃目录（位于 `.scratch/` 顶层）：

- `.scratch/ios-daypulse-acceptance/` — iOS 真机 Daypulse 验收（当前最高优先级，细化 `native-release-validation` 工单 08）
- `.scratch/native-release-validation/` — 七端原生版本候选验收主线（ADR-0046 / ADR-0047）
- `.scratch/harmonyos-arkui-node-embedding/` — 鸿蒙 ArkUI 节点嵌入、ohpm 分发与参考组对照（ADR-0048，剩余 04 公开 ohpm 凭据、07 物理机复验与 09 参考组基准）

## 一、已完成历史目录（23 个）

| 目录 | 主题 | 说明 |
| :--- | :--- | :--- |
| `poc-1-widget-tree-reactive-runtime` ~ `poc-6-terminal-renderer` | POC-1 ~ POC-6 原型验证 | 全部完成，演进见 ADR-0009 ~ 0011 |
| `adm-adoption` / `adm-desktop-migration` | 桌面宿主与标准控件体系迁移 | 全部完成 |
| `agent-kernel` | 无头确定性 Agent Kernel 与 Semantic Tree | 全部完成（ADR-0013） |
| `protocol-http-gateway` / `skills-cli-mcp` | HTTP/SSE 网关、Skills、`is` CLI 与 MCP `2026-07-28` | 全部完成（ADR-0014 / ADR-0020） |
| `devtools` | Debug Mode、零残留守卫与 Inspector | 全部完成（ADR-0019） |
| `media-and-vector-providers` / `mobile-agent-kernel-bridge` / `native-island-linux-windows` / `otel-observability` / `persistent-kernel-store` / `platform-a11y-bridge` / `wasm-plugin-runtime` | 核心子系统专项建设 | 全部完成 |
| `cross-platform-production-hardening` / `native-interaction-rich-widgets-and-dev-dx` / `cross-platform-parity-and-ecosystem-excellence` | 跨端生产加固与 18 项生态补齐 | 全部完成（ADR-0021 ~ 0040） |
| `platform-tiering-and-embedder-governance` | Tier 1–3 分级、单一公开入口 `crates/ironside`、宿主治理与 Live Preview 务实收口 | 12 单全部代码落地与验证（ADR-0052 ~ 0054） |

## 二、已被后续规格或 ADR 承接的重叠历史目录（6 个）

| 目录 | 原主题 | 当前承接去向 |
| :--- | :--- | :--- |
| `ios-native-production-pipeline` | 早期 iOS 真机流水线 | 真机验收项由 `.scratch/ios-daypulse-acceptance/` 与 `.scratch/native-release-validation/issues/08-ios-device.md` 统一承接 |
| `native-six-platform-production-gates` | 早期六端生产门禁 | 残留移动/鸿蒙人工项由 `.scratch/native-release-validation/` 统一承接 |
| `next-gen-native-six-platform-architecture` | 早期下一代六端架构 | Android/HarmonyOS 实机项由 `.scratch/native-release-validation/` 与 `.scratch/harmonyos-arkui-node-embedding/` 承接 |
| `unified-native-controls-and-ios-embedder` | 6 类 `.native()` 控件与模块化 iOS 宿主 | 代码已落地；真机签收由 `.scratch/ios-daypulse-acceptance/` 承接 |
| `qr-mobile-live-preview` | 早期 Live Preview 追踪 | 已按 ADR-0053 由 `platform-tiering-and-embedder-governance` 工单 11–12 收口（Fail-Loud + iOS 一期独占） |
| `live-preview-and-target-pruning` | Live Preview + Platform Slice 组合规划 | Platform Slice 与懒加载已全部落地（ADR-0043）；Live Preview 已按 ADR-0053 修订（撤回 `--hotpatch`），残留物理 iPhone USB 复测归口至 iOS 真机验收 |
