# 08: kernel 事件

**What to build:** kernel 的 Action 管线、Revision 推进、EditLease、Approval 状态机都通过多路观测器机制产出结构化 Debug Event，且不影响现有 otel 行为。

**Blocked by:** 01, 03

**Status:** done

- [ ] Action 提交、校验、应用的每个阶段都产出 Debug Event
- [ ] Revision 推进产出 Debug Event，包含前后 Revision 编号
- [ ] EditLease 获取、释放、冲突都产出 Debug Event
- [ ] Approval 状态机的状态迁移产出 Debug Event
- [ ] 同时挂接 otel 观测器和 debug 观测器的测试，验证两者都收到同样的 kernel 事件，互不干扰
