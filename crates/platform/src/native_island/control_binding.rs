//! Unified 6-control Native Control Binding lifecycle, echo suppression, dual-check
//! (`mount_instance_id` + monotonic `event_sequence` / `sync_revision`) write-back guard, and
//! overlay occlusion coordination for [`super::NativeIslandManager`] (ADR-0041 / ADR-0050 / ADR-0054).

use std::collections::HashSet;

use ironside_core::geometry::Rect;
use ironside_core::native_control::{
    ControlGuardDecision, NativeControlDescriptor, NativeControlEvent, NativeControlEventEnvelope,
    NativeControlKind,
};
use ironside_core::types::WidgetId;

use super::{NativeIslandError, NativeIslandManager, NativeViewHost, is_occluded};

/// Desired state for a unified `.native()` control island synchronized to the OS host.
#[derive(Debug, Clone, PartialEq)]
pub struct NativeControlState {
    pub id: WidgetId,
    pub frame: Rect<f32>,
    pub visible: bool,
    pub descriptor: NativeControlDescriptor,
}

impl NativeControlState {
    pub fn new(id: WidgetId, frame: Rect<f32>, descriptor: NativeControlDescriptor) -> Self {
        Self {
            id,
            frame,
            visible: true,
            descriptor,
        }
    }

    pub fn with_visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct LiveNativeControl {
    pub(super) mount_instance_id: u64,
    pub(super) frame: Rect<f32>,
    pub(super) visible: bool,
    pub(super) descriptor: NativeControlDescriptor,
    pub(super) last_revision: u64,
    pub(super) last_event_sequence: u64,
}

impl<H: NativeViewHost> NativeIslandManager<H> {
    fn alloc_control_mount_id(&mut self, floor: u64) -> u64 {
        self.next_control_mount_id = self
            .next_control_mount_id
            .max(floor)
            .saturating_add(1)
            .max(1);
        self.next_control_mount_id
    }

    /// Returns the active monotonic `mount_instance_id` for a live `.native()` control.
    pub fn control_mount_instance_id(&self, id: WidgetId) -> Option<u64> {
        self.live_controls.get(&id).map(|c| c.mount_instance_id)
    }

    /// Returns the latest accepted inbound `event_sequence` for a live `.native()` control.
    pub fn control_last_event_sequence(&self, id: WidgetId) -> Option<u64> {
        self.live_controls.get(&id).map(|c| c.last_event_sequence)
    }

