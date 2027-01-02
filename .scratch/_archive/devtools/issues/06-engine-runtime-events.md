# 06: engine runtime 事件与 DesktopHost 接线

**What to build:** engine 的组件挂载、差分重建、焦点管理与事件冒泡这几个环节都产出结构化 Debug Event。DesktopHost 开箱即可输出这些事件，不需要额外接线。

**Blocked by:** 03

**Status:** done

- [ ] 组件挂载、差分重建过程产出带有节点标识的 Debug Event
- [ ] 焦点变化和事件冒泡过程产出 Debug Event
- [ ] 在 DesktopHost 上设置 `IRONSIDE_DEBUG=1` 跑一个示例应用，能看到上述事件
- [ ] 不开启 debug feature 时，engine 行为和产物不受影响
