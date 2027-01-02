import { common } from '@kit.AbilityKit';
import { NodeContent } from '@kit.ArkUI';
import ironsideNative from 'libironside_napi.so';
import {
  IronsideA11yActionRequest,
  IronsideA11yOverlayItemModel,
  IronsideImeContext,
  IronsideImeRect,
  IronsidePreviewViewportMetrics,
} from './IronsideHostContracts';
import { IronsideHostA11yOverlay } from './IronsideHostA11yOverlay';
import { IronsideHostFrameLoop } from './IronsideHostFrameLoop';
import {
  IronsideHostController,
  IronsideHostOverlayState,
} from './IronsideHostController';
import {
  ArkUiIslandRuntimeCallbacks,
  IronsideHostArkUiIslandController,
} from './IronsideHostArkUiIslandController';
import {
  clearHostUiFocus,
  IronsideHostEngineSession,
  IronsideHostPreviewRelay,
  mountArkUiNode,
  requestHostSurfaceFocus,
} from './IronsideHostRuntimeSupport';
import {
  attachHostController,
  buildHostOverlayState,
  buildIslandCallbacks,
  dispatchSurfaceTouchAndTick,
  resumeSurfaceRuntime,
  suspendHostRuntime,
  syncHostBridges,
} from './host/bindings';
import { NativeControlModel } from './IronsideNativeIslandHost';
import { IronsideOsCapabilitiesBridge } from './IronsideOsCapabilities';
import { NativeControlOverlayItem } from './IronsideNativeControlOverlay';
import { IronsideArkUiIslandLayer } from './IronsideArkUiIslandLayer';
import { ArkUiIslandEvent, ArkUiIslandRect } from './IronsideArkUiIslandHost';

export { IronsidePreviewViewportMetrics, IronsideA11yActionRequest } from './IronsideHostContracts';
export { NativeControlOverlayItem } from './IronsideNativeControlOverlay';
export { IronsideHostController, IronsideHostOverlayState } from './IronsideHostController';

@Component
export struct IronsideHostView {
  private xComponentController: XComponentController = new XComponentController();
  private session: IronsideHostEngineSession = new IronsideHostEngineSession();
  private osCapabilities: IronsideOsCapabilitiesBridge = new IronsideOsCapabilitiesBridge();
  private arkUiIsland: IronsideHostArkUiIslandController = new IronsideHostArkUiIslandController();
  private frameLoop: IronsideHostFrameLoop = new IronsideHostFrameLoop();
  private previewRelay: IronsideHostPreviewRelay = new IronsideHostPreviewRelay();
  private alive: boolean = false;
  private nodeContent: NodeContent = new NodeContent();

  registeredAppName: string = '';
  embedMode: string = 'node';
  controller: IronsideHostController | null = null;
  arkUiIslandEnabled: boolean = false;
  arkUiIslandId: string = 'arkui-island';
  arkUiIslandTitle: string = 'ArkUI Island';
  useCustomArkUiIslandContent: boolean = false;
  onHostStateChanged: ((state: IronsideHostOverlayState) => void) | null = null;
  onArkUiIslandEventHandled: ((event: ArkUiIslandEvent, rc: number) => void) | null = null;

  @Builder
  defaultEmptyBuilder() {
  }

  @BuilderParam overlayContent: () => void = this.defaultEmptyBuilder;
  @BuilderParam arkUiIslandContent: () => void = this.defaultEmptyBuilder;

  @StorageProp('ironside_safe_top_px') @Watch('onSafeAreaStorageChanged') safeTopPx: number = 0;
  @StorageProp('ironside_safe_bottom_px') @Watch('onSafeAreaStorageChanged') safeBottomPx: number = 0;
  @StorageProp('ironside_app_foreground') @Watch('onAppForegroundChanged') appForeground: boolean = true;
  @StorageProp('currentColorMode') @Watch('onColorModeChange') currentColorMode: number = 1;

