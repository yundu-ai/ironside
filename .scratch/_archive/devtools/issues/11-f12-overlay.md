# 11: F12 叠层

**What to build:** 宿主应用里按 F12 可以打开/关闭一个调试叠层面板，展示当前应用正在产出的 Debug Event，叠层通过 ADR-0017 定义的 overlay stack 绘制。

**Blocked by:** 06

**Status:** done

- [ ] 在 DesktopHost 的示例应用上按 F12 打开调试叠层，再按一次关闭
- [ ] 叠层展示最近的 Debug Event 流（至少包含 engine runtime 事件）
- [ ] 叠层通过 overlay stack 绘制，不干扰应用本身的 Hit Test 与渲染
- [ ] 不开启 debug feature 时，F12 不产生任何叠层或额外开销
