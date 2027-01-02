# 05: 文档与官网同步

**What to build:** 让 README、官网中英文 catalog、ADR-0014 与 ADR-002 中关于 crate 数量和零依赖的措辞，与新增的 `ironside-debug`、`ironside-devtools` 两个 crate 保持一致：workspace 从 13 个变为 15 个，可发布包集合从 10 个变为 12 个。

**Blocked by:** 03

**Status:** done

- [ ] README 中的 crate 清单与数量更新为 15 个
- [ ] 官网中英文 catalog（`pages/docs/catalog/{en,zh}`）同步新增两个 crate 的介绍，双语结构对称
- [ ] ADR-0014、ADR-002 中关于分层拓扑和零依赖的措辞更新，与新增 crate 的实际依赖关系一致
- [ ] 官网原有「10 个核心 Crate」等计数表述更新为 12 个可发布包
- [ ] 官网双语结构一致性单元测试通过