  @State safeBottomVp: number = 24;
  @State a11ySummary: string = 'Ironside Surface';
  @State private a11yOverlayNodes: IronsideA11yOverlayItemModel[] = [];
  @State a11yFocusedLabel: string = '';
  @State imeProxyText: string = '';
  @State nativeControls: NativeControlModel[] = [];
  @State previewBannerText: string = '';
  @State private useArkUiNode: boolean = false;
  @State private arkUiIslandOpen: boolean = false;
  @State private arkUiIslandRevision: number = -1;
  @State private arkUiIslandStatusText: string = 'idle';
  @State private arkUiIslandMountGeneration: number = 0;
  @State private arkUiIslandRect: ArkUiIslandRect = { x: 24, y: 64, width: 392, height: 456 };

  private islandCallbacks(): ArkUiIslandRuntimeCallbacks {
    return buildIslandCallbacks({
      clearArkUiFocus: (): void => clearHostUiFocus(this.getUIContext()),
      requestGpuSurfaceFocus: (): void => requestHostSurfaceFocus(this.getUIContext(), this.useArkUiNode),
      dispatchNativeControlEvent: (eventJson: string): number => this.dispatchNativeControlEvent(eventJson),
      dispatchA11yActionJson: (actionJson: string): number => this.dispatchA11yActionJson(actionJson),
      scheduleRender: (): void => this.scheduleFrameRender(),
      onEventHandled: (event: ArkUiIslandEvent, rc: number): void => { this.onArkUiIslandEventHandled?.(event, rc); },
    });
  }

  private emitHostState(): void {
    this.onHostStateChanged?.(buildHostOverlayState({
      session: this.session,
      nativeControls: this.nativeControls,
      safeBottomVp: this.safeBottomVp,
      isDark: this.currentColorMode === 0,
      engineRevision: this.arkUiIslandRevision,
      arkUiIslandOpen: this.arkUiIslandOpen,
      arkUiIslandStatusText: this.arkUiIslandStatusText,
      arkUiIslandMountGeneration: this.arkUiIslandMountGeneration,
    }));
  }

  private syncIslandUiState(): void {
    this.arkUiIslandOpen = this.arkUiIsland.open;
    this.arkUiIslandStatusText = this.arkUiIsland.statusText;
    this.arkUiIslandMountGeneration = this.arkUiIsland.mountGeneration;
    this.arkUiIslandRect = this.arkUiIsland.rect;
    this.arkUiIslandRevision = ironsideNative.revision();
    this.emitHostState();
  }

  aboutToAppear(): void {
    this.alive = true;
    this.frameLoop.resetClock();
    attachHostController(this.controller, {
      dispatchNativeControlEvent: (eventJson: string): number => this.dispatchNativeControlEvent(eventJson),
      dispatchA11yActionJson: (actionJson: string): number => this.dispatchA11yActionJson(actionJson),
      handleArkUiIslandEvent: (event: ArkUiIslandEvent): number => this.handleArkUiIslandEvent(event),
      setArkUiIslandOpen: (open: boolean, reason: string): void => this.setArkUiIslandOpen(open, reason),
      toggleArkUiIsland: (): void => this.setArkUiIslandOpen(!this.arkUiIsland.open, 'controller_toggle'),
    });
    try { this.osCapabilities.attachContext(getContext(this) as common.UIAbilityContext); } catch {}
    this.session.initializeNativeSession(
      this.registeredAppName,
      (): boolean => this.alive,
      (): void => this.scheduleFrameRender(),
      (): void => this.syncAndRenderWithBridges(),
      (requestJson: string): string => this.executeNativeOsCapabilityJson(requestJson)
    );
    if (this.arkUiIslandEnabled) {
      this.arkUiIsland.configure(this.arkUiIslandId);
      this.arkUiIslandRect = this.arkUiIsland.rect;
    }
    this.safeBottomVp = this.session.syncSafeAreaFromStorage(this.safeTopPx, this.safeBottomPx);
    this.syncColorScheme();
    if (this.embedMode !== 'surface') {
      this.useArkUiNode = mountArkUiNode(this.nodeContent, this.a11ySummary);
      if (this.useArkUiNode) { this.scheduleFrameRender(); }
    }
    this.emitHostState();
  }

