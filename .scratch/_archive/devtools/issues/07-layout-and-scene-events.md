# 07: layout 与 scene 事件

**What to build:** engine 的 Taffy 样式映射与增量同步、Hit Test、SceneBuilder 这几个环节都产出结构化 Debug Event，方便定位布局和场景构建问题。

**Blocked by:** 03

**Status:** done

- [ ] Taffy 样式映射与增量同步过程产出 Debug Event，包含受影响的节点
- [ ] Hit Test 命中与未命中都产出 Debug Event
- [ ] SceneBuilder 构建过程产出 Debug Event
- [ ] 开启 `IRONSIDE_DEBUG=1` 可以观察到一次布局变更触发的完整事件链
