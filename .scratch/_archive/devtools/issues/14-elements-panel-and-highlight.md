# 14: Elements 面板与高亮

**What to build:** Inspector 新增 Elements 面板，可以浏览目标应用当前的 Semantic Tree 和各节点属性；选中一个节点后，该节点会在目标应用里被高亮显示。

**Blocked by:** 13

**Status:** done

- [ ] Elements 面板展示目标应用当前 Semantic Tree 的层级结构
- [ ] 选中树中的节点可以查看其属性（样式、语义角色等）
- [ ] 在 Elements 面板选中节点后，目标应用里对应的节点被高亮（通过 `debug/highlight`，不进入 Action 管线）
- [ ] 目标应用的 Semantic Tree 发生变化时，Elements 面板能反映最新结构
