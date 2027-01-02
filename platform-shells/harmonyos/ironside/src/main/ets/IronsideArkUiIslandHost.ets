// IronsideArkUiIslandHost.ets
// Coordinator and event bridge for real ArkUI page/component Native Islands overlaying
// Ironside content (ADR-0048 decision 4). Keeps zero ArkWeb/DOM dependency and maps typed
// ArkUI island events onto existing engine control-plane / accessibility entry points.

export interface ArkUiIslandRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface ArkUiIslandEntry {
  id: string;
  rect: ArkUiIslandRect;
  visible: boolean;
  suspended: boolean;
  focused: boolean;
}

export interface ArkUiIslandEvent {
  islandId: string;
  kind: string;
  action: string;
  value?: string;
  checked?: boolean;
  widgetId?: number;
  targetKey?: string;
  source: string;
}

export class IronsideArkUiIslandHost {
  private entries: Map<string, ArkUiIslandEntry> = new Map();
  private focusedId: string | null = null;
  private eventRevision: number = 0;
  private suspendedVisible: Set<string> = new Set();

  register(id: string, rect: ArkUiIslandRect): boolean {
    const normalized = id.trim();
    if (normalized.length === 0 || rect.width <= 0 || rect.height <= 0) {
      return false;
    }
    const existing = this.entries.get(normalized);
    if (existing) {
      existing.rect = this.cloneRect(rect);
      return true;
    }
    this.entries.set(normalized, {
      id: normalized,
      rect: this.cloneRect(rect),
      visible: false,
      suspended: false,
      focused: false,
    });
    return true;
  }

  isRegistered(id: string): boolean {
    return this.entries.has(id);
  }

  rectFor(id: string): ArkUiIslandRect | null {
    const entry = this.entries.get(id);
    return entry ? this.cloneRect(entry.rect) : null;
  }

  setRect(id: string, rect: ArkUiIslandRect): boolean {
    const entry = this.entries.get(id);
    if (!entry || rect.width <= 0 || rect.height <= 0) {
      return false;
    }
    entry.rect = this.cloneRect(rect);
    return true;
  }

  isVisible(id: string): boolean {
    const entry = this.entries.get(id);
    return entry !== undefined && entry.visible;
  }

  show(id: string): boolean {
    const entry = this.entries.get(id);
    if (!entry || entry.suspended) {
      return false;
    }
    entry.visible = true;
    return true;
  }

  hide(id: string): boolean {
    const entry = this.entries.get(id);
    if (!entry) {
      return false;
    }
    entry.visible = false;
    this.suspendedVisible.delete(id);
    if (this.focusedId === id) {
      this.clearFocus(entry);
    }
    return true;
  }

  toggle(id: string): boolean {
    const entry = this.entries.get(id);
    if (!entry) {
      return false;
    }
    return entry.visible ? this.hide(id) : this.show(id);
  }

  focus(id: string): boolean {
    const entry = this.entries.get(id);
    if (!entry || !entry.visible || entry.suspended) {
      return false;
    }
    if (this.focusedId !== null && this.focusedId !== id) {
      const previous = this.entries.get(this.focusedId);
      if (previous) {
        previous.focused = false;
      }
    }
    entry.focused = true;
    this.focusedId = id;
    return true;
  }

  blur(id: string): boolean {
    const entry = this.entries.get(id);
    if (!entry) {
      return false;
    }
    if (this.focusedId === id) {
      this.clearFocus(entry);
    }
    return true;
  }

  focused(): string | null {
    return this.focusedId;
  }

  isFocused(id: string): boolean {
    return this.focusedId === id;
  }

  /** Clears ArkUI island focus when the user touches the underlying GPU surface. */
  onGpuSurfaceTouch(): string | null {
    const previous = this.focusedId;
    if (previous !== null) {
      const entry = this.entries.get(previous);
      if (entry) {
        this.clearFocus(entry);
      }
    }
    return previous;
  }

