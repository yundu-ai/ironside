# 03: 生产级多行文本编辑内核（字素簇、BiDi、预编辑隔离与撤销栈）

**What to build:** 交付无渲染依赖的独立文本编辑内核 `TextEditorModel` 并接入标准 `TextInput` / `TextArea` 控件：采用分段/Rope 文本缓冲避免长文频繁重分配；光标导航、退格、前删与选区全部按 Unicode UAX #29 扩展字素簇原子操作（复合 Emoji 与组合音标零撕裂）；基于 UAX #9 BiDi 与排版运行实现逻辑偏移 ↔ 视觉 `(x, y)` 坐标与选区矩形双向精确映射；引入不污染正式历史与文档的 IME 预编辑隔离层、支持时间合并窗口的命令式 Undo/Redo 撤销栈，并与 **Agent Kernel** 的 **EditLease** 并发协同。

**Blocked by:** None (can start immediately)

**Status:** done

- [x] 光标左右移动、退格、前删与选区扩展在复合 Emoji（ZWJ 家庭、国旗、肤色修饰符）与组合变音符号上始终按完整扩展字素簇工作，绝不切碎字符
- [x] 中英与阿拉伯语/希伯来语（RTL）混排多行文本的点击命中、视觉光标坐标与 `selection_rects` 映射准确
- [x] IME 预编辑文本（`Preedit`）作为独立覆盖层参与实时排版与下划线渲染，不进入正式文档与撤销栈，仅在提交时原子写入
- [x] 撤销/重做栈支持按连续输入合并窗口聚合编辑事务，并响应桌面快捷键（`Cmd/Ctrl+Z`、`Cmd/Ctrl+Shift+Z`）与移动端系统撤销命令
- [x] 文本编辑控件与 **Agent Kernel** 经由 **EditLease** 仲裁并发写入，避免人机同时修改同一字段造成冲突或光标错位
- [x] 离线单元测试覆盖字素簇、BiDi、万字长文插入、预编辑隔离、撤销栈与 **EditLease** 协同，全部通过且遵守 500 行单文件与五层架构红线
