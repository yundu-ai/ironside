# 04: 诚实开发态热重载收口（Level 1 资产热载 + Action Log 保活重启）

**What to build:** 让开发者在日常迭代中获得诚实且可靠的反馈回路：修改外部设计令牌、国际化词条或静态资产在 50 ms 内无重启刷新，修改 Rust 代码则通过增量重编加 **Agent Kernel** 的 **Action Log** 与瞬态快照自动保活重启。

**Blocked by:** None (can start immediately)

**Status:** done

关联规格用户故事 9、10、30，遵循 ADR-0034、ADR-0038（按 ADR-0053 修订）与 ADR-0053。

- [x] 移除 CLI 与热重载模块中将全进程重启呈现为自研 `dylib` 亚秒级 Level 2 热补丁的误导性命令路径、状态文案与文档承诺。
- [x] 验证 Level 1 外部主题令牌、国际化词条与图片资源变更在 50 ms 内经响应式 **Signal** 触发无重启视觉刷新。
- [x] 验证 `is dev` 监听到 Rust 源码变更后执行增量重编与状态保活重启，准确恢复重启前的 **Action Log** 业务 **Revision** 以及路由、滚动偏移和输入草稿等轻量瞬态。
- [x] 当开发期间修改 `Action` 参数 Schema 导致历史 **Action Log** 无法重放时，重启流程打印清晰诊断告警并安全冷回退到干净初始状态，同时支持一键冷重置状态。
- [x] Release 构建经 `xtask audit` 验证彻底零开发态热重载代码与依赖残留。

## Comments

- 2026-12-30 已完成实施与复验：撤回自研 Level 2 `dylib` 热补丁并收口为 Level 1 `<= 50ms` 资产/令牌/i18n 热载 + `Action Log` 状态保活重启及 Schema 不兼容冷回退/一键冷重置，通过 `hot_reload_e2e`、`commands::dev` 与 `xtask audit` Release 零残留审计。
