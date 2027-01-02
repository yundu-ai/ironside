# 08: `is dev` 监听增量重编与基于 `Action Log` 的无脚本状态保活重载

**What to build:** 交付 `is dev --target <desktop|ios>` 高频开发闭环：监听 Rust 源码与原生宿主文件变更并防抖触发最小增量重编与重启；借助 **Agent Kernel** 的确定性 **Action Log** 与快照能力，在重启前自动导出当前内核快照与关键视图状态（当前页面路由、列表滚动偏移、未提交表单草稿），新进程拉起后自动恢复现场并暴露本地 Debug Mode 端点供 `is attach` / MCP 实时联调；同时在 `is package` 与 `--release` 构建中编译期彻底剥离开发重载钩子。

**Blocked by:** 07: 一体化 `is doctor` 与 `is run`（桌面 + iOS 真机一键编签拉起与日志流）

**Status:** done

- [x] `is dev --target <desktop|ios>` 监听工作区与 iOS 宿主变更，支持防抖合并与最小增量重编重启，并实时输出日志流
- [x] 开发态重启前自动持久化 **Agent Kernel** 快照与关键视图状态，新进程启动后自动恢复页面路由、列表位置与输入草稿，零 JS/Lua/Web 热更新运行时引入
- [x] `is dev` 自动启用本地 Debug Mode 端点，开发者可直接通过 `is attach` 或 MCP 实时检查 **Semantic Tree**、帧耗时与只读截帧
- [x] `is package` 与 `--release` 构建经 `ironside-xtask` 发布审计确认彻底零开发重载钩子、零 Debug 残留、零 Web DOM 与零 WebView 依赖
- [x] 状态保活快照往返恢复单测与发布零残留守卫测试全量通过
