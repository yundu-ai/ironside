use ironside_core::component::{PointerEvent, PointerEventKind};
use ironside_core::style::WidgetInteractionState;
use ironside_core::types::{Error, WidgetId};

use crate::layout::LayoutTree;

use super::super::Runtime;
use super::super::dirty::{DeferredTimerScope, RuntimeDirtyFlags};

impl Runtime {
    /// Dispatches a full-lifecycle pointer event, updating hover path (`Enter`/`Leave`), pressed
    /// flags, multi-click count, and active pointer capture routing.
    pub fn dispatch_pointer(
        &mut self,
        hit_target: Option<WidgetId>,
        mut event: PointerEvent,
    ) -> Result<(), Error> {
        if event.kind == PointerEventKind::Down && event.click_count <= 1 {
            event.click_count =
                self.clock
                    .record_click(event.pointer_id, event.button, event.position);
        }
        let visual_changed = {
            let _timer_scope = DeferredTimerScope::enter(&self.deferred_timers, self.clock.now());
            self.pointer.dispatch_pointer(
                self.widget_tree.as_ref(),
                &self.mounted,
                hit_target,
                event,
            )?
        };
        if visual_changed {
            self.mark_dirty(RuntimeDirtyFlags::INTERACTION_STATE);
        }
        self.flush_deferred_timers();
        Ok(())
    }

    /// Layout-aware pointer dispatch: handles interactive scrollbar drags first, then populates
    /// widget-local coordinates (`PointerEvent::local_position`) for every widget in the bubble chain.
    pub fn dispatch_pointer_with_layout(
        &mut self,
        layout: &LayoutTree,
        hit_target: Option<WidgetId>,
        mut event: PointerEvent,
    ) -> Result<(), Error> {
        if self.handle_scrollbar_pointer(layout, event.kind, event.button, event.position) {
            return Ok(());
        }
        if event.kind == PointerEventKind::Down && event.click_count <= 1 {
            event.click_count =
                self.clock
                    .record_click(event.pointer_id, event.button, event.position);
        }
        let visual_changed = {
            let _timer_scope = DeferredTimerScope::enter(&self.deferred_timers, self.clock.now());
            self.pointer.dispatch_pointer_with_layout(
                self.widget_tree.as_ref(),
                &self.mounted,
                Some(layout),
                Some(&self.scroll_offsets),
                hit_target,
                event,
            )?
        };
        if visual_changed {
            self.mark_dirty(RuntimeDirtyFlags::INTERACTION_STATE);
        }
        self.flush_deferred_timers();
        Ok(())
    }

    pub fn capture_pointer(&mut self, pointer_id: u64, widget_id: WidgetId) -> Result<(), Error> {
        self.pointer
            .capture_pointer(self.widget_tree.as_ref(), pointer_id, widget_id)
    }

    pub fn release_pointer_capture(&mut self, pointer_id: u64) {
        self.pointer.release_pointer_capture(pointer_id);
    }

    pub fn pointer_capture(&self, pointer_id: u64) -> Option<WidgetId> {
        self.pointer.pointer_capture(pointer_id)
    }

    pub fn hovered_widgets(&self) -> &[WidgetId] {
        self.pointer.hovered_widgets()
    }

    /// Resolves the active [`ironside_core::style::CursorShape`] from the innermost hovered widget.
    pub fn hovered_cursor(&self) -> ironside_core::style::CursorShape {
        let Some(tree) = self.widget_tree() else {
            return ironside_core::style::CursorShape::Default;
        };
        for &id in self.pointer.hovered_widgets().iter().rev() {
            if let Some(cursor) = tree.get(id).and_then(|w| w.style()).and_then(|s| s.cursor) {
                return cursor;
            }
        }
        ironside_core::style::CursorShape::Default
    }

    pub fn set_disabled(&mut self, id: WidgetId, disabled: bool) {
        if self.pointer.set_disabled(id, disabled) {
            self.mark_dirty(RuntimeDirtyFlags::INTERACTION_STATE);
        }
    }

    pub fn is_disabled(&self, id: WidgetId) -> bool {
        self.pointer.is_disabled(id)
    }

    pub fn widget_state(&self, id: WidgetId) -> WidgetInteractionState {
        self.pointer.widget_state(id, self.focused_widget)
    }
}