  onPageShow(): void {
    ironsideNative.resumeSurface();
    if (this.arkUiIslandEnabled) {
      this.arkUiIsland.resumeForeground('page_show');
      this.syncIslandUiState();
    }
    this.syncAndRenderWithBridges();
    this.ensureAnimationTickLoop();
  }

  onPageHide(): void { this.suspendHost('page_hide', false); }

  aboutToDisappear(): void {
    this.alive = false;
    this.a11yOverlayNodes = [];
    attachHostController(this.controller, null);
    this.previewRelay.disconnect();
    this.frameLoop.stop();
    this.arkUiIsland.unmountAll();
    this.arkUiIslandOpen = false;
    this.nativeControls = [];
    this.session.teardownNativeSession();
  }

  /** Deep Link / App Linking intake hook invoked from `EntryAbility.onCreate` / `onNewWant`. */
  handleIncomingUri(uri: string): void {
    if (uri.startsWith('ironside-dev://')) { this.previewRelay.handleUri(uri); return; }
    this.osCapabilities.enqueueIncomingUri(uri);
    if (this.alive) { this.syncAndRenderWithBridges(); }
  }

  registerPreviewHooks(
    onPreviewUri: (uri: string) => void,
    onDisconnect: () => void,
    onControlEvent: (eventJson: string) => void,
  ): void { this.previewRelay.registerHooks(onPreviewUri, onDisconnect, onControlEvent); }

  capturePreviewViewport(): IronsidePreviewViewportMetrics {
    return this.session.capturePreviewViewport(this.currentColorMode === 0);
  }

  applyPreviewSceneJson(wrappedSceneJson: string): void {
    if (!this.alive || wrappedSceneJson.length === 0) { return; }
    this.setPreviewRebuildingBanner(this.previewRelay.unsupportedSceneBanner());
  }

  applyPreviewNativeControls(controlsJson: string): void {
    if (this.alive && controlsJson.length > 0) {
      this.nativeControls = this.session.nativeIslandHost.syncFromEngineJson(controlsJson);
      this.emitHostState();
    }
  }

  setPreviewRebuildingBanner(reason: string | null): void { this.previewBannerText = reason ? reason.trim() : ''; }
  executeNativeOsCapabilityJson(requestJson: string): string { return this.osCapabilities.executeNativeRequestJson(requestJson); }
  onColorModeChange(): void { this.syncColorScheme(); this.emitHostState(); }

  onAppForegroundChanged(): void {
    if (!this.arkUiIslandEnabled) { return; }
    if (this.appForeground) {
      this.arkUiIsland.resumeForeground('app_foreground');
    } else {
      this.arkUiIsland.suspendBackground('app_background', this.islandCallbacks());
    }
    this.syncIslandUiState();
  }

  private syncColorScheme(): void {
    if (ironsideNative.setSystemColorScheme(this.currentColorMode === 0) === 1) { this.syncAndRenderWithBridges(); }
  }

  private syncAndRenderWithBridges(): void {
    const patch = syncHostBridges(this.session, this.useArkUiNode, this.a11ySummary, this.safeTopPx);
    this.nativeControls = patch.nativeControls;
    if (patch.a11ySummary !== null) { this.a11ySummary = patch.a11ySummary; }
    if (patch.a11yFocusedLabel !== null) { this.a11yFocusedLabel = patch.a11yFocusedLabel; }
    if (patch.revision !== this.arkUiIslandRevision) { this.arkUiIslandRevision = patch.revision; }
    if (patch.a11yOverlayNodes !== null) { this.a11yOverlayNodes = patch.a11yOverlayNodes; }
    this.emitHostState();
  }

  private dispatchNativeControlEvent(eventJson: string): number {
    this.previewRelay.notifyControlEvent(eventJson);
    const rc = ironsideNative.dispatchNativeControlEventJson(eventJson);
    this.scheduleFrameRender();
    return rc;
  }

  private handleXComponentSurfaceLoaded(): void {
    if (!this.alive) { return; }
    this.safeBottomVp = resumeSurfaceRuntime(
      vp2px(1),
      this.arkUiIslandEnabled,
      this.session,
      this.arkUiIsland,
      this.safeTopPx,
      this.safeBottomPx,
      (): void => this.syncIslandUiState(),
    );
    this.syncColorScheme();
    this.syncAndRenderWithBridges();
    this.ensureAnimationTickLoop();
  }

