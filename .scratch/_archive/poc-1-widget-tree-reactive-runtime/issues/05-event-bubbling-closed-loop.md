# 05: Event 冒泡并闭合"交互 → 状态 → UI"

**What to build:** Component 在构建时为当前 Widget 注册 Event 处理器。外部（测试，将来是 Platform Host）按 WidgetId 投递指针、键盘或焦点 Event，Event 从目标 Widget 沿祖先链冒泡，处理器可以停止冒泡。处理器可写入 Signal，下一次刷新后 Widget Tree 反映新状态。父 Component 可把回调或 WriteSignal 作为属性传给子 Component，实现子向父通知。

**Blocked by:** 03

**Status:** done

- [x] 构建时可为当前 Widget 注册 Event 处理器；重建后以新注册的为准，旧处理器失效
- [x] 按 WidgetId 投递 Pointer/Keyboard/Focus Event，先调用目标 Widget 的处理器，再依次调用祖先的
- [x] 处理器可停止冒泡，之后的祖先不再收到该 Event
- [x] 向不存在的 WidgetId 投递返回 ironside-types 的 Error，不 panic
- [x] 处理器可写 Signal；刷新后 Widget Tree 反映新状态（例如计数器点击后文本变化）
- [x] 子 Component 通过父 Component 传入的回调或 WriteSignal 通知父 Component
- [x] WindowEvent 不参与冒泡分发
- [x] 以上场景都通过 Runtime seam 的集成测试覆盖

## Comments

- 已完成实现并通过 13 项 Runtime 集成测试（`event_bubbling_closed_loop.rs`），双轴 code-review 问题已全部修复（零分配冒泡分发、`into_event_handlers(self)` 边界保护）。
