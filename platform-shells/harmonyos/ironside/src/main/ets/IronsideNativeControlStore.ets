// Reconciliation and dual-check (`mount_instance_id` + monotonic `event_sequence`/`sync_revision`)
// event JSON builder for `.native()` ArkUI control models (ADR-0041 / ADR-0050 / ADR-0054).

import {
  NativeControlKindTag,
  NativeControlModel,
  RawControlSnapshotDto,
} from './IronsideNativeControlModel';

export class IronsideNativeControlStore {
  private controls: Map<number, NativeControlModel> = new Map();
  private lastEmittedRevisions: Map<number, number> = new Map();
  private lastAppliedSyncRevisions: Map<number, number> = new Map();
  private retiredMountInstances: Map<number, number> = new Map();
  private localMountCounter: number = 0;

  private allocLocalMountId(floor: number): number {
    this.localMountCounter = Math.max(this.localMountCounter, floor) + 1;
    return this.localMountCounter;
  }

  private retireMountInstance(id: number, mountId: number): void {
    if (mountId > 0) {
      const prevRetired = this.retiredMountInstances.get(id) ?? 0;
      if (mountId > prevRetired) {
        this.retiredMountInstances.set(id, mountId);
      }
    }
  }

  /**
   * Reconciles all 6 `.native()` ArkUI control models from `exportNativeControlsJson()`.
   * Enforces dual-check (`mount_instance_id` + monotonic `event_sequence`/`sync_revision`)
   * protection against stale write-backs and clips occluded views.
   */
  syncFromEngineJson(
    rawJson: string | null,
    focusedId: number | null,
    releaseFocus: () => void
  ): NativeControlModel[] {
    if (!rawJson) {
      return this.controlModels();
    }
    let parsed: RawControlSnapshotDto[];
    try {
      parsed = JSON.parse(rawJson) as RawControlSnapshotDto[];
    } catch {
      return this.controlModels();
    }
    if (!Array.isArray(parsed)) {
      return this.controlModels();
    }
    let activeFocusedId: number | null = focusedId;
    const liveIds: Set<number> = new Set();
    for (const snap of parsed) {
      const rawKind = snap.descriptor?.kind?.kind;
      if (!this.isSupportedControlKind(rawKind)) {
        continue;
      }
      const kindTag = rawKind as NativeControlKindTag;
      const incomingMount = snap.descriptor.mount_instance_id ?? 0;
      const syncRev = snap.descriptor.sync_revision ?? 0;
      const ackedSeq = snap.descriptor.event_sequence ?? 0;
      const prev = this.controls.get(snap.id);

      // Drop late snapshots targeting a retired or older mount instance.
      if (prev !== undefined && incomingMount > 0 && incomingMount < prev.mountInstanceId) {
        liveIds.add(snap.id);
        continue;
      }
      if (prev === undefined && incomingMount > 0) {
        const retired = this.retiredMountInstances.get(snap.id) ?? 0;
        if (incomingMount <= retired) {
          continue;
        }
      }

      liveIds.add(snap.id);
      const k = snap.descriptor.kind;
      const nextReturnKey = k.return_key ?? 'default';

      // Guard against WidgetId reuse across tab/screen transitions or explicit remounts:
      // never carry stale text, focus, or revision state into a different control instance.
      const sameIdentity = prev !== undefined
        && prev.kind === kindTag
        && prev.returnKey === nextReturnKey
        && (incomingMount === 0 || incomingMount === prev.mountInstanceId);

      if (sameIdentity) {
        const lastApplied = this.lastAppliedSyncRevisions.get(snap.id) ?? 0;
        if (syncRev > 0 && syncRev < lastApplied) {
          continue;
        }
      } else {
        if (prev !== undefined) {
          this.retireMountInstance(snap.id, prev.mountInstanceId);
        }
        if (activeFocusedId === snap.id) {
          activeFocusedId = null;
          releaseFocus();
        }
        this.lastEmittedRevisions.delete(snap.id);
        this.lastAppliedSyncRevisions.delete(snap.id);
      }

      const emitted = sameIdentity ? (this.lastEmittedRevisions.get(snap.id) ?? 0) : 0;
      const hasUnackedLocalEdit = sameIdentity && emitted > 0 && (
        ackedSeq < emitted || (ackedSeq === 0 && syncRev <= emitted)
      );
      const skipTextEcho = activeFocusedId === snap.id && hasUnackedLocalEdit;
      const skipDiscreteEcho = hasUnackedLocalEdit;

      let visible = snap.visible;
      let clipX = snap.x;
      let clipY = snap.y;
      let clipW = Math.max(1, snap.width);
      let clipH = Math.max(1, snap.height);
      if (
        snap.clip_x !== undefined &&
        snap.clip_x !== null &&
        snap.clip_y !== undefined &&
        snap.clip_y !== null &&
        snap.clip_width !== undefined &&
        snap.clip_width !== null &&
        snap.clip_height !== undefined &&
        snap.clip_height !== null
      ) {
        // ArkUI hit-tests the wrapper too. Its bounds must be the intersection,
        // not the entire scroll viewport surrounding the native editor.
        clipX = Math.max(snap.x, snap.clip_x);
        clipY = Math.max(snap.y, snap.clip_y);
        const right = Math.min(snap.x + snap.width, snap.clip_x + snap.clip_width);
        const bottom = Math.min(snap.y + snap.height, snap.clip_y + snap.clip_height);
        clipW = Math.max(0, right - clipX);
        clipH = Math.max(0, bottom - clipY);
        visible = visible && clipW >= 1 && clipH >= 1;
      }
      if (!visible && activeFocusedId === snap.id) {
        activeFocusedId = null;
        releaseFocus();
      }

      const rawTextVal = typeof k.value === 'string' ? k.value : '';
      const rawNumVal = typeof k.value === 'number' ? k.value : (prev?.numValue ?? 0);
      const precision = k.precision ?? 0;

      // Mutate existing @Observed instance in-place so ArkUI @ObjectLink children update
      // geometry/clip/visibility every scroll frame without destroying IME focus.
      const model: NativeControlModel = sameIdentity ? prev! : new NativeControlModel();
      if (!sameIdentity) {
        if (incomingMount > 0) {
          this.localMountCounter = Math.max(this.localMountCounter, incomingMount);
          model.mountInstanceId = incomingMount;
        } else {
          model.mountInstanceId = this.allocLocalMountId(this.retiredMountInstances.get(snap.id) ?? 0);
        }
      }
      model.id = snap.id;
      model.eventSequence = ackedSeq;
      model.kind = kindTag;
      model.x = snap.x;
      model.y = snap.y;
      model.width = Math.max(1, snap.width);
      model.height = Math.max(1, snap.height);
      model.clipX = clipX;
      model.clipY = clipY;
      model.clipWidth = clipW;
      model.clipHeight = clipH;
      model.cornerRadius = snap.descriptor.corner_radius ?? 8;
      model.visible = visible;
      model.disabled = k.disabled ?? false;
      model.isDark = snap.descriptor.is_dark ?? false;
      model.syncRevision = syncRev;
      if (!skipTextEcho) {
        model.textValue = kindTag === 'number_input' ? rawNumVal.toFixed(precision) : rawTextVal;
        model.numValue = rawNumVal;
      }
      model.placeholder = k.placeholder ?? '';
      model.keyboard = k.keyboard ?? 'default';
      model.returnKey = nextReturnKey;
      model.minVal = k.min ?? 0;
      model.maxVal = k.max ?? 100;
      model.stepVal = k.step ?? 1;
      model.precision = precision;
      if (!skipDiscreteEcho) {
        model.year = k.year ?? prev?.year ?? 2026;
        model.month = k.month ?? prev?.month ?? 1;
        model.day = k.day ?? prev?.day ?? 1;
        model.selectedValue = k.selected_value ?? '';
        model.checked = k.checked ?? false;
      }
      model.mode = k.mode ?? 'date';
      model.options = Array.isArray(k.options) ? k.options : [];
      model.label = k.label ?? '';
      this.controls.set(snap.id, model);
      this.lastAppliedSyncRevisions.set(
        snap.id,
        Math.max(this.lastAppliedSyncRevisions.get(snap.id) ?? 0, syncRev)
      );
    }

    for (const existingId of Array.from(this.controls.keys())) {
      if (!liveIds.has(existingId)) {
        const old = this.controls.get(existingId);
        if (old) {
          this.retireMountInstance(existingId, old.mountInstanceId);
        }
        if (activeFocusedId === existingId) {
          activeFocusedId = null;
          releaseFocus();
        }
        this.controls.delete(existingId);
        this.lastEmittedRevisions.delete(existingId);
        this.lastAppliedSyncRevisions.delete(existingId);
      }
    }
    return this.controlModels();
  }

