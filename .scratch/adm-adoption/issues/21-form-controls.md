# 21: 表单控件：按钮、勾选、单选、开关、滑块、数字输入、下拉框

**Phase:** 阶段 3：控件库（缺口 5）

**What to build:** 实现基础表单控件，每个控件映射到对应 `SemanticRole` 并有终端降级。

**Blocked by:** 12, 16, 19

**Status:** done

- [x] Button、Checkbox、Radio/RadioGroup、Switch、Label、Input、Progress、Form、DatePicker、DateRangePicker、TimeRangePicker、Password、Fieldset、Cascader、ColorPicker、Upload
- [x] Slider（指针捕获拖动、键盘步进）、SpinButton/数字输入（范围、步长、校验）
- [x] Select（基于覆盖层，键盘导航、类型跳转）
- [x] 每个控件自动填写语义标注；`semantic_surface` 对应角色的适配
- [x] 离线测试：注入事件断言值变化、回调与 **RenderScene**
- [x] 全量门禁通过（`.agents/rules/ironside-architecture.md` 第 3 节，含 Linux/Windows 交叉 clippy；工单 41 完成后还包括 ADR-0018 的 wasm clippy；0 warning）

## Comments
