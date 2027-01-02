//! Dual-check (`mount_instance_id` + monotonic `event_sequence` / `sync_revision`) guards
//! protecting both `.native()` controls and GPU-drawn IME text bridges from out-of-order
//! asynchronous write-backs across remounts, focus changes, and background transitions
//! (ADR-0050 / ADR-0054).

use std::collections::{BTreeMap, BTreeSet};

use crate::types::WidgetId;

use super::{
    NativeControlDescriptor, NativeControlEvent, NativeControlEventEnvelope, NativeControlKind,
    NativeControlSnapshot,
};

/// Result of validating an inbound host callback against the active mount instance & sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlGuardDecision {
    Accept,
    RejectStaleMountInstance { expected: u64, actual: u64 },
    RejectUnmounted,
    RejectStaleSequence { latest: u64, actual: u64 },
}

impl ControlGuardDecision {
    pub const fn is_accepted(self) -> bool {
        matches!(self, Self::Accept)
    }
}

/// Decision computed by platform hosts when reconciling an outbound engine snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapshotApplyDecision {
    /// Snapshot belongs to an older mount instance or older sync revision; drop completely.
    DropStaleSnapshot,
    /// Snapshot starts a newer mount instance; recreate/reset local control and apply value.
    RemountAndApply,
    /// Same mount instance, but user edits are still in-flight; update geometry only, keep text.
    ApplyGeometryOnlySkipValue,
    /// Same mount instance and up-to-date; apply both geometry and value.
    ApplyFull,
}

/// Metadata for a control unmounted during reconciliation or background teardown so callers
/// can deterministically release any associated `EditLease`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnmountedControl {
    pub widget_id: WidgetId,
    pub mount_instance_id: u64,
    pub semantic_key: Option<String>,
}

#[derive(Debug, Clone)]
struct LiveSlot {
    mount_instance_id: u64,
    semantic_key: Option<String>,
    descriptor: NativeControlDescriptor,
    sync_revision: u64,
    last_inbound_sequence: u64,
}

/// Authoritative Rust-side dual-check guard for `.native()` controls.
///
/// Assigns a strictly monotonic `mount_instance_id` on every mount/remount (including when the
/// same `WidgetId` or `SemanticKey` unmounts and later remounts), tracks acknowledged
/// `event_sequence` (Fabric `mostRecentEventCount` semantics), bumps `sync_revision` on
/// external/Agent mutations, and rejects stale callbacks from superseded mount instances or
/// out-of-order sequences.
#[derive(Debug, Default, Clone)]
pub struct NativeControlGuard {
    next_mount_instance_id: u64,
    has_reconciled: bool,
    live: BTreeMap<u64, LiveSlot>,
    retired_widgets: BTreeSet<u64>,
    focused_widget: Option<WidgetId>,
}

impl NativeControlGuard {
    pub fn new() -> Self {
        Self::default()
    }

    fn alloc_mount_instance_id(&mut self, floor: u64) -> u64 {
        self.next_mount_instance_id = self
            .next_mount_instance_id
            .max(floor)
            .saturating_add(1)
            .max(1);
        self.next_mount_instance_id
    }

    /// Returns the active `mount_instance_id` for `widget_id`, if currently mounted.
    pub fn mount_instance_id(&self, widget_id: WidgetId) -> Option<u64> {
        self.live
            .get(&widget_id.as_u64())
            .map(|s| s.mount_instance_id)
    }

    /// Returns the latest accepted inbound `event_sequence` for `widget_id`, if mounted.
    pub fn last_event_sequence(&self, widget_id: WidgetId) -> Option<u64> {
        self.live
            .get(&widget_id.as_u64())
            .map(|s| s.last_inbound_sequence)
    }

    /// Returns the currently focused native control widget, if any.
    pub fn focused_widget(&self) -> Option<WidgetId> {
        self.focused_widget
    }

