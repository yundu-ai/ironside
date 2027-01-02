# 02: 8 大标准语义节点族、无障碍投影与 JSON Schema Draft 2020-12 契约闭环

**What to build:** 为 **Semantic Tree** 补齐对标 WAI-ARIA 1.2/1.3 与 WHATWG HTML Elements 分类的 8 大一等标准语义节点族（含音视频与 **MediaTrack**、**VectorGraphic**、`NativeIsland` 与带 Schema 的 `Custom` 节点），将既有孤立无障碍模型收敛为从 **Semantic Tree** 派生的投影视图，并落地基于标准校验器的 JSON Schema Draft 2020-12 契约导出与实例回归闭环。

**Blocked by:** `01: 11 包 Workspace 拓扑与最小无头 Agent Kernel 垂直贯通`

**Status:** done

- [x] 在 `ironside-core` 实现 8 大标准语义节点族的确定性可序列化模型：文档与地标、文本与内联语义、结构化数据（列表/表格/树/网格）、表单与交互控件、浮层导航与实时通知、音视频与遵循 W3C WebVTT 语义的 **MediaTrack**（含播放状态机与标准控制动作定义）、带标题与描述元数据的 **VectorGraphic** 与 `Canvas`，以及 `NativeIsland` 和带模式声明的 `Custom` 节点
- [x] 在核心协议中定义媒体与图形能力矩阵及确定性降级语义：无解码渲染 Provider 时，音视频与 **MediaTrack** 在无头与终端侧可输出结构化播放状态与时间戳轨道摘要
- [x] 将既有孤立无障碍数据结构收敛为从 **Semantic Tree** 确定性派生的无障碍投影视图，保证无障碍角色、标签、值、状态与 AI Agent 观测到的语义完全一致
- [x] 通过可选 `schema` 特性在 `ironside-core` 以单一真源导出全部核心外部契约（**Semantic Tree** 节点、`Action` 入参/出参、`Custom` 节点扩展与 **Plugin Manifest**）的 JSON Schema Draft 2020-12 文档
- [x] 在 `ironside-protocol` 接入标准 JSON Schema Draft 2020-12 校验器，拒绝手写局部校验器，并对所有导出 Schema 自动执行 meta-schema 合法性校验
- [x] 契约回归测试覆盖全部 8 大语义族、**MediaTrack**、**VectorGraphic**、`Custom` 扩展、`Action` DTO 与 **Plugin Manifest** 的合法实例、缺失必填字段、错误类型、空值及未知字段边界用例
- [x] 全量 Workspace 质量门禁与单文件 ≤ 500 行约束全部通过

## Comments

- 已完成全部实现、双轴 Code Review（Standards + Spec）修复及全量门禁验证（208 tests passed，三目标平台 clippy `-D warnings` 0 警告，workspace publish dry-run 通过）。
