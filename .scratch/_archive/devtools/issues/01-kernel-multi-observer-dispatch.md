# 01: kernel 观测器多路分发

**What to build:** kernel 可以同时挂接多个 trace 观测器（例如现有的 otel 观测器和即将接入的 debug 观测器），而不是只能二选一。现有的 otel 可观测性行为保持不变。

**Blocked by:** None (can start immediately)

**Status:** done

- [ ] kernel 的观测槽位支持挂接多个观测器，而不是单一 `Option<Arc<dyn KernelTraceObserver>>`
- [ ] 为同一个 kernel 实例挂接两个观测器的测试，验证二者都能收到相同的事件序列
- [ ] 现有依赖单一 otel 观测器的测试全部保持通过，行为不变
- [ ] dispatch、approval 等现有调用点改为向所有已挂接观测器广播，顺序确定且无重复投递