  /** Hides visible islands while preserving the set to restore on foreground resume. */
  suspendBackground(): void {
    this.entries.forEach((entry: ArkUiIslandEntry) => {
      if (entry.visible) {
        this.suspendedVisible.add(entry.id);
      }
      entry.visible = false;
      entry.suspended = true;
      entry.focused = false;
    });
    this.focusedId = null;
  }

  /** Restores islands that were visible before backgrounding and returns whether any resumed. */
  resumeForeground(): boolean {
    if (this.suspendedVisible.size === 0) {
      this.entries.forEach((entry: ArkUiIslandEntry) => {
        entry.suspended = false;
      });
      return false;
    }
    this.suspendedVisible.forEach((id: string) => {
      const entry = this.entries.get(id);
      if (entry) {
        entry.suspended = false;
        entry.visible = true;
      }
    });
    this.suspendedVisible.clear();
    return true;
  }

  unmount(id: string): void {
    const entry = this.entries.get(id);
    if (entry && this.focusedId === id) {
      this.clearFocus(entry);
    }
    this.suspendedVisible.delete(id);
    this.entries.delete(id);
  }

  unmountAll(): void {
    this.entries.forEach((entry: ArkUiIslandEntry) => {
      entry.visible = false;
      entry.focused = false;
    });
    this.entries.clear();
    this.suspendedVisible.clear();
    this.focusedId = null;
  }

  snapshot(): ArkUiIslandEntry[] {
    const out: ArkUiIslandEntry[] = [];
    this.entries.forEach((entry: ArkUiIslandEntry) => {
      out.push(this.cloneEntry(entry));
    });
    return out;
  }

  nextEventRevision(): number {
    this.eventRevision += 1;
    return this.eventRevision;
  }

  /**
   * Serializes standard ArkUI island control events into existing Ironside `.native()`
   * NativeControlEvent JSON for dispatchNativeControlEventJson. Returns null for local-only
   * events (focus/blur/filter/accessibility actions).
   */
  buildNativeControlEventJson(event: ArkUiIslandEvent): string | null {
    const widgetId = event.widgetId ?? 0;
    if (event.kind === 'selection_changed' && event.value !== undefined) {
      return JSON.stringify({
        event: 'selection_changed',
        widget_id: widgetId,
        value: event.value,
        revision: this.nextEventRevision(),
      });
    }
    if (event.kind === 'switch_toggled' && event.checked !== undefined) {
      return JSON.stringify({
        event: 'switch_toggled',
        widget_id: widgetId,
        checked: event.checked,
        revision: this.nextEventRevision(),
      });
    }
    if (event.kind === 'text_changed' && event.value !== undefined) {
      return JSON.stringify({
        event: 'text_changed',
        widget_id: widgetId,
        value: event.value,
        revision: this.nextEventRevision(),
      });
    }
    return null;
  }

  /**
   * Serializes ArkUI accessibility actions into Ironside A11yActionRequestDto JSON for
   * dispatchA11yActionJson so assistive activation goes through AgentKernel governance.
   */
  buildA11yActionJson(event: ArkUiIslandEvent): string | null {
    if (event.kind === 'a11y_action' && event.targetKey !== undefined && event.targetKey.length > 0) {
      const action = event.action.length > 0 ? event.action : 'click';
      return JSON.stringify({
        target_key: event.targetKey,
        action,
      });
    }
    return null;
  }

  describeEvent(event: ArkUiIslandEvent): string {
    const detail = event.value ?? event.targetKey ?? event.action;
    return `${event.kind}:${detail}`;
  }

  private clearFocus(entry: ArkUiIslandEntry): void {
    entry.focused = false;
    if (this.focusedId === entry.id) {
      this.focusedId = null;
    }
  }

  private cloneRect(rect: ArkUiIslandRect): ArkUiIslandRect {
    return {
      x: rect.x,
      y: rect.y,
      width: rect.width,
      height: rect.height,
    };
  }

  private cloneEntry(entry: ArkUiIslandEntry): ArkUiIslandEntry {
    return {
      id: entry.id,
      rect: this.cloneRect(entry.rect),
      visible: entry.visible,
      suspended: entry.suspended,
      focused: entry.focused,
    };
  }
}
