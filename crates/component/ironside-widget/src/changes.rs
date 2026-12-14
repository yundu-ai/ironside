use std::collections::HashSet;

use ironside_types::WidgetId;

/// 某次 `Runtime::update` 刷新后发生变化的 WidgetId 集合。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WidgetChanges {
    /// 本次刷新中新增的 WidgetId。
    pub added: HashSet<WidgetId>,
    /// 本次刷新中移除的 WidgetId（包含随父节点级联卸载的后代）。
    pub removed: HashSet<WidgetId>,
    /// 本次刷新中被重建或更新的既有 WidgetId。
    pub rebuilt: HashSet<WidgetId>,
}

impl WidgetChanges {
    /// 若本次刷新没有任何 Widget 变化则返回 `true`。
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.rebuilt.is_empty()
    }

    /// 合并单次重建的变化并保持 `added` / `removed` / `rebuilt` 两两互斥。
    pub fn merge(
        &mut self,
        added: impl IntoIterator<Item = WidgetId>,
        removed: impl IntoIterator<Item = WidgetId>,
        rebuilt: impl IntoIterator<Item = WidgetId>,
    ) {
        for id in added {
            self.removed.remove(&id);
            self.rebuilt.remove(&id);
            self.added.insert(id);
        }
        for id in removed {
            self.rebuilt.remove(&id);
            if !self.added.remove(&id) {
                self.removed.insert(id);
            }
        }
        for id in rebuilt {
            if !self.added.contains(&id) && !self.removed.contains(&id) {
                self.rebuilt.insert(id);
            }
        }
    }
}
