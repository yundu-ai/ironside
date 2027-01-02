# 06: 公开 Agent Skills（`ironside` / `ironside-cli` / `ironside-protocol`）与清单契约测试

**What to build:** 在仓库根目录交付 3 个符合 Agent Skills 开放规范（`agentskills.io/specification`）的公开技能，使外部开发者与 AI Agent 可直接安装并按渐进披露高效使用 Ironside 框架、`is` CLI 与 MCP `2026-07-28` 协议调试能力，同时用自动化契约测试持续守卫全部技能目录与元数据质量。

**Blocked by:** 05 (`05-cli-mcp-server`)

**Status:** resolved

- [x] 交付主技能 `ironside`（正文 ≤ 500 行 + 渐进披露参考资料：五层架构与依赖红线、8 大标准语义族、全量质量门禁）
- [x] 交付 CLI 伴生技能 `ironside-cli`，严格按推荐工作流顺序编写（`command -v is` 检查 → `is --json doctor` → `is apps list` → 安全只读路径 → 受控写路径 → `is rpc` 逃生舱 → 禁做红线 → 3 个可复制示例），且命令与已落地实现完全一致
- [x] 交付协议与调试专项技能 `ironside-protocol`（正文 ≤ 500 行 + 参考资料：MCP `2026-07-28` 无状态协议与 `server/discover`、JSON Schema Draft 2020-12 与 Debug Mode/Time-Travel 调试）
- [x] 所有技能的 YAML frontmatter 严格满足规范：`name` 与目录名一致（≤ 64 字符、小写字母/数字/连字符）、`description` 非空且含清晰触发上下文（≤ 1024 字符）、`license: Apache-2.0`、`compatibility` 与 `metadata` 完整
- [x] 新增自动化清单契约测试，解析全部公开技能校验 frontmatter 合规性、正文行数上限与内部相对引用文件存在性，纳入 `cargo test --workspace`
