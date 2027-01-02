//! Nested-split, five-way-docking, JSON-serializable, and `AgentKernel`-actionable
//! `DockLayout` workspace model (ADR-0039 §2).

use serde_json::{Value, json};

use super::ops::{
    collect_panel_ids, find_panel_rec, focus_tab_rec, insert_panel_rec, prune_empty_groups,
    remove_panel_rec, reorder_tab_rec, resize_split_rec, toggle_collapse_rec,
};

/// Split orientation between two docked panes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockSplitAxis {
    Horizontal,
    Vertical,
}

impl DockSplitAxis {
    fn as_str(self) -> &'static str {
        match self {
            Self::Horizontal => "horizontal",
            Self::Vertical => "vertical",
        }
    }

    fn from_str(raw: &str) -> Result<Self, String> {
        match raw {
            "horizontal" => Ok(Self::Horizontal),
            "vertical" => Ok(Self::Vertical),
            other => Err(format!("unknown dock split axis `{other}`")),
        }
    }
}

/// Five-way drop target when dragging or docking a panel onto a target tab group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockDropZone {
    Center,
    Top,
    Bottom,
    Left,
    Right,
}

impl DockDropZone {
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw {
            "center" => Ok(Self::Center),
            "top" => Ok(Self::Top),
            "bottom" => Ok(Self::Bottom),
            "left" => Ok(Self::Left),
            "right" => Ok(Self::Right),
            other => Err(format!("unknown dock drop zone `{other}`")),
        }
    }
}

/// Metadata for a single dockable workspace panel tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DockPanelSpec {
    pub id: String,
    pub title: String,
    pub closable: bool,
}

impl DockPanelSpec {
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            closable: true,
        }
    }

    pub const fn closable(mut self, closable: bool) -> Self {
        self.closable = closable;
        self
    }

    fn to_json_value(&self) -> Value {
        json!({
            "id": self.id,
            "title": self.title,
            "closable": self.closable,
        })
    }

    fn from_json_value(v: &Value) -> Result<Self, String> {
        let id = v
            .get("id")
            .and_then(Value::as_str)
            .ok_or("panel missing `id`")?;
        let title = v
            .get("title")
            .and_then(Value::as_str)
            .ok_or("panel missing `title`")?;
        let closable = v.get("closable").and_then(Value::as_bool).unwrap_or(true);
        Ok(Self {
            id: id.to_string(),
            title: title.to_string(),
            closable,
        })
    }
}

/// Recursive dock workspace tree node.
#[derive(Debug, Clone, PartialEq)]
pub enum DockNode {
    Tabs {
        group_id: String,
        tabs: Vec<DockPanelSpec>,
        active_index: usize,
        collapsed: bool,
    },
    Split {
        split_id: String,
        axis: DockSplitAxis,
        ratio: f32,
        first: Box<DockNode>,
        second: Box<DockNode>,
    },
}

impl DockNode {
    pub fn tabs(group_id: impl Into<String>, tabs: Vec<DockPanelSpec>) -> Self {
        Self::Tabs {
            group_id: group_id.into(),
            tabs,
            active_index: 0,
            collapsed: false,
        }
    }

    pub fn split(
        split_id: impl Into<String>,
        axis: DockSplitAxis,
        ratio: f32,
        first: DockNode,
        second: DockNode,
    ) -> Self {
        Self::Split {
            split_id: split_id.into(),
            axis,
            ratio: ratio.clamp(0.1, 0.9),
            first: Box::new(first),
            second: Box::new(second),
        }
    }

    fn to_json_value(&self) -> Value {
        match self {
            Self::Tabs {
                group_id,
                tabs,
                active_index,
                collapsed,
            } => json!({
                "kind": "tabs",
                "group_id": group_id,
                "tabs": tabs.iter().map(DockPanelSpec::to_json_value).collect::<Vec<_>>(),
                "active_index": active_index,
                "collapsed": collapsed,
            }),
            Self::Split {
                split_id,
                axis,
                ratio,
                first,
                second,
            } => json!({
                "kind": "split",
                "split_id": split_id,
                "axis": axis.as_str(),
                "ratio": ratio,
                "first": first.to_json_value(),
                "second": second.to_json_value(),
            }),
        }
    }

