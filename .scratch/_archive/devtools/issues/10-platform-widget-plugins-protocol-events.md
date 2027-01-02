# 10: platform、widget、plugins、protocol 事件

**What to build:** `ironside-platform` 的窗口事件、`ironside-widget` 的控件生命周期、`ironside-plugins` 的插件生命周期、`ironside-protocol` 的协议请求处理都产出结构化 Debug Event。

**Blocked by:** 03

**Status:** done

- [ ] platform 的窗口创建、resize、关闭等事件产出 Debug Event
- [ ] widget 标准控件的关键生命周期阶段产出 Debug Event
- [ ] plugins 的加载、调用、卸载产出 Debug Event
- [ ] protocol 的请求接收与响应产出 Debug Event（遵循现有脱敏规则，不泄露敏感字段）
- [ ] 四个 crate 均在不开启 debug feature 时行为不受影响