  controlModels(): NativeControlModel[] {
    return Array.from(this.controls.values());
  }

  mountInstanceId(id: number): number {
    return this.controls.get(id)?.mountInstanceId ?? (this.retiredMountInstances.get(id) ?? 0);
  }

  nextControlRevision(id: number): number {
    const next = (this.lastEmittedRevisions.get(id) ?? 0) + 1;
    this.lastEmittedRevisions.set(id, next);
    return next;
  }

  buildTextChangedEvent(id: number, value: string): string {
    const existing = this.controls.get(id);
    if (existing) {
      existing.textValue = value;
    }
    const seq = this.nextControlRevision(id);
    return JSON.stringify({
      event: 'text_changed',
      widget_id: id,
      value,
      revision: seq,
      mount_instance_id: this.mountInstanceId(id),
      event_sequence: seq,
    });
  }

  buildNumberChangedEvent(id: number, rawText: string): string | null {
    const parsed = Number(rawText);
    if (!Number.isFinite(parsed)) {
      return null;
    }
    const existing = this.controls.get(id);
    if (!existing) {
      return null;
    }
    const minVal = existing.minVal;
    const maxVal = existing.maxVal;
    const clamped = Math.max(minVal, Math.min(maxVal, parsed));
    existing.numValue = clamped;
    existing.textValue = rawText;
    const seq = this.nextControlRevision(id);
    return JSON.stringify({
      event: 'number_changed',
      widget_id: id,
      value: clamped,
      revision: seq,
      mount_instance_id: existing.mountInstanceId,
      event_sequence: seq,
    });
  }

