# 11: 增量渲染正确性

**What to build:** 让用户滚动历史、编辑文字和展开面板后，看到的内容、能点到的位置和读屏焦点始终一致。

**Blocked by:** 01

**Status:** ready-for-agent

关联 iOS 专项规格用户故事 10、13、20、24。遵循 ADR-0050、0051。

- [ ] 在现有测试入口对相同合成初态、视口和输入序列分别执行完整重建与增量更新，覆盖列表插删、滚动裁剪、表单编辑及浮层动画。在 01 的安装候选上复核可见和可操作结果，不给发布包增加切换后门。
- [ ] 核对绘制内容、触摸命中、文字选区、原生控件位置和可访问边界。按 SemanticKey 比较稳定语义、焦点与可执行动作，忽略临时节点号及无关转场差异。
- [ ] 依次改变布局约束、字体加载和字号、文本方向、显示比例、祖先变换、裁剪、层叠及资源版本，并复测设备恢复。纯合成变换后命中区域和辅助技术边界仍须跟随画面。
- [ ] 用错位或过期内容的反例确认差异可被检测，记录最小复现序列。结果不一致、复用有效性无法证明或超出已冻结的预算时拒绝该优化并退回完整路径。
- [ ] 保留完整重建参照。只在真机证据显示重复工作显著时评估新增复用，先布局后场景。若引入缓存，验证内存上限和回收，不默认开启全局缓存或全量预热。

## Comments

- 2026-12-31：新增 `crates/ui/tests/incremental_frame_parity.rs`（2/2 通过，Clippy 零警告），对 Daypulse 在 Today、10k History 滚轮裁剪、WeeklyRecap 横竖屏切换与 New session 浮层表单共 6 个阶段对比增量 `LayoutTree` 与冷启动完整重建参照的 `RenderScene`、语义边界和 `hit_test`，并附带过期视口负向反例检测与四段微秒计时。待物理 iPhone 17 Pro 亮屏解锁完成真机复核后关单。

- 2026-12-31（离线覆盖扩展，真机复核仍待）：`crates/ui/tests/incremental_frame_parity.rs::daypulse_incremental_layout_and_scene_match_full_rebuild_across_mutations` 扩展为 9 个阶段（Today、History 初始/滚轮裁剪/插入会话/删除会话、WeeklyRecap 横竖屏、New session 浮层中段动画/草稿编辑/完全展开），与冷启动完整重建对比 `RenderScene` 绘制、语义边界与 `hit_test`；2/2 通过（含过期视口负向反例）。物理 iPhone 17 Pro 亮屏解锁后的安装候选复核仍待执行，未给发布包增加切换后门。