    fn from_json_value(v: &Value) -> Result<Self, String> {
        match v.get("kind").and_then(Value::as_str) {
            Some("tabs") => {
                let group_id = v
                    .get("group_id")
                    .and_then(Value::as_str)
                    .ok_or("tabs missing `group_id`")?
                    .to_string();
                let raw_tabs = v
                    .get("tabs")
                    .and_then(Value::as_array)
                    .ok_or("tabs missing `tabs` array")?;
                let mut tabs = Vec::with_capacity(raw_tabs.len());
                for item in raw_tabs {
                    tabs.push(DockPanelSpec::from_json_value(item)?);
                }
                let active_index =
                    v.get("active_index").and_then(Value::as_u64).unwrap_or(0) as usize;
                let collapsed = v.get("collapsed").and_then(Value::as_bool).unwrap_or(false);
                Ok(Self::Tabs {
                    group_id,
                    active_index: if tabs.is_empty() {
                        0
                    } else {
                        active_index.min(tabs.len() - 1)
                    },
                    tabs,
                    collapsed,
                })
            }
            Some("split") => {
                let split_id = v
                    .get("split_id")
                    .and_then(Value::as_str)
                    .ok_or("split missing `split_id`")?
                    .to_string();
                let axis = DockSplitAxis::from_str(
                    v.get("axis")
                        .and_then(Value::as_str)
                        .ok_or("split missing `axis`")?,
                )?;
                let ratio = v.get("ratio").and_then(Value::as_f64).unwrap_or(0.5) as f32;
                let first = Self::from_json_value(v.get("first").ok_or("split missing `first`")?)?;
                let second =
                    Self::from_json_value(v.get("second").ok_or("split missing `second`")?)?;
                Ok(Self::split(split_id, axis, ratio, first, second))
            }
            other => Err(format!("invalid dock node kind `{other:?}`")),
        }
    }
}

/// Complete serializable dock workspace state supporting nested splits, tab reordering,
/// five-way docking, collapse/maximize, panel tear-off/re-docking, and `AgentKernel` control.
#[derive(Debug, Clone, PartialEq)]
pub struct DockLayoutState {
    pub root: DockNode,
    pub maximized_panel: Option<String>,
    next_id: u64,
}

impl DockLayoutState {
    pub fn new(root: DockNode) -> Self {
        Self {
            root,
            maximized_panel: None,
            next_id: 1,
        }
    }

    pub fn to_json(&self) -> Result<String, String> {
        serde_json::to_string_pretty(&json!({
            "version": 1,
            "next_id": self.next_id,
            "maximized_panel": self.maximized_panel,
            "root": self.root.to_json_value(),
        }))
        .map_err(|e| e.to_string())
    }

    pub fn from_json(raw: &str) -> Result<Self, String> {
        let v: Value = serde_json::from_str(raw).map_err(|e| e.to_string())?;
        let root = DockNode::from_json_value(v.get("root").ok_or("missing `root`")?)?;
        let maximized_panel = v
            .get("maximized_panel")
            .and_then(Value::as_str)
            .map(String::from);
        let next_id = v.get("next_id").and_then(Value::as_u64).unwrap_or(1).max(1);
        Ok(Self {
            root,
            maximized_panel,
            next_id,
        })
    }

    pub fn resize_split(&mut self, split_id: &str, ratio: f32) -> bool {
        resize_split_rec(&mut self.root, split_id, ratio.clamp(0.1, 0.9))
    }

    pub fn focus_tab(&mut self, group_id: &str, panel_id: &str) -> bool {
        focus_tab_rec(&mut self.root, group_id, panel_id)
    }

    pub fn reorder_tab(&mut self, group_id: &str, from: usize, to: usize) -> bool {
        reorder_tab_rec(&mut self.root, group_id, from, to)
    }

    pub fn toggle_collapse(&mut self, group_id: &str) -> bool {
        toggle_collapse_rec(&mut self.root, group_id)
    }

    pub fn toggle_maximize(&mut self, panel_id: &str) -> bool {
        if self.maximized_panel.as_deref() == Some(panel_id) {
            self.maximized_panel = None;
            true
        } else if self.find_panel(panel_id).is_some() {
            self.maximized_panel = Some(panel_id.to_string());
            true
        } else {
            false
        }
    }

    pub fn find_panel(&self, panel_id: &str) -> Option<&DockPanelSpec> {
        find_panel_rec(&self.root, panel_id)
    }

    pub fn detach_panel(&mut self, panel_id: &str) -> Option<DockPanelSpec> {
        let removed = remove_panel_rec(&mut self.root, panel_id)?;
        if self.maximized_panel.as_deref() == Some(panel_id) {
            self.maximized_panel = None;
        }
        prune_empty_groups(&mut self.root);
        Some(removed)
    }

    /// Docks an existing panel onto `target_group_id` at `zone` (five-way cross-group docking).
    pub fn dock_panel(
        &mut self,
        panel_id: &str,
        target_group_id: &str,
        zone: DockDropZone,
    ) -> bool {
        let Some(panel) = self.detach_panel(panel_id) else {
            return false;
        };
        self.redock_panel(panel, target_group_id, zone)
    }

    /// Inserts an external/detached `DockPanelSpec` onto `target_group_id` at `zone`.
    pub fn redock_panel(
        &mut self,
        panel: DockPanelSpec,
        target_group_id: &str,
        zone: DockDropZone,
    ) -> bool {
        let split_id = format!("split_auto_{}", self.next_id);
        let group_id = format!("group_auto_{}", self.next_id);
        self.next_id += 1;
        insert_panel_rec(
            &mut self.root,
            target_group_id,
            zone,
            panel,
            &split_id,
            &group_id,
        )
    }

    pub fn panel_ids(&self) -> Vec<String> {
        let mut out = Vec::new();
        collect_panel_ids(&self.root, &mut out);
        out
    }
}
