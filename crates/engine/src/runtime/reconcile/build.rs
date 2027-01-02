//! Runs one `Component::build`, passing runtime focus, caret, and retained local state through
//! `BuildContext`.

use std::rc::Rc;

use ironside_core::component::{
    BuildContext, BuildContextParts, Component, LocalStateStore, WidgetNode,
};
use ironside_core::types::WidgetId;
use ironside_reactivity::Scope;

use super::Reconciler;
use crate::runtime::adapter::TrackedDependencies;

impl Reconciler<'_> {
    pub(super) fn run_build(
        &self,
        id: WidgetId,
        component: &dyn Component,
        local_state: &Rc<LocalStateStore>,
        scope: &Scope,
    ) -> (WidgetNode, TrackedDependencies, BuildContextParts) {
        let focused = self.focused == Some(id);
        let mut ctx = BuildContext::new(id)
            .with_focused(focused)
            .with_caret_visible(self.caret.tracked_visible())
            .with_local_state(Rc::clone(local_state));
        // Reading the phase inside the tracked build subscribes a caret-drawing widget to blinks.
        let (node, deps) = self.adapter.track_build(id, || {
            let node = scope.run(|| component.build(&mut ctx));
            if focused && ctx.caret_requested() {
                let _ = self.caret.tracked_visible();
            }
            node
        });
        if focused && ctx.caret_requested() {
            self.caret.mark_active();
        }
        (node, deps, ctx.into_mount_parts())
    }
}
