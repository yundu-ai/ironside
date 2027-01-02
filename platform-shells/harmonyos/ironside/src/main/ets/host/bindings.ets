import ironsideNative from 'libironside_napi.so';
import { ArkUiIslandEvent } from '../IronsideArkUiIslandHost';
import { IronsideA11yOverlayItemModel } from '../IronsideHostContracts';
import {
  ArkUiIslandRuntimeCallbacks,
  IronsideHostArkUiIslandController,
} from '../IronsideHostArkUiIslandController';
import {
  IronsideHostController,
  IronsideHostOverlayState,
} from '../IronsideHostController';
import { IronsideHostFrameLoop } from '../IronsideHostFrameLoop';
import {
  dispatchHostSurfaceTouch,
  IronsideHostEngineSession,
} from '../IronsideHostRuntimeSupport';
import { NativeControlModel } from '../IronsideNativeIslandHost';

export interface HostControllerActions {
  dispatchNativeControlEvent: (eventJson: string) => number;
  dispatchA11yActionJson: (actionJson: string) => number;
  handleArkUiIslandEvent: (event: ArkUiIslandEvent) => number;
  setArkUiIslandOpen: (open: boolean, reason: string) => void;
  toggleArkUiIsland: () => void;
}

export interface HostOverlayStateSnapshot {
  session: IronsideHostEngineSession;
  nativeControls: NativeControlModel[];
  safeBottomVp: number;
  isDark: boolean;
  engineRevision: number;
  arkUiIslandOpen: boolean;
  arkUiIslandStatusText: string;
  arkUiIslandMountGeneration: number;
}

export interface IslandBridgeActions {
  clearArkUiFocus: () => void;
  requestGpuSurfaceFocus: () => void;
  dispatchNativeControlEvent: (eventJson: string) => number;
  dispatchA11yActionJson: (actionJson: string) => number;
  scheduleRender: () => void;
  onEventHandled: (event: ArkUiIslandEvent, rc: number) => void;
}

export function attachHostController(
  controller: IronsideHostController | null,
  actions: HostControllerActions | null,
): void {
  controller?.attach(actions);
}

export function buildHostOverlayState(snapshot: HostOverlayStateSnapshot): IronsideHostOverlayState {
  return {
    hasVisibleNativeControls: snapshot.session.hasVisibleNativeControls(snapshot.nativeControls),
    safeBottomVp: snapshot.safeBottomVp,
    isDark: snapshot.isDark,
    engineRevision: snapshot.engineRevision,
    arkUiIslandOpen: snapshot.arkUiIslandOpen,
    arkUiIslandStatusText: snapshot.arkUiIslandStatusText,
    arkUiIslandMountGeneration: snapshot.arkUiIslandMountGeneration,
  };
}

export function buildIslandCallbacks(actions: IslandBridgeActions): ArkUiIslandRuntimeCallbacks {
  return {
    clearArkUiFocus: actions.clearArkUiFocus,
    requestGpuSurfaceFocus: actions.requestGpuSurfaceFocus,
    dispatchNativeControlEvent: actions.dispatchNativeControlEvent,
    dispatchA11yActionJson: actions.dispatchA11yActionJson,
    scheduleRender: actions.scheduleRender,
    onEventHandled: actions.onEventHandled,
  };
}

export function dispatchSurfaceTouchAndTick(
  event: TouchEvent,
  frameLoop: IronsideHostFrameLoop,
  session: IronsideHostEngineSession,
  arkUiIsland: IronsideHostArkUiIslandController,
  requestGpuSurfaceFocus: () => void,
  ensureAnimationTickLoop: () => void,
): void {
  const dirty = dispatchHostSurfaceTouch(event, frameLoop.currentTimestampMs(), (): void => {
    const releasedNative = session.nativeIslandHost.onGpuSurfaceTouch() !== null;
    const releasedIsland = arkUiIsland.onGpuSurfaceTouch();
    if (releasedNative || releasedIsland) {
      requestGpuSurfaceFocus();
    }
  });
  if (dirty) {
    frameLoop.markDirty();
  }
  ensureAnimationTickLoop();
}

export function suspendHostRuntime(
  reason: string,
  resetCursor: boolean,
  arkUiIslandEnabled: boolean,
  frameLoop: IronsideHostFrameLoop,
  session: IronsideHostEngineSession,
  arkUiIsland: IronsideHostArkUiIslandController,
  islandCallbacks: ArkUiIslandRuntimeCallbacks,
  onSyncIslandUiState: () => void,
): NativeControlModel[] {
  frameLoop.stop();
  if (resetCursor) {
    session.imeBridge.resetCursorKey();
  }
  session.imeBridge.detach();
  if (arkUiIslandEnabled) {
    arkUiIsland.suspendBackground(reason, islandCallbacks);
    onSyncIslandUiState();
  }
  session.nativeIslandHost.suspendBackground();
  ironsideNative.onBackground();
  return session.nativeIslandHost.controlModels();
}

export interface HostBridgeSyncPatch {
  nativeControls: NativeControlModel[];
  a11ySummary: string | null;
  a11yFocusedLabel: string | null;
  revision: number;
  a11yOverlayNodes: IronsideA11yOverlayItemModel[] | null;
}

export function syncHostBridges(
  session: IronsideHostEngineSession,
  useArkUiNode: boolean,
  currentA11ySummary: string,
  safeTopPx: number,
): HostBridgeSyncPatch {
  const result = session.syncAndRender(useArkUiNode, currentA11ySummary);
  const overlayNodes = session.a11yRelay.refreshOverlayNodes(result.nativeControls, safeTopPx);
  return {
    nativeControls: result.nativeControls,
    a11ySummary: result.a11ySummary,
    a11yFocusedLabel: result.a11yFocusedLabel,
    revision: result.revision,
    a11yOverlayNodes: overlayNodes,
  };
}

export function resumeSurfaceRuntime(
  displayScale: number,
  arkUiIslandEnabled: boolean,
  session: IronsideHostEngineSession,
  arkUiIsland: IronsideHostArkUiIslandController,
  safeTopPx: number,
  safeBottomPx: number,
  onSyncIslandUiState: () => void,
): number {
  ironsideNative.setDisplayScale(displayScale);
  ironsideNative.resumeSurface();
  if (arkUiIslandEnabled) {
    arkUiIsland.resumeForeground('surface_loaded');
    onSyncIslandUiState();
  }
  session.imeBridge.resetCursorKey();
  return session.syncSafeAreaFromStorage(safeTopPx, safeBottomPx);
}
