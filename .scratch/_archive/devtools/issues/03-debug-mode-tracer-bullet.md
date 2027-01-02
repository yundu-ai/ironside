# 03: Debug Mode tracer bullet

**What to build:** 从零到一跑通 Debug Mode 的最小闭环：新增零依赖的 `ironside-debug` crate（Debug Event、环形缓冲、`IRONSIDE_DEBUG` 过滤、埋点宏）与新增的 `ironside-devtools` 库骨架和装配入口，reactivity 的 Signal 写入会产出 Debug Event 并被终端 Sink 打印。同时把 workspace 成员、xtask 发布集合与架构规则拓扑都同步到新增的两个 crate。

**Blocked by:** None (can start immediately)

**Status:** done

- [ ] 新增 `ironside-debug`：Debug Event 类型、线程本地环形缓冲（64K 条，写满丢弃最旧条目并计数）、`IRONSIDE_DEBUG` 环境变量过滤、埋点宏
- [ ] 埋点宏仅在 `feature = "debug"` 且 `debug_assertions` 同时成立时展开为真实调用，否则展开为空且不求值参数
- [ ] reactivity 新增对 `ironside-debug` 的可选依赖，Signal 写入时产出 Debug Event；不开启 `debug` feature 时 reactivity 保持零依赖（可编译验证）
- [ ] 新增 `ironside-devtools` 库骨架：提供装配入口，可以接收并消费 Debug Event
- [ ] 新增终端 Debug Sink：把 Debug Event 格式化打印到终端，人类可读
- [ ] `IRONSIDE_DEBUG=1` 跑一个现有示例，能在终端看到 Signal 相关的 Debug Event 日志
- [ ] Cargo workspace 成员、xtask 发布集合清单、`.agents/rules/ironside-architecture.md` 的分层拓扑都已更新到新增的两个 crate
