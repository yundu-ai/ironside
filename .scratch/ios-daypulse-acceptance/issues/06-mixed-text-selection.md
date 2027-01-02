# 06: 混排命中与选区

**What to build:** 让用户在历史搜索框和新建标题框点按混排文字时，光标、选择范围和实际替换的文本一致。

**Blocked by:** 03、04、05

**Status:** ready-for-agent

关联 iOS 专项规格用户故事 8、9、10、11。遵循 ADR-0050。

- [ ] 在同一 iPhone 配置的自绘与 UIKit 两条路径上输入包含中文、拉丁文本、从右到左文字、数字和 Emoji 的合成文本。分别点按行首、中部和末尾，光标落在相应可见位置，不能一律跳到末尾。
- [ ] 拖选方向交界处及 Emoji 相邻文字，再替换选区。核对可见高亮、逻辑文本范围和最终内容一致，选区两侧保留完整字素。
- [ ] 通过公开编辑与排版接口补测换行、行间命中、跨行选择和双向文字。使用塑形后的段落几何验证系统坐标与文本位置转换，不在单行表单增加测试入口。
- [ ] 在高像素密度和键盘改变可见区域后复测，分别留存两条真机路径的实际观测和多行契约结果。

## Comments

- 2026-12-31（离线多行契约补齐，真机项仍待验）：新增 `crates/core/tests/text_editing_contracts.rs::multiline_mixed_direction_hit_test_selection_and_bidi_contract`，在多行中/拉丁/阿拉伯/希伯来/数字/Emoji 混排上验证 `hit_test_visual` 行内命中与字素边界对齐、跨行选区视觉矩形、`selection_visual_spans` 与 `layout_bidi_line` 视觉跨度、替换跨行选区后边界保持；结合 `crates/core/src/text/tests.rs::model_bidi_visual_mapping_selection_and_hit_test` 覆盖公开排版/编辑接口。自绘与 UIKit 两条真机路径、高像素密度/键盘改变可见区域后的实测仍未完成。