  private suspendHost(reason: string, resetCursor: boolean): void {
    this.nativeControls = suspendHostRuntime(
      reason,
      resetCursor,
      this.arkUiIslandEnabled,
      this.frameLoop,
      this.session,
      this.arkUiIsland,
      this.islandCallbacks(),
      (): void => this.syncIslandUiState(),
    );
    this.emitHostState();
  }

  private handleXComponentSurfaceDestroyed(): void { this.suspendHost('surface_destroyed', true); }

  private onSafeAreaStorageChanged(): void {
    this.safeBottomVp = this.session.syncSafeAreaFromStorage(this.safeTopPx, this.safeBottomPx);
    if (this.alive) { this.syncAndRenderWithBridges(); }
  }

  private setArkUiIslandOpen(open: boolean, reason: string): void {
    this.arkUiIsland.setOpen(open, reason, this.islandCallbacks());
    this.syncIslandUiState();
  }

  private handleArkUiIslandEvent(event: ArkUiIslandEvent): number {
    const rc = this.arkUiIsland.handleEvent(event, this.islandCallbacks());
    this.syncIslandUiState();
    return rc;
  }

  queryImeCaretRect(): IronsideImeRect | null { return this.session.queryImeCaretRect(); }

  queryImeTextContext(maxBeforeChars: number = 256, maxAfterChars: number = 256): IronsideImeContext | null {
    return this.session.queryImeTextContext(maxBeforeChars, maxAfterChars);
  }

  updateSafeAreaInsets(top: number, right: number, bottom: number, left: number): void {
    this.session.updateSafeAreaInsets(top, right, bottom, left);
    this.syncAndRenderWithBridges();
  }

  updateSoftKeyboardHeight(logicalHeight: number): void { ironsideNative.setSoftKeyboardHeight(logicalHeight); this.syncAndRenderWithBridges(); }
  commitImeText(text: string): void { ironsideNative.textInput(text); this.syncAndRenderWithBridges(); }
  updateImePreedit(text: string, cursorStart: number = -1, cursorEnd: number = -1): void { ironsideNative.onImePreedit(text, cursorStart, cursorEnd); this.syncAndRenderWithBridges(); }
  dispatchBackspace(): void { ironsideNative.backspace(); this.syncAndRenderWithBridges(); }
  dispatchSubmit(): void { ironsideNative.submit(); this.syncAndRenderWithBridges(); }
  dispatchSpecialKey(keyCode: number): void { ironsideNative.onKeySpecial(keyCode); this.syncAndRenderWithBridges(); }
  exportA11ySnapshotJson(): string | null { return this.session.a11yRelay.exportSnapshotJson(); }

  dispatchA11yActionJson(actionJson: string): number {
    const rc = this.session.a11yRelay.dispatchActionJson(actionJson);
    if (rc === 0) { this.syncAndRenderWithBridges(); }
    return rc;
  }

  dispatchA11yAction(request: IronsideA11yActionRequest): number {
    const rc = this.session.dispatchA11yAction(request);
    if (rc === 0) { this.syncAndRenderWithBridges(); }
    return rc;
  }

  queryPendingApprovalsJson(): string { return ironsideNative.pendingApprovalsJson(); }

  submitApprovalDecision(approvalId: number, approve: boolean, reason: string = ''): number {
    const rc = ironsideNative.decideApproval(approvalId, approve, reason);
    this.syncAndRenderWithBridges();
    return rc;
  }

  private scheduleFrameRender(): void { this.frameLoop.markDirty(); this.ensureAnimationTickLoop(); }

  private ensureAnimationTickLoop(): void {
    this.frameLoop.ensureRunning((): boolean => this.alive, (): void => this.syncAndRenderWithBridges());
  }