  buildDateChangedEvent(id: number, year: number, month: number, day: number): string {
    const existing = this.controls.get(id);
    if (existing) {
      existing.year = year;
      existing.month = month;
      existing.day = day;
    }
    const seq = this.nextControlRevision(id);
    return JSON.stringify({
      event: 'date_changed',
      widget_id: id,
      year,
      month,
      day,
      revision: seq,
      mount_instance_id: this.mountInstanceId(id),
      event_sequence: seq,
    });
  }

  buildSelectionChangedEvent(id: number, value: string): string {
    const existing = this.controls.get(id);
    if (existing) {
      existing.selectedValue = value;
    }
    const seq = this.nextControlRevision(id);
    return JSON.stringify({
      event: 'selection_changed',
      widget_id: id,
      value,
      revision: seq,
      mount_instance_id: this.mountInstanceId(id),
      event_sequence: seq,
    });
  }

  buildSwitchToggledEvent(id: number, checked: boolean): string {
    const existing = this.controls.get(id);
    if (existing) {
      existing.checked = checked;
    }
    const seq = this.nextControlRevision(id);
    return JSON.stringify({
      event: 'switch_toggled',
      widget_id: id,
      checked,
      revision: seq,
      mount_instance_id: this.mountInstanceId(id),
      event_sequence: seq,
    });
  }

  buildFocusEvent(id: number, focused: boolean): string {
    const seq = this.nextControlRevision(id);
    return JSON.stringify({
      event: focused ? 'focused' : 'blurred',
      widget_id: id,
      mount_instance_id: this.mountInstanceId(id),
      event_sequence: seq,
    });
  }

  buildSubmitEvent(id: number, value: string): string {
    const existing = this.controls.get(id);
    if (existing) {
      existing.textValue = value;
    }
    const seq = this.nextControlRevision(id);
    return JSON.stringify({
      event: 'submitted',
      widget_id: id,
      value,
      mount_instance_id: this.mountInstanceId(id),
      event_sequence: seq,
    });
  }

  private isSupportedControlKind(kind: string | undefined): boolean {
    return kind === 'text_input' ||
      kind === 'number_input' ||
      kind === 'text_area' ||
      kind === 'date_picker' ||
      kind === 'select' ||
      kind === 'switch';
  }

  hasControl(id: number): boolean {
    return this.controls.has(id);
  }

  isControlVisible(id: number): boolean {
    const ctrl = this.controls.get(id);
    return ctrl !== undefined && ctrl.visible;
  }

  setVisible(id: number, visible: boolean): void {
    const ctrl = this.controls.get(id);
    if (ctrl) {
      ctrl.visible = visible;
    }
  }

  hideAll(): void {
    this.controls.forEach((ctrl: NativeControlModel) => {
      ctrl.visible = false;
    });
  }

  remove(id: number): void {
    const old = this.controls.get(id);
    if (old) {
      this.retireMountInstance(id, old.mountInstanceId);
    }
    this.controls.delete(id);
    this.lastEmittedRevisions.delete(id);
    this.lastAppliedSyncRevisions.delete(id);
  }

  clear(): void {
    this.controls.forEach((ctrl: NativeControlModel, id: number) => {
      this.retireMountInstance(id, ctrl.mountInstanceId);
    });
    this.controls.clear();
    this.lastEmittedRevisions.clear();
    this.lastAppliedSyncRevisions.clear();
  }
}