    /// Reconciles all 6 unified `.native()` control types with automatic overlay occlusion
    /// protection, monotonic `mount_instance_id` tracking, and `sync_revision` echo suppression
    /// (ADR-0041 / ADR-0054).
    pub fn sync_controls(
        &mut self,
        desired: &[NativeControlState],
        has_modal_overlay: bool,
        non_modal_overlay_rects: &[Rect<f32>],
    ) -> Result<(), NativeIslandError> {
        let desired_ids: HashSet<WidgetId> = desired.iter().map(|s| s.id).collect();
        let mut removed: Vec<WidgetId> = self
            .live_controls
            .keys()
            .copied()
            .filter(|id| !desired_ids.contains(id))
            .collect();
        removed.sort_by_key(|id| id.as_u64());
        for id in removed {
            self.live_controls.remove(&id);
            if self.native_focused == Some(id) {
                self.native_focused = None;
            }
            self.host.destroy_native_control(id);
        }

        let mut first_err: Option<NativeIslandError> = None;
        for spec in desired {
            let occluded = is_occluded(spec.frame, has_modal_overlay, non_modal_overlay_rects);
            let effective_visible = spec.visible && !occluded;

            if let Some(live) = self.live_controls.get(&spec.id) {
                let incoming_mount = spec.descriptor.mount_instance_id;
                if incoming_mount > 0 && incoming_mount < live.mount_instance_id {
                    // Drop stale outbound snapshot targeting a retired mount instance.
                    continue;
                }
                let kind_changed = !live.descriptor.kind.same_class(&spec.descriptor.kind);
                let remounted = incoming_mount > live.mount_instance_id;
                if kind_changed || remounted {
                    self.live_controls.remove(&spec.id);
                    if self.native_focused == Some(spec.id) {
                        self.native_focused = None;
                    }
                    self.host.destroy_native_control(spec.id);
                }
            }

            if !self.live_controls.contains_key(&spec.id) {
                let mount_id = if spec.descriptor.mount_instance_id > self.next_control_mount_id {
                    self.next_control_mount_id = spec.descriptor.mount_instance_id;
                    spec.descriptor.mount_instance_id
                } else {
                    self.alloc_control_mount_id(spec.descriptor.mount_instance_id)
                };
                let rev = spec.descriptor.sync_revision.max(1);
                let mut desc = spec.descriptor.clone();
                desc.sync_revision = rev;
                desc.mount_instance_id = mount_id;
                desc.event_sequence = 0;
                let effective = NativeControlState {
                    id: spec.id,
                    frame: spec.frame,
                    visible: effective_visible,
                    descriptor: desc.clone(),
                };
                match self.host.upsert_native_control(&effective) {
                    Ok(()) => {
                        self.live_controls.insert(
                            spec.id,
                            LiveNativeControl {
                                mount_instance_id: mount_id,
                                frame: spec.frame,
                                visible: effective_visible,
                                descriptor: desc,
                                last_revision: rev,
                                last_event_sequence: 0,
                            },
                        );
                    }
                    Err(err) => {
                        if first_err.is_none() {
                            first_err = Some(err);
                        }
                    }
                }
            } else if let Some(entry) = self.live_controls.get_mut(&spec.id) {
                let becoming_hidden = entry.visible && !effective_visible;
                let frame_changed = entry.frame != spec.frame;
                let visible_changed = entry.visible != effective_visible;
                let content_changed = !descriptors_equivalent(&entry.descriptor, &spec.descriptor);

                if !frame_changed && !visible_changed && !content_changed {
                    continue;
                }

                if becoming_hidden && self.native_focused == Some(spec.id) {
                    self.native_focused = None;
                    self.host.blur(spec.id);
                }

                let next_rev = if content_changed {
                    entry
                        .last_revision
                        .saturating_add(1)
                        .max(spec.descriptor.sync_revision)
                } else {
                    entry.last_revision
                };

                let mut desc = spec.descriptor.clone();
                desc.sync_revision = next_rev;
                desc.mount_instance_id = entry.mount_instance_id;
                desc.event_sequence = entry.last_event_sequence;
                let effective = NativeControlState {
                    id: spec.id,
                    frame: spec.frame,
                    visible: effective_visible,
                    descriptor: desc.clone(),
                };
                match self.host.upsert_native_control(&effective) {
                    Ok(()) => {
                        entry.frame = spec.frame;
                        entry.visible = effective_visible;
                        entry.descriptor = desc;
                        entry.last_revision = next_rev;
                    }
                    Err(err) => {
                        if first_err.is_none() {
                            first_err = Some(err);
                        }
                    }
                }
            }
        }

        match first_err {
            Some(err) => Err(err),
            None => Ok(()),
        }
    }

