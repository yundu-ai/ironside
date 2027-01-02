// IronsideNativeIslandHost.ets
// Dual-mode HarmonyOS Native View Island coordinator & 6-control ArkUI `.native()` state model
// for Stack overlay views (`TextInput`, `TextArea`, `DatePicker`, `Select`, `Toggle`) alongside
// XComponent / OH_NativeBuffer external texture hooks (ADR-0011 / ADR-0035 §3 / ADR-0041).

import { NativeControlModel } from './IronsideNativeControlModel';
import { IronsideNativeControlStore } from './IronsideNativeControlStore';

export {
  NativeControlKindTag,
  NativeControlModel,
  NativeSelectOption,
} from './IronsideNativeControlModel';

export type IslandCompositionMode = 'overlay_host' | 'texture_backed';

export interface HarmonyIslandEntry {
  id: number;
  factoryKind: string;
  mode: IslandCompositionMode;
  x: number;
  y: number;
  width: number;
  height: number;
  cornerRadius: number;
  visible: boolean;
  occluded: boolean;
  externalTextureId?: number;
}

export class IronsideNativeIslandHost {
  private entries: Map<number, HarmonyIslandEntry> = new Map();
  private controlStore: IronsideNativeControlStore = new IronsideNativeControlStore();
  private registeredFactories: Set<string> = new Set();
  private focusedId: number | null = null;
  endInput: (() => void) | null = null;

  registerFactory(kind: string): boolean {
    const normalized = kind.trim().toLowerCase();
    if (
      normalized.length === 0 ||
      normalized.includes('webview') ||
      normalized.includes('web_view')
    ) {
      return false;
    }
    this.registeredFactories.add(kind);
    return true;
  }

  mount(entry: HarmonyIslandEntry): boolean {
    if (!this.registeredFactories.has(entry.factoryKind)) {
      return false;
    }
    const visible = entry.mode === 'overlay_host' && entry.visible && !entry.occluded;
    const mounted = this.cloneEntry(entry);
    mounted.visible = visible;
    this.entries.set(entry.id, mounted);
    return true;
  }

  private cloneEntry(entry: HarmonyIslandEntry): HarmonyIslandEntry {
    return {
      id: entry.id,
      factoryKind: entry.factoryKind,
      mode: entry.mode,
      x: entry.x,
      y: entry.y,
      width: entry.width,
      height: entry.height,
      cornerRadius: entry.cornerRadius,
      visible: entry.visible,
      occluded: entry.occluded,
      externalTextureId: entry.externalTextureId,
    };
  }

  syncFromEngineJson(rawJson: string | null): NativeControlModel[] {
    return this.controlStore.syncFromEngineJson(rawJson, this.focusedId, (): void => {
      this.releaseFocus();
    });
  }

  controlModels(): NativeControlModel[] {
    return this.controlStore.controlModels();
  }

  nextControlRevision(id: number): number {
    return this.controlStore.nextControlRevision(id);
  }

  buildTextChangedEvent(id: number, value: string): string {
    return this.controlStore.buildTextChangedEvent(id, value);
  }

  buildNumberChangedEvent(id: number, rawText: string): string | null {
    return this.controlStore.buildNumberChangedEvent(id, rawText);
  }

  buildDateChangedEvent(id: number, year: number, month: number, day: number): string {
    return this.controlStore.buildDateChangedEvent(id, year, month, day);
  }

  buildSelectionChangedEvent(id: number, value: string): string {
    return this.controlStore.buildSelectionChangedEvent(id, value);
  }

  buildSwitchToggledEvent(id: number, checked: boolean): string {
    return this.controlStore.buildSwitchToggledEvent(id, checked);
  }

  buildFocusEvent(id: number, focused: boolean): string {
    if (focused) {
      this.focusedId = id;
    } else if (this.focusedId === id) {
      this.releaseFocus();
    }
    return this.controlStore.buildFocusEvent(id, focused);
  }

  buildSubmitEvent(id: number, value: string): string {
    return this.controlStore.buildSubmitEvent(id, value);
  }

  updateGeometry(
    id: number,
    x: number,
    y: number,
    width: number,
    height: number,
    cornerRadius: number
  ): void {
    const existing = this.entries.get(id);
    if (!existing) {
      return;
    }
    existing.x = x;
    existing.y = y;
    existing.width = width;
    existing.height = height;
    existing.cornerRadius = cornerRadius;
  }

  attachExternalTexture(id: number, textureHandleId: number): void {
    const existing = this.entries.get(id);
    if (!existing) {
      return;
    }
    existing.externalTextureId = textureHandleId;
  }

  setOccluded(id: number, occluded: boolean): void {
    const existing = this.entries.get(id);
    if (existing) {
      if (occluded && this.focusedId === id) {
        this.releaseFocus();
      }
      const visible = existing.mode === 'overlay_host' && !occluded;
      existing.occluded = occluded;
      existing.visible = visible;
    }
    if (this.controlStore.hasControl(id)) {
      if (occluded && this.focusedId === id) {
        this.releaseFocus();
      }
      this.controlStore.setVisible(id, !occluded);
    }
  }

  focus(id: number): boolean {
    const existing = this.entries.get(id);
    if (existing && existing.visible) {
      this.focusedId = id;
      return true;
    }
    if (this.controlStore.isControlVisible(id)) {
      this.focusedId = id;
      return true;
    }
    return false;
  }

  private releaseFocus(): void {
    this.focusedId = null;
    this.endInput = null;
  }

  onGpuSurfaceTouch(): number | null {
    const prev = this.focusedId;
    const end = this.endInput;
    this.releaseFocus();
    end?.();
    return prev;
  }

  suspendBackground(): void {
    this.onGpuSurfaceTouch();
    this.entries.forEach((entry: HarmonyIslandEntry) => {
      entry.visible = false;
    });
    this.controlStore.hideAll();
  }

  unmount(id: number): void {
    if (this.focusedId === id) {
      this.releaseFocus();
    }
    this.entries.delete(id);
    this.controlStore.remove(id);
  }

  unmountAll(): void {
    this.releaseFocus();
    this.entries.clear();
    this.controlStore.clear();
  }

  snapshot(): HarmonyIslandEntry[] {
    return Array.from(this.entries.values());
  }
}
