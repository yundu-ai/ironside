use std::collections::HashMap;

use ironside_core::component::{Event, PointerEvent, PointerEventKind};
use ironside_core::style::WidgetInteractionState;
use ironside_core::types::{Error, WidgetId};
use ironside_core::widget::WidgetTree;

use crate::{WidgetMap, WidgetSet};

use super::dispatch;
use super::reconcile::MountedEntry;

/// Tracks hover ancestor path, pressed/disabled flags, and active pointer captures.
#[derive(Default)]
pub(crate) struct PointerTracker {
    hovered_path: Vec<WidgetId>,
    pressed: WidgetSet,
    disabled: WidgetSet,
    captures: HashMap<u64, WidgetId>,
}

impl PointerTracker {
    pub(crate) fn clear(&mut self) {
        self.hovered_path.clear();
        self.pressed.clear();
        self.disabled.clear();
        self.captures.clear();
    }

    pub(crate) fn remove_widget(&mut self, id: WidgetId) {
        self.hovered_path.retain(|&w| w != id);
        self.pressed.remove(&id);
        self.disabled.remove(&id);
        self.captures.retain(|_, &mut w| w != id);
    }

    pub(crate) fn hovered_widgets(&self) -> &[WidgetId] {
        &self.hovered_path
    }

    pub(crate) fn set_disabled(&mut self, id: WidgetId, disabled: bool) {
        if disabled {
            self.disabled.insert(id);
        } else {
            self.disabled.remove(&id);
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

    pub(crate) fn widget_state(
        &self,
        id: WidgetId,
        focused_widget: Option<WidgetId>,
    ) -> WidgetInteractionState {
        WidgetInteractionState {
            hovered: self.hovered_path.contains(&id),
            pressed: self.pressed.contains(&id),
            focused: focused_widget == Some(id),
            disabled: self.disabled.contains(&id),
        }
    }

    pub(crate) fn dispatch_pointer(
        &mut self,
        tree: Option<&WidgetTree>,
        mounted: &WidgetMap<MountedEntry>,
        hit_target: Option<WidgetId>,
        mut event: PointerEvent,
    ) -> Result<(), Error> {
        match event.kind {
            PointerEventKind::Move => {
                if let Some(captor) = self.captures.get(&event.pointer_id).copied() {
                    event.widget_id = captor;
                    return dispatch::dispatch_event_direct(tree, mounted, Event::Pointer(event));
                }
                let new_path = match (tree, hit_target) {
                    (Some(t), Some(target)) => ancestor_path_root_to_target(t, target),
                    _ => Vec::new(),
                };
                self.emit_hover_transitions(tree, mounted, &new_path, &event)?;
                self.hovered_path = new_path;
                if let Some(target) = hit_target {
                    event.widget_id = target;
                    dispatch::dispatch_event(tree, mounted, Event::Pointer(event))?;
                }
                Ok(())
            }
            PointerEventKind::Down => {
                self.pressed.clear();
                if let Some(target) = hit_target {
                    if let Some(t) = tree {
                        for id in ancestor_path_root_to_target(t, target) {
                            self.pressed.insert(id);
                        }
                    }
                    event.widget_id = target;
                    dispatch::dispatch_event(tree, mounted, Event::Pointer(event))?;
                }
                Ok(())
            }
            PointerEventKind::Up => {
                self.pressed.clear();
                if let Some(captor) = self.captures.remove(&event.pointer_id) {
                    event.widget_id = captor;
                    return dispatch::dispatch_event_direct(tree, mounted, Event::Pointer(event));
                }
                if let Some(target) = hit_target {
                    event.widget_id = target;
                    dispatch::dispatch_event(tree, mounted, Event::Pointer(event))?;
                }
                Ok(())
            }
            PointerEventKind::Cancel => {
                self.pressed.clear();
                if let Some(captor) = self.captures.remove(&event.pointer_id) {
                    event.widget_id = captor;
                    return dispatch::dispatch_event_direct(tree, mounted, Event::Pointer(event));
                }
                if let Some(target) = hit_target {
                    event.widget_id = target;
                    dispatch::dispatch_event(tree, mounted, Event::Pointer(event))?;
                }
                Ok(())
            }
            PointerEventKind::Enter | PointerEventKind::Leave => {
                if let Some(target) = hit_target {
                    event.widget_id = target;
                    dispatch::dispatch_event_direct(tree, mounted, Event::Pointer(event))?;
                }
                Ok(())
            }
            _ => {
                if let Some(target) = hit_target {
                    event.widget_id = target;
                    dispatch::dispatch_event(tree, mounted, Event::Pointer(event))?;
                }
                Ok(())
            }
        }
    }

    fn emit_hover_transitions(
        &self,
        tree: Option<&WidgetTree>,
        mounted: &WidgetMap<MountedEntry>,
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
                dispatch::dispatch_event_direct(tree, mounted, Event::Pointer(leave_evt))?;
            }
        }
        for &entering_id in &new_path[lcp..] {
            if tree.is_some_and(|t| t.get(entering_id).is_some()) {
                let enter_evt = PointerEvent {
                    widget_id: entering_id,
                    kind: PointerEventKind::Enter,
                    ..template.clone()
                };
                dispatch::dispatch_event_direct(tree, mounted, Event::Pointer(enter_evt))?;
            }
        }
        Ok(())
    }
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
