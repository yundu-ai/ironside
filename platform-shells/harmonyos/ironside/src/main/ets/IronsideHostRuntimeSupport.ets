// IronsideHostRuntimeSupport.ets
// Shared pure-logic runtime helpers for HarmonyOS host views: app handle creation,
// safe-area conversion, touch routing, focus helpers, and viewport telemetry capture.

import { NodeContent, UIContext } from '@kit.ArkUI';
import { hilog } from '@kit.PerformanceAnalysisKit';
import ironsideNative from 'libironside_napi.so';
import {
  IronsideA11yActionRequest,
  IronsideImeContext,
  IronsideImeRect,
  IronsidePreviewViewportMetrics,
} from './IronsideHostContracts';
import { IronsideHostAccessibilityRelay } from './IronsideHostA11yRelay';
import { IronsideHostImeBridge } from './IronsideHostImeBridge';
import {
  IronsideNativeIslandHost,
  NativeControlModel,
} from './IronsideNativeIslandHost';

export function mountArkUiNode(nodeContent: NodeContent, a11ySummary: string): boolean {
  let rc = -1;
  try {
    rc = ironsideNative.attachArkUiNode(nodeContent);
  } catch {
    rc = -1;
  }
  const mounted = rc === 0;
  hilog.info(
    0x0000,
    'IronsideHost',
    'attachArkUiNode rc=%{public}d useNode=%{public}d status=%{public}s',
    rc,
    mounted ? 1 : 0,
    ironsideNative.arkUiNodeStatus()
  );
  if (mounted) {
    ironsideNative.setArkUiNodeAccessibilityText(a11ySummary);
  }
  return mounted;
}

export function clearHostUiFocus(uiContext: UIContext): void {
  try {
    uiContext.getFocusController().clearFocus();
  } catch {
    // Focus controller may be unavailable during teardown.
  }
}

export function requestHostSurfaceFocus(uiContext: UIContext, useArkUiNode: boolean): void {
  try {
    uiContext.getFocusController().requestFocus(
      useArkUiNode ? 'ironside_arkui_node' : 'ironside_surface'
    );
  } catch {
    // Focus target may not exist during teardown or headless preview.
  }
}

export class IronsideHostPreviewRelay {
  private uriHandler: ((uri: string) => void) | null = null;
  private disconnectHandler: (() => void) | null = null;
  private controlEventHandler: ((eventJson: string) => void) | null = null;

  registerHooks(
    onPreviewUri: (uri: string) => void,
    onDisconnect: () => void,
    onControlEvent: (eventJson: string) => void,
  ): void {
    this.uriHandler = onPreviewUri;
    this.disconnectHandler = onDisconnect;
    this.controlEventHandler = onControlEvent;
  }

  handleUri(uri: string): void {
    this.uriHandler?.(uri);
  }

  disconnect(): void {
    this.disconnectHandler?.();
  }

  notifyControlEvent(eventJson: string): void {
    this.controlEventHandler?.(eventJson);
  }

  unsupportedSceneBanner(): string {
    this.disconnectHandler?.();
    return 'Preview Error (renderer_capability_missing): HarmonyOS Live Preview is experimentally gated (ADR-0053)';
  }
}

export function createIronsideAppWithFallback(registeredAppName: string): void {
  if (
    registeredAppName.length > 0 &&
    ironsideNative.createRegistered(registeredAppName) === 0
  ) {
    return;
  }
  if (ironsideNative.createDefaultRegistered() === 0) {
    return;
  }
  ironsideNative.createTodoKernel();
}

export function resolveSafeAreaLogical(
  safeTopPx: number,
  safeBottomPx: number,
): [number, number, number, number] {
  const scale = Math.max(1, vp2px(1));
  const topPx = safeTopPx > 0 ? safeTopPx : (AppStorage.get<number>('ironside_safe_top_px') ?? 0);
  const bottomPx = safeBottomPx > 0 ? safeBottomPx : (AppStorage.get<number>('ironside_safe_bottom_px') ?? 0);
  const topVp = topPx > 0 ? topPx / scale : 38;
  const bottomVp = bottomPx > 0 ? bottomPx / scale : 24;
  return [topVp, 0, bottomVp, 0];
}

export function buildPreviewViewportMetrics(
  safeAreaLogical: [number, number, number, number],
  isDark: boolean,
): IronsidePreviewViewportMetrics {
  const scale = Math.max(1, vp2px(1));
  return {
    logical_width: 390,
    logical_height: 844,
    scale_factor: scale,
    safe_area: safeAreaLogical,
    platform: 'harmonyos',
    dark_mode: isDark,
    font_scale: 1.0,
    reduce_motion: false,
  };
}

export function dispatchHostSurfaceTouch(
  event: TouchEvent,
  nowMs: number,
  onPrimaryTouchDown: () => void,
): boolean {
  let dirty = false;
  if (event.touches.length <= 1) {
    const touch = event.changedTouches[0] ?? event.touches[0];
    if (touch) {
      if (touch.type === TouchType.Down) {
        onPrimaryTouchDown();
      }
      dirty = ironsideNative.onTouchAt(touch.type, vp2px(touch.x), vp2px(touch.y), nowMs) === 1;
    }
  } else {
    for (const touch of event.changedTouches) {
      if (
        ironsideNative.onMultiTouch(touch.id, touch.type, vp2px(touch.x), vp2px(touch.y), nowMs) === 1
      ) {
        dirty = true;
      }
    }
  }
  return dirty;
}

export interface HostRenderSyncResult {
  nativeControls: NativeControlModel[];
  a11ySummary: string | null;
  a11yFocusedLabel: string | null;
  revision: number;
}