    /// Reconciles live snapshots exported by the engine, populating authoritative
    /// `mount_instance_id`, `sync_revision`, and acknowledged `event_sequence` on each snapshot.
    ///
    /// Returns every control that was unmounted or replaced so callers can release `EditLease`s.
    pub fn reconcile_snapshots(
        &mut self,
        snapshots: &mut [NativeControlSnapshot],
        mut semantic_key_of: impl FnMut(WidgetId) -> Option<String>,
    ) -> Vec<UnmountedControl> {
        self.has_reconciled = true;
        let desired_ids: BTreeSet<u64> = snapshots.iter().map(|s| s.id).collect();

        let mut unmounted = Vec::new();
        let removed_ids: Vec<u64> = self
            .live
            .keys()
            .copied()
            .filter(|id| !desired_ids.contains(id))
            .collect();
        for raw_id in removed_ids {
            let wid = WidgetId::new(raw_id);
            if let Some(slot) = self.live.remove(&raw_id) {
                self.retired_widgets.insert(raw_id);
                if self.focused_widget == Some(wid) {
                    self.focused_widget = None;
                }
                unmounted.push(UnmountedControl {
                    widget_id: wid,
                    mount_instance_id: slot.mount_instance_id,
                    semantic_key: slot.semantic_key,
                });
            }
        }

        for snap in snapshots.iter_mut() {
            let raw_id = snap.id;
            let wid = WidgetId::new(raw_id);
            let sem_key = semantic_key_of(wid);

            let needs_remount = self.live.get(&raw_id).is_some_and(|existing| {
                !existing.descriptor.kind.same_class(&snap.descriptor.kind)
                    || existing.semantic_key != sem_key
            });
            if needs_remount && let Some(old) = self.live.remove(&raw_id) {
                self.retired_widgets.insert(raw_id);
                if self.focused_widget == Some(wid) {
                    self.focused_widget = None;
                }
                unmounted.push(UnmountedControl {
                    widget_id: wid,
                    mount_instance_id: old.mount_instance_id,
                    semantic_key: old.semantic_key,
                });
            }

            if let Some(slot) = self.live.get_mut(&raw_id) {
                let content_changed = !descriptors_equivalent(&slot.descriptor, &snap.descriptor);
                if content_changed {
                    slot.sync_revision = slot
                        .sync_revision
                        .saturating_add(1)
                        .max(snap.descriptor.sync_revision);
                    slot.descriptor = snap.descriptor.clone();
                }
                snap.descriptor.mount_instance_id = slot.mount_instance_id;
                snap.descriptor.sync_revision = slot.sync_revision;
                snap.descriptor.event_sequence = slot.last_inbound_sequence;
            } else {
                self.retired_widgets.remove(&raw_id);
                let mount_id = self.alloc_mount_instance_id(snap.descriptor.mount_instance_id);
                let sync_rev = snap.descriptor.sync_revision.max(1);
                snap.descriptor.mount_instance_id = mount_id;
                snap.descriptor.sync_revision = sync_rev;
                snap.descriptor.event_sequence = 0;
                self.live.insert(
                    raw_id,
                    LiveSlot {
                        mount_instance_id: mount_id,
                        semantic_key: sem_key,
                        descriptor: snap.descriptor.clone(),
                        sync_revision: sync_rev,
                        last_inbound_sequence: 0,
                    },
                );
            }
        }

        unmounted
    }