    /// Validates and mirrors a single guarded control event envelope, dropping callbacks from
    /// unmounted/superseded `mount_instance_id`s or out-of-order `event_sequence`s.
    pub fn accept_guarded_control_event(
        &mut self,
        envelope: &NativeControlEventEnvelope,
    ) -> ControlGuardDecision {
        let wid = envelope.event.widget_id();
        let is_legacy_island = self.live.contains_key(&wid) || self.live_custom.contains_key(&wid);

        let Some(live) = self.live_controls.get_mut(&wid) else {
            if is_legacy_island && envelope.mount_instance_id == 0 {
                match &envelope.event {
                    NativeControlEvent::Focused { widget_id } => {
                        self.native_focused = Some(*widget_id);
                    }
                    NativeControlEvent::Blurred { widget_id }
                        if self.native_focused == Some(*widget_id) =>
                    {
                        self.native_focused = None;
                    }
                    _ => {}
                }
                return ControlGuardDecision::Accept;
            }
            return if envelope.mount_instance_id > 0 {
                ControlGuardDecision::RejectStaleMountInstance {
                    expected: 0,
                    actual: envelope.mount_instance_id,
                }
            } else {
                ControlGuardDecision::RejectUnmounted
            };
        };

        if envelope.mount_instance_id > 0 && envelope.mount_instance_id != live.mount_instance_id {
            return ControlGuardDecision::RejectStaleMountInstance {
                expected: live.mount_instance_id,
                actual: envelope.mount_instance_id,
            };
        }

        let seq = envelope.effective_sequence();
        if seq > 0 && seq <= live.last_event_sequence {
            return ControlGuardDecision::RejectStaleSequence {
                latest: live.last_event_sequence,
                actual: seq,
            };
        }
        if seq > 0 {
            live.last_event_sequence = seq;
            live.last_revision = live.last_revision.max(seq);
            live.descriptor.event_sequence = seq;
        }

        match &envelope.event {
            NativeControlEvent::Focused { widget_id } => {
                self.native_focused = Some(*widget_id);
            }
            NativeControlEvent::Blurred { widget_id } => {
                if self.native_focused == Some(*widget_id) {
                    self.native_focused = None;
                }
            }
            NativeControlEvent::TextChanged { value, .. } => match &mut live.descriptor.kind {
                NativeControlKind::TextInput { value: v, .. }
                | NativeControlKind::TextArea { value: v, .. } => {
                    *v = value.clone();
                }
                _ => {}
            },
            NativeControlEvent::NumberChanged { value, .. } => {
                if let NativeControlKind::NumberInput { value: v, .. } = &mut live.descriptor.kind {
                    *v = *value;
                }
            }
            NativeControlEvent::DateChanged {
                year, month, day, ..
            } => {
                if let NativeControlKind::DatePicker {
                    year: y,
                    month: m,
                    day: d,
                    ..
                } = &mut live.descriptor.kind
                {
                    *y = *year;
                    *m = *month;
                    *d = *day;
                }
            }
            NativeControlEvent::SelectionChanged { value, .. } => {
                if let NativeControlKind::Select { selected_value, .. } = &mut live.descriptor.kind
                {
                    *selected_value = value.clone();
                }
            }
            NativeControlEvent::SwitchToggled { checked, .. } => {
                if let NativeControlKind::Switch { checked: c, .. } = &mut live.descriptor.kind {
                    *c = *checked;
                }
            }
            NativeControlEvent::Submitted { .. } => {}
        }

        ControlGuardDecision::Accept
    }

    /// Processes a batch of guarded control event envelopes, returning only accepted events.
    pub fn process_guarded_control_events(
        &mut self,
        envelopes: Vec<NativeControlEventEnvelope>,
    ) -> Vec<NativeControlEvent> {
        let mut out = Vec::with_capacity(envelopes.len());
        for env in envelopes {
            if self.accept_guarded_control_event(&env).is_accepted() {
                out.push(env.event);
            }
        }
        out
    }

    /// Drains inbound events from unified `.native()` controls, enforces monotonic sequence and
    /// liveness guards, updates local mirrors for loop-free echo suppression, updates focus
    /// ownership, and returns accepted events to dispatch to Rust widgets.
    pub fn process_control_events(&mut self) -> Vec<NativeControlEvent> {
        let events = self.host.drain_control_events();
        let mut out = Vec::with_capacity(events.len());
        for ev in events {
            let env = NativeControlEventEnvelope::new(ev, 0, 0);
            if self.accept_guarded_control_event(&env).is_accepted() {
                out.push(env.event);
            }
        }
        out
    }

    pub fn live_control_count(&self) -> usize {
        self.live_controls.len()
    }
}

fn descriptors_equivalent(a: &NativeControlDescriptor, b: &NativeControlDescriptor) -> bool {
    a.kind == b.kind
        && (a.corner_radius - b.corner_radius).abs() < 1e-3
        && a.accent_color == b.accent_color
        && a.is_dark == b.is_dark
}
