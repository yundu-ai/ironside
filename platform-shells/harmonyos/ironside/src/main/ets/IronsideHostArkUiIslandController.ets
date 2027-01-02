// IronsideHostArkUiIslandController.ets
// Generic lifecycle & event coordinator for ArkUI Native Islands hosted by IronsideHostView
// (ADR-0048 decision 4). Strictly application-agnostic (zero business app hardcoding).

import { display } from '@kit.ArkUI';
import { hilog } from '@kit.PerformanceAnalysisKit';
import ironsideNative from 'libironside_napi.so';
import {
  ArkUiIslandEvent,
  ArkUiIslandRect,
  IronsideArkUiIslandHost,
} from './IronsideArkUiIslandHost';

const ARKUI_ISLAND_LOG_DOMAIN = 0x0000;
const ARKUI_ISLAND_LOG_TAG = 'IronsideArkUiIsland';

export interface ArkUiIslandRuntimeCallbacks {
  clearArkUiFocus: () => void;
  requestGpuSurfaceFocus: () => void;
  dispatchNativeControlEvent: (eventJson: string) => number;
  dispatchA11yActionJson: (actionJson: string) => number;
  scheduleRender: () => void;
  onEventHandled?: (event: ArkUiIslandEvent, rc: number) => void;
}

export class IronsideHostArkUiIslandController {
  private readonly host: IronsideArkUiIslandHost = new IronsideArkUiIslandHost();
  private islandId: string = 'arkui-island';
  open: boolean = false;
  focused: boolean = false;
  mountGeneration: number = 0;
  statusText: string = 'idle';
  rect: ArkUiIslandRect = { x: 24, y: 64, width: 392, height: 456 };

  configure(islandId: string): void {
    const trimmed = islandId.trim();
    this.islandId = trimmed.length > 0 ? trimmed : 'arkui-island';
    this.rect = this.computeDefaultRect();
    this.host.register(this.islandId, this.rect);
  }

  activeIslandId(): string {
    return this.islandId;
  }

  setOpen(open: boolean, reason: string, callbacks: ArkUiIslandRuntimeCallbacks): boolean {
    if (open === this.open) {
      return false;
    }
    const wasFocused = this.focused;
    if (open) {
      this.host.show(this.islandId);
    } else {
      this.host.hide(this.islandId);
      this.focused = false;
    }
    this.open = open;
    this.log(`open=${open ? '1' : '0'} reason=${reason}`);
    if (!open && wasFocused) {
      callbacks.requestGpuSurfaceFocus();
    }
    return true;
  }

  handleLifecycle(phase: string): void {
    if (phase === 'mounted') {
      this.mountGeneration += 1;
    }
    this.log(`lifecycle=${phase} mount=${this.mountGeneration}`);
  }

  handleFocusChanged(focused: boolean): void {
    if (focused) {
      this.host.focus(this.islandId);
      this.focused = true;
    } else {
      this.host.blur(this.islandId);
      this.focused = false;
    }
    this.log(`frame_focus=${focused ? '1' : '0'}`);
  }

  onGpuSurfaceTouch(): boolean {
    const released = this.host.onGpuSurfaceTouch() !== null;
    if (released) {
      this.focused = false;
    }
    return released;
  }

  suspendBackground(reason: string, callbacks: ArkUiIslandRuntimeCallbacks): void {
    const wasVisible = this.host.isVisible(this.islandId);
    if (wasVisible) {
      callbacks.clearArkUiFocus();
      callbacks.requestGpuSurfaceFocus();
    }
    this.host.suspendBackground();
    this.open = false;
    this.focused = false;
    this.log(`suspend reason=${reason} was_open=${wasVisible ? '1' : '0'}`);
  }

  resumeForeground(reason: string): boolean {
    const resumed = this.host.resumeForeground();
    if (resumed) {
      this.open = true;
    }
    this.log(`resume reason=${reason} restored=${resumed ? '1' : '0'}`);
    return resumed;
  }

  unmountAll(): void {
    this.host.unmountAll();
    this.open = false;
    this.focused = false;
  }

  handleEvent(event: ArkUiIslandEvent, callbacks: ArkUiIslandRuntimeCallbacks): number {
    const a11yJson = this.host.buildA11yActionJson(event);
    if (a11yJson !== null) {
      this.warmA11yProjection();
      const rc = callbacks.dispatchA11yActionJson(a11yJson);
      this.statusText = `a11y ${event.targetKey ?? ''} rc=${rc}`;
      this.log(`event=a11y target=${event.targetKey ?? ''} rc=${rc}`);
      if (rc === 0) {
        callbacks.scheduleRender();
      }
      callbacks.onEventHandled?.(event, rc);
      return rc;
    }
    const nativeJson = this.host.buildNativeControlEventJson(event);
    if (nativeJson !== null) {
      const rc = callbacks.dispatchNativeControlEvent(nativeJson);
      this.statusText = `${event.kind} ${event.value ?? ''} rc=${rc}`;
      this.log(`event=${event.kind} value=${event.value ?? ''} rc=${rc}`);
      callbacks.onEventHandled?.(event, rc);
      return rc;
    }
    if (event.kind === 'focus') {
      this.host.focus(event.islandId);
      this.focused = true;
      this.statusText = `focus ${event.action}`;
      this.log(`event=focus action=${event.action}`);
      callbacks.onEventHandled?.(event, 0);
      return 0;
    }
    if (event.kind === 'blur') {
      this.host.blur(event.islandId);
      this.focused = false;
      this.statusText = `blur ${event.action}`;
      this.log(`event=blur action=${event.action}`);
      callbacks.onEventHandled?.(event, 0);
      return 0;
    }
    this.statusText = `${event.kind}:${event.action}`;
    this.log(`event=${event.kind} action=${event.action}`);
    callbacks.onEventHandled?.(event, 0);
    return 0;
  }

  private computeDefaultRect(): ArkUiIslandRect {
    let screenWidthVp = 440;
    try {
      const pxPerVp = Math.max(1, vp2px(1));
      screenWidthVp = display.getDefaultDisplaySync().width / pxPerVp;
    } catch {
      screenWidthVp = 440;
    }
    const width = Math.max(280, Math.min(392, screenWidthVp - 48));
    const x = Math.max(12, Math.round((screenWidthVp - width) / 2));
    // y/height stay within the reduced 540vp viewport when the soft keyboard is visible.
    return { x: x, y: 64, width: width, height: 456 };
  }

  private warmA11yProjection(): void {
    // Standalone (kernel-less) component apps resolve `target_key` through the cached A11y
    // projection. Warm one projection update so assistive clicks resolve current WidgetIds.
    if (ironsideNative.revision() >= 0) {
      return;
    }
    ironsideNative.setScreenReaderActive(true);
    ironsideNative.exportA11yUpdateJson();
    ironsideNative.setScreenReaderActive(false);
  }

  private log(message: string): void {
    hilog.info(ARKUI_ISLAND_LOG_DOMAIN, ARKUI_ISLAND_LOG_TAG, '%{public}s', message);
  }
}
