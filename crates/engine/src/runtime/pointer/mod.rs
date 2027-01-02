mod api;

use std::collections::HashMap;

use ironside_core::component::{Event, PointerEvent, PointerEventKind};
use ironside_core::style::{Style, WidgetInteractionState};
use ironside_core::types::{Error, WidgetId};
use ironside_core::widget::WidgetTree;

use crate::layout::LayoutTree;
use crate::{WidgetMap, WidgetSet};

use super::dirty::{PointerCaptureOp, take_pending_pointer_captures};
use super::dispatch;
use super::reconcile::MountedEntry;
use super::scroll::ScrollOffset;

/// Tracks hover ancestor path, pressed/disabled flags, and active pointer captures.
#[derive(Default)]
pub(crate) struct PointerTracker {
    hovered_path: Vec<WidgetId>,
    pressed_by_pointer: HashMap<u64, Vec<WidgetId>>,
    disabled: WidgetSet,
    captures: HashMap<u64, WidgetId>,
}

impl PointerTracker {
    pub(crate) fn clear(&mut self) {
        self.hovered_path.clear();
        self.pressed_by_pointer.clear();
        self.disabled.clear();
        self.captures.clear();
    }

    pub(crate) fn remove_widget(&mut self, id: WidgetId) {
        self.hovered_path.retain(|&w| w != id);
        for path in self.pressed_by_pointer.values_mut() {
            path.retain(|&w| w != id);
        }
        self.pressed_by_pointer.retain(|_, path| !path.is_empty());
        self.disabled.remove(&id);
        self.captures.retain(|_, &mut w| w != id);
    }

    pub(crate) fn hovered_widgets(&self) -> &[WidgetId] {
        &self.hovered_path
    }

    pub(crate) fn set_disabled(&mut self, id: WidgetId, disabled: bool) -> bool {
        if disabled {
            self.disabled.insert(id)
        } else {
            self.disabled.remove(&id)
        }
    }

    pub(crate) fn is_disabled(&self, id: WidgetId) -> bool {
        self.disabled.contains(&id)
    }

    pub(crate) fn capture_pointer(
        &mut self,
        tree: Option<&WidgetTree>,
        pointer_id: u64,
        widget_id: WidgetId,
    ) -> Result<(), Error> {
        let Some(tree) = tree.filter(|t| t.get(widget_id).is_some()) else {
            return Err(Error::WidgetError(format!(
                "widget {:?} not found",
                widget_id
            )));
        };
        let _ = tree;
        self.captures.insert(pointer_id, widget_id);
        Ok(())
    }

    pub(crate) fn release_pointer_capture(&mut self, pointer_id: u64) {
        self.captures.remove(&pointer_id);
    }

    pub(crate) fn pointer_capture(&self, pointer_id: u64) -> Option<WidgetId> {
        self.captures.get(&pointer_id).copied()
    }

    fn apply_pending_captures(&mut self, tree: Option<&WidgetTree>) {
        for op in take_pending_pointer_captures() {
            match op {
                PointerCaptureOp::Capture(pid, wid) => {
                    let _ = self.capture_pointer(tree, pid, wid);
                }
                PointerCaptureOp::Release(pid) => {
                    self.release_pointer_capture(pid);
                }
            }
        }
    }

    pub(crate) fn widget_state(
        &self,
        id: WidgetId,
        focused_widget: Option<WidgetId>,
    ) -> WidgetInteractionState {
        WidgetInteractionState {
            hovered: self.hovered_path.contains(&id),
            pressed: self
                .pressed_by_pointer
                .values()
                .any(|path| path.contains(&id)),
            focused: focused_widget == Some(id),
            disabled: self.disabled.contains(&id),
        }
    }

    pub(crate) fn dispatch_pointer(
        &mut self,
        tree: Option<&WidgetTree>,
        mounted: &WidgetMap<MountedEntry>,
        hit_target: Option<WidgetId>,
        event: PointerEvent,
    ) -> Result<bool, Error> {
        self.dispatch_pointer_with_layout(tree, mounted, None, None, hit_target, event)
    }