  build() {
    Stack({ alignContent: Alignment.TopStart }) {
      TextInput({ text: this.imeProxyText })
        .width(0)
        .height(0)
        .opacity(0)
        .accessibilityLevel('no')
        .onChange((value: string) => {
          if (value.length > 0) {
            this.commitImeText(value);
            this.imeProxyText = '';
          }
        })
        .onSubmit(() => {
          this.dispatchSubmit();
        })

      if (this.useArkUiNode) {
        Stack({ alignContent: Alignment.TopStart }) {
          ContentSlot(this.nodeContent)
        }
        .width('100%')
        .height('100%')
        .hitTestBehavior(HitTestMode.None)
      } else {
        XComponent({
          id: 'ironside_xcomponent',
          type: XComponentType.SURFACE,
          libraryname: 'ironside_napi',
          controller: this.xComponentController,
        })
          .width('100%')
          .height('100%')
          .onLoad(() => this.handleXComponentSurfaceLoaded())
          .onDestroy(() => this.handleXComponentSurfaceDestroyed())
          .accessibilityText(this.a11ySummary)
          .accessibilityDescription(this.a11yFocusedLabel)
      }

      Text('')
        .width('100%')
        .height('100%')
        .hitTestBehavior(HitTestMode.Block)
        .id('ironside_surface')
        .focusable(true)
        .focusOnTouch(true)
        .accessibilityLevel('no')
        .onTouch((event: TouchEvent) => {
          dispatchSurfaceTouchAndTick(
            event, this.frameLoop, this.session, this.arkUiIsland,
            (): void => requestHostSurfaceFocus(this.getUIContext(), this.useArkUiNode),
            (): void => this.ensureAnimationTickLoop(),
          );
        })

      ForEach(
        this.nativeControls,
        (ctrl: NativeControlModel) => {
          NativeControlOverlayItem({
            ctrl: ctrl,
            nativeIslandHost: this.session.nativeIslandHost,
            onDispatchEvent: (eventJson: string) => { this.dispatchNativeControlEvent(eventJson); },
          })
        },
        (ctrl: NativeControlModel) => `${ctrl.id}_${ctrl.kind}_${ctrl.returnKey}`
      )

      if (this.a11yOverlayNodes.length > 0) {
        IronsideHostA11yOverlay({
          nodes: this.a11yOverlayNodes,
          onActivate: (node: IronsideA11yOverlayItemModel): void => {
            this.session.a11yRelay.activateOverlayNode(
              node, (request: IronsideA11yActionRequest): number => this.dispatchA11yAction(request)
            );
          },
        })
      }

      if (this.arkUiIslandEnabled) {
        IronsideArkUiIslandLayer({
          islandId: this.arkUiIsland.activeIslandId(),
          title: this.arkUiIslandTitle,
          open: this.arkUiIslandOpen,
          isDark: this.currentColorMode === 0,
          safeBottomVp: this.safeBottomVp,
          engineRevision: this.arkUiIslandRevision,
          statusText: this.arkUiIslandStatusText,
          mountGeneration: this.arkUiIslandMountGeneration,
          rectX: this.arkUiIslandRect.x,
          rectY: this.arkUiIslandRect.y,
          rectWidth: this.arkUiIslandRect.width,
          rectHeight: this.arkUiIslandRect.height,
          useCustomContent: this.useCustomArkUiIslandContent,
          onFocusChanged: (focused: boolean): void => this.arkUiIsland.handleFocusChanged(focused),
          onLifecycle: (phase: string): void => { this.arkUiIsland.handleLifecycle(phase); this.syncIslandUiState(); },
          onIslandEvent: (event: ArkUiIslandEvent): void => { this.handleArkUiIslandEvent(event); },
          onSetOpen: (open: boolean, reason: string): void => { this.setArkUiIslandOpen(open, reason); },
          customContent: () => { this.arkUiIslandContent(); },
        })
      }

      this.overlayContent()

      if (this.previewBannerText.length > 0) {
        Text(this.previewBannerText)
          .fontSize(12).fontColor('#FFFFFF').backgroundColor('#CC000000').borderRadius(14)
          .padding({ left: 12, right: 12, top: 6, bottom: 6 }).margin({ top: 8, left: 12 }).zIndex(30)
      }
    }
    .width('100%').height('100%')
  }
}
