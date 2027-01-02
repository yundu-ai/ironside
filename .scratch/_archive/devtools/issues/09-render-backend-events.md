# 09: 渲染后端事件（gpu + terminal）

**What to build:** `ironside-render-gpu` 的帧提交与渲染管线、`ironside-render-terminal` 的文本测量与终端差分输出都产出结构化 Debug Event。

**Blocked by:** 03

**Status:** done

- [ ] GPU 后端的帧提交、渲染管线关键阶段产出 Debug Event
- [ ] terminal 后端的文本测量、终端差分输出产出 Debug Event
- [ ] 两个后端在不开启 debug feature 时，渲染性能和产物不受影响
- [ ] 开启 `IRONSIDE_DEBUG=1` 跑 GPU 和 terminal 两个示例，都能看到对应事件
