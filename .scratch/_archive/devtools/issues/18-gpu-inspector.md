# 18: GPU Inspector

**What to build:** 把 Elements、Performance/Signals、Actions/时间旅行这几块面板移植到 GPU 渲染后端上，提供一个 GPU 版的 Inspector 界面，而不仅限于 TUI 版。

**Blocked by:** 14, 16, 17

**Status:** done

- [ ] GPU 版 Inspector 复用 TUI 版已验证的协议与数据模型
- [ ] Elements、Performance、Signals、Actions 面板在 GPU 版上均可用
- [ ] GPU 版与 TUI 版可以附着同一个目标应用，表现一致
- [ ] GPU 版时间旅行回放与 TUI 版行为一致