    /// Validates an inbound host control event against the active mount instance & monotonic
    /// event sequence, mirroring accepted edits to prevent echo write-backs.
    pub fn validate_inbound(
        &mut self,
        envelope: &NativeControlEventEnvelope,
    ) -> ControlGuardDecision {
        let wid = envelope.event.widget_id();
        let raw_id = wid.as_u64();
        // Root broadcast events (widget_id == 0, e.g. app-shell tab routing) bypass per-control
        // mount-instance validation.
        if raw_id == 0 {
            return ControlGuardDecision::Accept;
        }

        let Some(slot) = self.live.get_mut(&raw_id) else {
            // If reconciliation has run (or caller explicitly stamped a mount_instance_id),
            // reject callbacks targeting unmounted or superseded widgets.
            if self.has_reconciled || envelope.mount_instance_id > 0 {
                return if envelope.mount_instance_id > 0 {
                    ControlGuardDecision::RejectStaleMountInstance {
                        expected: 0,
                        actual: envelope.mount_instance_id,
                    }
                } else {
                    ControlGuardDecision::RejectUnmounted
                };
            }
            return ControlGuardDecision::Accept;
        };

        if envelope.mount_instance_id > 0 && envelope.mount_instance_id != slot.mount_instance_id {
            return ControlGuardDecision::RejectStaleMountInstance {
                expected: slot.mount_instance_id,
                actual: envelope.mount_instance_id,
            };
        }

        let seq = envelope.effective_sequence();
        if seq > 0 && seq <= slot.last_inbound_sequence {
            return ControlGuardDecision::RejectStaleSequence {
                latest: slot.last_inbound_sequence,
                actual: seq,
            };
        }

        if seq > 0 {
            slot.last_inbound_sequence = seq;
        }
        apply_event_to_mirror(&mut slot.descriptor.kind, &envelope.event);
        match &envelope.event {
            NativeControlEvent::Focused { widget_id } => {
                self.focused_widget = Some(*widget_id);
            }
            NativeControlEvent::Blurred { widget_id }
                if self.focused_widget == Some(*widget_id) =>
            {
                self.focused_widget = None;
            }
            _ => {}
        }
        ControlGuardDecision::Accept
    }

    /// Invalidates all live mount instances (e.g. on background transition or host teardown) so
    /// any late callbacks emitted before suspension are dropped on resume.
    pub fn invalidate_all(&mut self) -> Vec<UnmountedControl> {
        self.focused_widget = None;
        let drained: Vec<(u64, LiveSlot)> = std::mem::take(&mut self.live).into_iter().collect();
        let mut out = Vec::with_capacity(drained.len());
        for (raw_id, slot) in drained {
            self.retired_widgets.insert(raw_id);
            out.push(UnmountedControl {
                widget_id: WidgetId::new(raw_id),
                mount_instance_id: slot.mount_instance_id,
                semantic_key: slot.semantic_key,
            });
        }
        out
    }

    /// Evaluates how a platform host should apply an incoming Rust snapshot for an existing
    /// mounted control entry.
    pub fn evaluate_host_snapshot(
        current_mount_id: u64,
        current_applied_sync_rev: u64,
        local_emitted_seq: u64,
        is_focused: bool,
        snap_mount_id: u64,
        snap_sync_rev: u64,
        snap_acked_seq: u64,
    ) -> SnapshotApplyDecision {
        if snap_mount_id > 0 && current_mount_id > 0 {
            if snap_mount_id < current_mount_id {
                return SnapshotApplyDecision::DropStaleSnapshot;
            }
            if snap_mount_id > current_mount_id {
                return SnapshotApplyDecision::RemountAndApply;
            }
        }
        if snap_sync_rev > 0 && snap_sync_rev < current_applied_sync_rev {
            return SnapshotApplyDecision::DropStaleSnapshot;
        }
        let has_unacked_local_edit = local_emitted_seq > 0
            && (snap_acked_seq < local_emitted_seq
                || (snap_acked_seq == 0 && snap_sync_rev <= local_emitted_seq));
        if is_focused && has_unacked_local_edit {
            SnapshotApplyDecision::ApplyGeometryOnlySkipValue
        } else {
            SnapshotApplyDecision::ApplyFull
        }
    }
}

