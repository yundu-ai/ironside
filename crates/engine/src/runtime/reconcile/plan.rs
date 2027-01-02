use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use ironside_core::component::{Component, EventHandler, LocalStateStore};
use ironside_core::semantic::SemanticKey;
use ironside_core::style::Style;
use ironside_core::types::WidgetId;
use ironside_core::widget::Widget;
use ironside_reactivity::Scope;

use super::leaf::merge_styles;
use crate::runtime::adapter::TrackedDependencies;

pub(crate) struct MountedEntry {
    pub(crate) component: Box<dyn Component>,
    pub(crate) key: Option<String>,
    pub(crate) outer_style: Option<Style>,
    pub(crate) event_handlers: Vec<EventHandler>,
    pub(crate) capture_handlers: Vec<EventHandler>,
    pub(crate) focusable: bool,
    pub(crate) tab_index: Option<i32>,
    pub(crate) inert: bool,
    pub(crate) local_state: Rc<LocalStateStore>,
    pub(crate) scope: Scope,
}

pub(crate) struct BuiltComponent {
    pub(crate) id: WidgetId,
    pub(crate) component: Box<dyn Component>,
    pub(crate) key: Option<String>,
    pub(crate) outer_style: Option<Style>,
    pub(crate) deps: TrackedDependencies,
    pub(crate) event_handlers: Vec<EventHandler>,
    pub(crate) capture_handlers: Vec<EventHandler>,
    pub(crate) focusable: bool,
    pub(crate) tab_index: Option<i32>,
    pub(crate) inert: bool,
    pub(crate) local_state: Rc<LocalStateStore>,
    pub(crate) scope: Option<Scope>,
}

pub(crate) struct RebuildPlan {
    pub(crate) deps: TrackedDependencies,
    pub(crate) event_handlers: Vec<EventHandler>,
    pub(crate) capture_handlers: Vec<EventHandler>,
    pub(crate) focusable: bool,
    pub(crate) tab_index: Option<i32>,
    pub(crate) inert: bool,
    pub(crate) plan: ReconcilePlan,
}

#[derive(Default)]
pub(crate) struct ReconcilePlan {
    pub(crate) nodes: HashMap<WidgetId, Widget>,
    pub(crate) updated_components: Vec<BuiltComponent>,
    pub(crate) new_components: Vec<BuiltComponent>,
    pub(crate) unclaimed_old_subtrees: Vec<WidgetId>,
    pub(crate) rebuilt_ids: HashSet<WidgetId>,
    pub(crate) added_ids: HashSet<WidgetId>,
    pub(crate) track_added: bool,
}

impl ReconcilePlan {
    pub(crate) fn new(track_added: bool) -> Self {
        Self {
            track_added,
            ..Self::default()
        }
    }
}

#[derive(Default)]
pub(crate) struct OuterMeta {
    pub(crate) style: Option<Style>,
    pub(crate) semantic_key: Option<SemanticKey>,
    pub(crate) prefer_inner_key: bool,
}

impl OuterMeta {
    pub(crate) fn outer(style: Option<Style>, semantic_key: Option<SemanticKey>) -> Self {
        Self {
            style,
            semantic_key,
            prefer_inner_key: false,
        }
    }

    pub(crate) fn merge(
        self,
        inner_style: Option<Style>,
        inner_key: Option<SemanticKey>,
    ) -> (Option<Style>, Option<SemanticKey>) {
        let style = merge_styles(inner_style, self.style);
        let key = if self.prefer_inner_key {
            inner_key.or(self.semantic_key)
        } else {
            self.semantic_key.or(inner_key)
        };
        (style, key)
    }
}
