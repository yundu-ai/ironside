use std::collections::VecDeque;

use ironside_core::agent::{ActionLogEntry, Revision, RevisionPatch};
use ironside_core::semantic::SemanticTree;

/// 可插拔的 `ActionLog` 持久化存储接口（零重依赖，支持内存或外部磁盘引擎）。
pub trait EventStore {
    /// 追加一条确定性审计记录。
    fn append(&mut self, entry: ActionLogEntry);

    /// 返回当前窗口内按序保存的全部记录。
    fn entries(&self) -> Vec<ActionLogEntry>;

    /// 返回窗口内最早覆盖的起始变更前版本（若窗口已截断，则可能大于 `Revision(0)`）。
    fn oldest_patch_base(&self) -> Option<Revision>;

    /// 尝试提取从 `since` 到 `current` 的连续 RFC 6902 增量补丁序列；
    /// 若窗口内已无法完整覆盖连续演进链路则返回 `None`。
    fn patches_since(&self, since: Revision, current: Revision) -> Option<Vec<RevisionPatch>>;
}

/// 可插拔的语义树快照持久化接口。
pub trait SnapshotStore {
    fn save_snapshot(&mut self, revision: Revision, tree: SemanticTree);
    fn latest_snapshot(&self) -> Option<(Revision, &SemanticTree)>;
}

/// 内置有界内存环形 `EventStore` 实现。
#[derive(Debug, Clone)]
pub struct InMemoryEventStore {
    capacity: usize,
    entries: VecDeque<ActionLogEntry>,
    truncated: bool,
}

impl InMemoryEventStore {
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            entries: VecDeque::new(),
            truncated: false,
        }
    }

    pub const fn capacity(&self) -> usize {
        self.capacity
    }

    pub const fn is_truncated(&self) -> bool {
        self.truncated
    }
}

impl Default for InMemoryEventStore {
    fn default() -> Self {
        Self::with_capacity(256)
    }
}

impl EventStore for InMemoryEventStore {
    fn append(&mut self, entry: ActionLogEntry) {
        if self.entries.len() == self.capacity {
            self.entries.pop_front();
            self.truncated = true;
        }
        self.entries.push_back(entry);
    }

    fn entries(&self) -> Vec<ActionLogEntry> {
        self.entries.iter().cloned().collect()
    }

    fn oldest_patch_base(&self) -> Option<Revision> {
        self.entries
            .iter()
            .find_map(|entry| entry.patch.as_ref().map(|p| p.from))
    }

    fn patches_since(&self, since: Revision, current: Revision) -> Option<Vec<RevisionPatch>> {
        if since == current {
            return Some(Vec::new());
        }
        if since > current {
            return None;
        }

        let mut patches = Vec::new();
        let mut cursor = since;
        for entry in &self.entries {
            let Some(patch) = &entry.patch else {
                continue;
            };
            if patch.to <= since {
                continue;
            }
            if patch.from != cursor {
                return None;
            }
            patches.push(patch.clone());
            cursor = patch.to;
            if cursor == current {
                return Some(patches);
            }
        }
        None
    }
}

/// 内置内存快照存储实现。
#[derive(Debug, Default, Clone)]
pub struct InMemorySnapshotStore {
    latest: Option<(Revision, SemanticTree)>,
}

impl InMemorySnapshotStore {
    pub fn new() -> Self {
        Self { latest: None }
    }
}

impl SnapshotStore for InMemorySnapshotStore {
    fn save_snapshot(&mut self, revision: Revision, tree: SemanticTree) {
        self.latest = Some((revision, tree));
    }

    fn latest_snapshot(&self) -> Option<(Revision, &SemanticTree)> {
        self.latest.as_ref().map(|(rev, tree)| (*rev, tree))
    }
}

/// 将 `ActionLogEntry` 切片导出为标准 NDJSON（JSON Lines）字符串。
pub fn export_action_log_ndjson(entries: &[ActionLogEntry]) -> Result<String, String> {
    let mut lines = Vec::with_capacity(entries.len());
    for entry in entries {
        let line = serde_json::to_string(entry).map_err(|err| err.to_string())?;
        lines.push(line);
    }
    Ok(lines.join("\n"))
}

/// 从标准 NDJSON（JSON Lines）文本解析 `ActionLogEntry` 序列。
pub fn parse_action_log_ndjson(raw: &str) -> Result<Vec<ActionLogEntry>, String> {
    let mut entries = Vec::new();
    for (idx, line) in raw.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let entry: ActionLogEntry = serde_json::from_str(trimmed)
            .map_err(|err| format!("invalid NDJSON entry at line {}: {err}", idx + 1))?;
        entries.push(entry);
    }
    Ok(entries)
}