/// Dual-check guard for GPU-drawn IME input bridges (`UITextInput`, `InputConnection`, `@kit.IMEKit`).
///
/// Allocates a new monotonic `mount_instance_id` whenever focus moves to another widget, blurs,
/// or suspends to background, and rejects stale callbacks from previous sessions or older
/// `event_sequence` numbers.
#[derive(Debug, Default, Clone)]
pub struct InputSequenceGuard {
    next_mount_instance_id: u64,
    focused_widget: Option<WidgetId>,
    active_mount_instance_id: u64,
    last_event_sequence: u64,
}

impl InputSequenceGuard {
    pub fn new() -> Self {
        Self::default()
    }

    /// Synchronizes focus state and returns the current active `mount_instance_id` (`0` unfocused).
    pub fn sync_focus(&mut self, focused_widget: Option<WidgetId>) -> u64 {
        if focused_widget != self.focused_widget {
            self.focused_widget = focused_widget;
            self.last_event_sequence = 0;
            if focused_widget.is_some() {
                self.next_mount_instance_id = self.next_mount_instance_id.saturating_add(1).max(1);
                self.active_mount_instance_id = self.next_mount_instance_id;
            } else {
                self.active_mount_instance_id = 0;
            }
        }
        self.active_mount_instance_id
    }

    pub const fn active_mount_instance_id(&self) -> u64 {
        self.active_mount_instance_id
    }

    pub const fn last_event_sequence(&self) -> u64 {
        self.last_event_sequence
    }

    /// Invalidates the current IME focus session (e.g. background transition or unmount).
    pub fn invalidate_session(&mut self) {
        self.focused_widget = None;
        self.active_mount_instance_id = 0;
        self.last_event_sequence = 0;
    }

    /// Validates an inbound IME mutation carrying optional `(mount_instance_id, event_sequence)`.
    pub fn validate_inbound(
        &mut self,
        current_focused: Option<WidgetId>,
        mount_instance_id: u64,
        event_sequence: u64,
    ) -> ControlGuardDecision {
        let active_id = self.sync_focus(current_focused);
        if active_id == 0 {
            return ControlGuardDecision::RejectUnmounted;
        }
        if mount_instance_id > 0 && mount_instance_id != active_id {
            return ControlGuardDecision::RejectStaleMountInstance {
                expected: active_id,
                actual: mount_instance_id,
            };
        }
        if event_sequence > 0 && event_sequence <= self.last_event_sequence {
            return ControlGuardDecision::RejectStaleSequence {
                latest: self.last_event_sequence,
                actual: event_sequence,
            };
        }
        if event_sequence > 0 {
            self.last_event_sequence = event_sequence;
        }
        ControlGuardDecision::Accept
    }
}

fn descriptors_equivalent(a: &NativeControlDescriptor, b: &NativeControlDescriptor) -> bool {
    a.kind == b.kind
        && (a.corner_radius - b.corner_radius).abs() < 1e-3
        && a.accent_color == b.accent_color
        && a.is_dark == b.is_dark
}

fn apply_event_to_mirror(kind: &mut NativeControlKind, event: &NativeControlEvent) {
    match event {
        NativeControlEvent::TextChanged { value, .. } => match kind {
            NativeControlKind::TextInput { value: v, .. }
            | NativeControlKind::TextArea { value: v, .. } => *v = value.clone(),
            _ => {}
        },
        NativeControlEvent::NumberChanged { value, .. } => {
            if let NativeControlKind::NumberInput { value: v, .. } = kind {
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
            } = kind
            {
                *y = *year;
                *m = *month;
                *d = *day;
            }
        }
        NativeControlEvent::SelectionChanged { value, .. } => {
            if let NativeControlKind::Select { selected_value, .. } = kind {
                *selected_value = value.clone();
            }
        }
        NativeControlEvent::SwitchToggled { checked, .. } => {
            if let NativeControlKind::Switch { checked: c, .. } = kind {
                *c = *checked;
            }
        }
        NativeControlEvent::Submitted { .. }
        | NativeControlEvent::Focused { .. }
        | NativeControlEvent::Blurred { .. } => {}
    }
}