/**
 * Coordinates engine sync, native control reconciliation, IME, and accessibility relay
 * so `IronsideHostView` stays focused on ArkUI layout & lifecycle wiring.
 */
export class IronsideHostEngineSession {
  readonly imeBridge: IronsideHostImeBridge = new IronsideHostImeBridge();
  readonly a11yRelay: IronsideHostAccessibilityRelay = new IronsideHostAccessibilityRelay();
  readonly nativeIslandHost: IronsideNativeIslandHost = new IronsideNativeIslandHost();
  private lastSafeAreaLogical: [number, number, number, number] = [0, 0, 0, 0];

  initializeNativeSession(
    registeredAppName: string,
    isAlive: () => boolean,
    onRedraw: () => void,
    onSyncAndRender: () => void,
    onOsCapability: (requestJson: string) => string,
  ): void {
    ironsideNative.setDisplayScale(vp2px(1));
    createIronsideAppWithFallback(registeredAppName);
    this.a11yRelay.startScreenReaderMonitor((): void => {
      if (isAlive()) {
        onSyncAndRender();
      }
    });
    ironsideNative.registerOsCapabilityHandler(onOsCapability);
    this.registerImeListeners(isAlive, onSyncAndRender);
    // N-API delivers worker wakeups via `napi_call_threadsafe_function(..., napi_tsfn_nonblocking)`.
    ironsideNative.registerRedrawCallback((): void => {
      if (isAlive()) {
        onRedraw();
      }
    });
  }

  teardownNativeSession(): void {
    this.a11yRelay.stopScreenReaderMonitor();
    this.imeBridge.unregisterListeners();
    this.imeBridge.detach();
    this.nativeIslandHost.unmountAll();
    ironsideNative.clearOsCapabilityHandler();
    ironsideNative.clearRedrawCallback();
    ironsideNative.clearHapticCallback();
    ironsideNative.destroy();
  }

  syncSafeAreaFromStorage(safeTopPx: number, safeBottomPx: number): number {
    const insets = resolveSafeAreaLogical(safeTopPx, safeBottomPx);
    this.lastSafeAreaLogical = insets;
    ironsideNative.setSafeAreaInsets(insets[0], insets[1], insets[2], insets[3]);
    return insets[2];
  }

  updateSafeAreaInsets(top: number, right: number, bottom: number, left: number): void {
    this.lastSafeAreaLogical = [top, right, bottom, left];
    ironsideNative.setSafeAreaInsets(top, right, bottom, left);
  }

  capturePreviewViewport(isDark: boolean): IronsidePreviewViewportMetrics {
    return buildPreviewViewportMetrics(this.lastSafeAreaLogical, isDark);
  }

  syncAndRender(useArkUiNode: boolean, currentA11ySummary: string): HostRenderSyncResult {
    let controls = this.syncNativeControlsFromEngine();
    if (useArkUiNode) {
      ironsideNative.syncArkUiNodeSurface();
    }
    ironsideNative.syncAndRender();
    controls = this.syncNativeControlsFromEngine();
    this.imeBridge.syncSoftKeyboardBridge();
    this.imeBridge.syncCursorInfo();
    const a11yPresentation = this.a11yRelay.sync();
    const summary = a11yPresentation !== null ? a11yPresentation.summary : null;
    const focusedLabel = a11yPresentation !== null ? a11yPresentation.focusedLabel : null;
    if (useArkUiNode) {
      ironsideNative.setArkUiNodeAccessibilityText(summary ?? currentA11ySummary);
    }
    return {
      nativeControls: controls,
      a11ySummary: summary,
      a11yFocusedLabel: focusedLabel,
      revision: ironsideNative.revision(),
    };
  }

  syncNativeControlsFromEngine(): NativeControlModel[] {
    const raw = ironsideNative.exportNativeControlsJson();
    if (raw !== null && raw !== undefined) {
      return this.nativeIslandHost.syncFromEngineJson(raw);
    }
    return this.nativeIslandHost.controlModels();
  }

  hasVisibleNativeControls(controls: NativeControlModel[]): boolean {
    for (const ctrl of controls) {
      if (ctrl.visible) {
        return true;
      }
    }
    return false;
  }

  registerImeListeners(
    isAlive: () => boolean,
    onMutateAndRender: () => void,
  ): void {
    this.imeBridge.registerListeners({
      isAlive: isAlive,
      updatePreedit: (text: string, cursorStart: number, cursorEnd: number): void => {
        ironsideNative.onImePreedit(text, cursorStart, cursorEnd);
        onMutateAndRender();
      },
      commitText: (text: string): void => {
        ironsideNative.textInput(text);
        onMutateAndRender();
      },
      backspace: (): void => {
        ironsideNative.backspace();
        onMutateAndRender();
      },
      submit: (): void => {
        ironsideNative.submit();
        onMutateAndRender();
      },
      queryTextContext: (maxBefore: number, maxAfter: number): IronsideImeContext | null => {
        return this.imeBridge.queryTextContext(maxBefore, maxAfter);
      },
    });
  }

  queryImeCaretRect(): IronsideImeRect | null {
    return this.imeBridge.queryCaretRect();
  }

  queryImeTextContext(maxBeforeChars: number, maxAfterChars: number): IronsideImeContext | null {
    return this.imeBridge.queryTextContext(maxBeforeChars, maxAfterChars);
  }

  dispatchA11yAction(request: IronsideA11yActionRequest): number {
    return this.a11yRelay.dispatchActionJson(JSON.stringify(request));
  }
}