    pub(crate) fn dispatch_pointer_with_layout(
        &mut self,
        tree: Option<&WidgetTree>,
        mounted: &WidgetMap<MountedEntry>,
        layout: Option<&LayoutTree>,
        scroll_offsets: Option<&WidgetMap<ScrollOffset>>,
        hit_target: Option<WidgetId>,
        mut event: PointerEvent,
    ) -> Result<bool, Error> {
        match event.kind {
            PointerEventKind::Move => {
                if let Some(captor) = self.captures.get(&event.pointer_id).copied() {
                    event.widget_id = captor;
                    dispatch::dispatch_event_direct_with_layout(
                        tree,
                        mounted,
                        layout,
                        scroll_offsets,
                        Event::Pointer(event),
                    )?;
                    self.apply_pending_captures(tree);
                    return Ok(false);
                }
                let new_path = match (tree, hit_target) {
                    (Some(t), Some(target)) => ancestor_path_root_to_target(t, target),
                    _ => Vec::new(),
                };
                let lcp = self
                    .hovered_path
                    .iter()
                    .zip(new_path.iter())
                    .take_while(|(a, b)| a == b)
                    .count();
                let visual_changed = any_has_state_override(
                    tree,
                    self.hovered_path[lcp..]
                        .iter()
                        .chain(new_path[lcp..].iter())
                        .copied(),
                    |st| st.hovered != Style::empty(),
                );
                self.emit_hover_transitions(
                    tree,
                    mounted,
                    layout,
                    scroll_offsets,
                    &new_path,
                    &event,
                )?;
                self.hovered_path = new_path;
                if let Some(target) = hit_target {
                    event.widget_id = target;
                    dispatch::dispatch_event_with_layout(
                        tree,
                        mounted,
                        layout,
                        scroll_offsets,
                        Event::Pointer(event),
                    )?;
                }
                Ok(visual_changed)
            }
            PointerEventKind::Down => {
                let visual_changed = if let Some(target) = hit_target {
                    let new_pressed = tree
                        .map(|t| ancestor_path_root_to_target(t, target))
                        .unwrap_or_default();
                    let old_pressed = self
                        .pressed_by_pointer
                        .insert(event.pointer_id, new_pressed.clone())
                        .unwrap_or_default();
                    let changed = paths_affect_pressed_style(tree, &old_pressed, &new_pressed);
                    event.widget_id = target;
                    dispatch::dispatch_event_with_layout(
                        tree,
                        mounted,
                        layout,
                        scroll_offsets,
                        Event::Pointer(event),
                    )?;
                    self.apply_pending_captures(tree);
                    changed
                } else {
                    self.pressed_by_pointer
                        .remove(&event.pointer_id)
                        .is_some_and(|old| {
                            any_has_state_override(tree, old.into_iter(), |st| {
                                st.pressed != Style::empty()
                            })
                        })
                };
                Ok(visual_changed)
            }
            PointerEventKind::Up | PointerEventKind::Cancel => {
                let visual_changed = self
                    .pressed_by_pointer
                    .remove(&event.pointer_id)
                    .is_some_and(|old| {
                        any_has_state_override(tree, old.into_iter(), |st| {
                            st.pressed != Style::empty()
                        })
                    });
                if let Some(captor) = self.captures.remove(&event.pointer_id) {
                    event.widget_id = captor;
                    dispatch::dispatch_event_direct_with_layout(
                        tree,
                        mounted,
                        layout,
                        scroll_offsets,
                        Event::Pointer(event),
                    )?;
                    return Ok(visual_changed);
                }
                if let Some(target) = hit_target {
                    event.widget_id = target;
                    dispatch::dispatch_event_with_layout(
                        tree,
                        mounted,
                        layout,
                        scroll_offsets,
                        Event::Pointer(event),
                    )?;
                }
                Ok(visual_changed)
            }
            PointerEventKind::Enter | PointerEventKind::Leave => {
                if let Some(target) = hit_target {
                    event.widget_id = target;
                    dispatch::dispatch_event_direct_with_layout(
                        tree,
                        mounted,
                        layout,
                        scroll_offsets,
                        Event::Pointer(event),
                    )?;
                }
                Ok(false)
            }
            _ => {
                if let Some(target) = hit_target {
                    event.widget_id = target;
                    dispatch::dispatch_event_with_layout(
                        tree,
                        mounted,
                        layout,
                        scroll_offsets,
                        Event::Pointer(event),
                    )?;
                }
                Ok(false)
            }
        }
    }

    fn emit_hover_transitions(
        &self,
        tree: Option<&WidgetTree>,
        mounted: &WidgetMap<MountedEntry>,
        layout: Option<&LayoutTree>,
        scroll_offsets: Option<&WidgetMap<ScrollOffset>>,
        new_path: &[WidgetId],
        template: &PointerEvent,
    ) -> Result<(), Error> {
        let lcp = self
            .hovered_path
            .iter()
            .zip(new_path.iter())
            .take_while(|(a, b)| a == b)
            .count();

        for &leaving_id in self.hovered_path[lcp..].iter().rev() {
            if tree.is_some_and(|t| t.get(leaving_id).is_some()) {
                let leave_evt = PointerEvent {
                    widget_id: leaving_id,
                    kind: PointerEventKind::Leave,
                    ..template.clone()
                };
                dispatch::dispatch_event_direct_with_layout(
                    tree,
                    mounted,
                    layout,
                    scroll_offsets,
                    Event::Pointer(leave_evt),
                )?;
            }
        }
        for &entering_id in &new_path[lcp..] {
            if tree.is_some_and(|t| t.get(entering_id).is_some()) {
                let enter_evt = PointerEvent {
                    widget_id: entering_id,
                    kind: PointerEventKind::Enter,
                    ..template.clone()
                };
                dispatch::dispatch_event_direct_with_layout(
                    tree,
                    mounted,
                    layout,
                    scroll_offsets,
                    Event::Pointer(enter_evt),
                )?;
            }
        }
        Ok(())
    }
}

fn any_has_state_override(
    tree: Option<&WidgetTree>,
    mut ids: impl Iterator<Item = WidgetId>,
    predicate: impl Fn(&ironside_core::style::StateStyle) -> bool,
) -> bool {
    let Some(tree) = tree else {
        return false;
    };
    ids.any(|id| {
        tree.get(id)
            .and_then(|w| w.style())
            .and_then(|s| s.states.as_deref())
            .is_some_and(&predicate)
    })
}

fn paths_affect_pressed_style(
    tree: Option<&WidgetTree>,
    old: &[WidgetId],
    new: &[WidgetId],
) -> bool {
    let lcp = old
        .iter()
        .zip(new.iter())
        .take_while(|(a, b)| a == b)
        .count();
    any_has_state_override(
        tree,
        old[lcp..].iter().chain(new[lcp..].iter()).copied(),
        |st| st.pressed != Style::empty(),
    )
}

fn ancestor_path_root_to_target(tree: &WidgetTree, target: WidgetId) -> Vec<WidgetId> {
    let mut path = Vec::new();
    let mut cur = Some(target);
    while let Some(id) = cur {
        let Some(widget) = tree.get(id) else {
            break;
        };
        path.push(id);
        cur = widget.parent();
    }
    path.reverse();
    path
}
