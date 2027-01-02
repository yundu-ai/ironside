# 04: release 残留门禁

**What to build:** xtask 在发布流程中扫描即将发布的产物，检测是否残留了 debug 专用的代码、符号或字符串；发现残留就让发布流程失败，并接入 CI。

**Blocked by:** 03

**Status:** done

- [ ] xtask 新增扫描步骤，检查发布产物中是否残留 debug 相关符号或字符串
- [ ] 残留被检测到时，`cargo release --dry-run` 和正式发布流程都会失败并给出明确提示
- [ ] 确认关闭 `debug` feature 的正常发布构建不会被误报
- [ ] CI 流程接入该扫描步骤
