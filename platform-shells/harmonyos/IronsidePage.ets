import { common } from '@kit.AbilityKit';
import ironsideNative from 'libironside_napi.so';
import {
  IronsideA11yActionRequest,
  IronsideImeContext,
  IronsideImeRect,
  IronsidePreviewViewportMetrics,
} from './ironside/src/main/ets/IronsideHostContracts';
import { IronsideHostAccessibilityRelay } from './ironside/src/main/ets/IronsideHostA11yRelay';
import { IronsideHostImeBridge } from './ironside/src/main/ets/IronsideHostImeBridge';
import { IronsideHostFrameLoop } from './ironside/src/main/ets/IronsideHostFrameLoop';
import { NativeControlOverlayItem } from './ironside/src/main/ets/IronsideNativeControlOverlay';
import {
  IronsideNativeIslandHost,
  NativeControlModel,
} from './ironside/src/main/ets/IronsideNativeIslandHost';
import { IronsideOsCapabilitiesBridge } from './ironside/src/main/ets/IronsideOsCapabilities';

export { IronsidePreviewViewportMetrics, IronsideA11yActionRequest } from './ironside/src/main/ets/IronsideHostContracts';

@Entry
@Component
export struct IronsidePage {
  private xComponentController: XComponentController = new XComponentController();
  private imeBridge: IronsideHostImeBridge = new IronsideHostImeBridge();
  private a11yRelay: IronsideHostAccessibilityRelay = new IronsideHostAccessibilityRelay();
  private osCapabilities: IronsideOsCapabilitiesBridge = new IronsideOsCapabilitiesBridge();
  private nativeIslandHost: IronsideNativeIslandHost = new IronsideNativeIslandHost();
  private frameLoop: IronsideHostFrameLoop = new IronsideHostFrameLoop();
  private alive: boolean = false;
  private lastSafeAreaLogical: [number, number, number, number] = [0, 0, 0, 0];
  private previewUriHandler: ((uri: string) => void) | null = null;
  private previewDisconnectHandler: (() => void) | null = null;
  private previewControlEventHandler: ((eventJson: string) => void) | null = null;
  registeredAppName: string = '';

  @State a11ySummary: string = 'Ironside Surface';
  @State a11yFocusedLabel: string = '';
  @State imeProxyText: string = '';
  @State nativeControls: NativeControlModel[] = [];
  @State previewBannerText: string = '';
  @StorageProp('currentColorMode') @Watch('onColorModeChange') currentColorMode: number = 1;

  private createAppWithFallback(): void {
    if (
      this.registeredAppName.length > 0 &&
      ironsideNative.createRegistered(this.registeredAppName) === 0
    ) {
      return;
    }
    if (ironsideNative.createDefaultRegistered() === 0) {
      return;
    }
    ironsideNative.createTodoKernel();
  }

  aboutToAppear(): void {
    this.alive = true;
    this.frameLoop.resetClock();
    try {
      const ctx = getContext(this) as common.UIAbilityContext;
      this.osCapabilities.attachContext(ctx);
    } catch {
      // Context optional during headless preview.
    }
    ironsideNative.setDisplayScale(vp2px(1));
    this.createAppWithFallback();
    this.registerOsCapabilityHandler();
    this.syncColorScheme();
    this.registerImeListeners();
    // N-API bridge delivers worker wakeups via `napi_call_threadsafe_function(..., napi_tsfn_nonblocking)`.
    // Never synchronously block the ArkUI main thread inside the native callback.
    ironsideNative.registerRedrawCallback(() => {
      if (!this.alive) {
        return;
      }
      this.frameLoop.markDirty();
      this.ensureAnimationTickLoop();
    });
  }

  onPageShow(): void {
    ironsideNative.resumeSurface();
    this.syncAndRenderWithBridges();
    this.ensureAnimationTickLoop();
  }

  onPageHide(): void {
    this.frameLoop.stop();
    this.imeBridge.detach();
    this.nativeIslandHost.suspendBackground();
    this.nativeControls = this.nativeIslandHost.controlModels();
    // Clears focus, releases active EditLeases, and drops GPU surface while keeping KernelHandle alive.
    ironsideNative.onBackground();
  }

  aboutToDisappear(): void {
    this.alive = false;
    this.previewDisconnectHandler?.();
    this.frameLoop.stop();
    this.imeBridge.unregisterListeners();
    this.imeBridge.detach();
    this.nativeIslandHost.unmountAll();
    this.nativeControls = [];
    ironsideNative.clearOsCapabilityHandler();
    ironsideNative.clearRedrawCallback();
    ironsideNative.clearHapticCallback();
    ironsideNative.destroy();
  }

  private registerOsCapabilityHandler(): void {
    ironsideNative.registerOsCapabilityHandler((requestJson: string): string => {
      return this.executeNativeOsCapabilityJson(requestJson);
    });
  }

  /** Deep Link / App Linking intake hook invoked from `EntryAbility.onCreate` / `onNewWant`. */
  handleIncomingUri(uri: string): void {
    if (uri.startsWith('ironside-dev://')) {
      this.previewUriHandler?.(uri);
      return;
    }
    this.osCapabilities.enqueueIncomingUri(uri);
    if (this.alive) {
      this.syncAndRenderWithBridges();
    }
  }

  /** Registers optional debug-only live preview callbacks (zero Debug class references in Release). */
  registerPreviewHooks(
    onPreviewUri: (uri: string) => void,
    onDisconnect: () => void,
    onControlEvent: (eventJson: string) => void,
  ): void {
    this.previewUriHandler = onPreviewUri;
    this.previewDisconnectHandler = onDisconnect;
    this.previewControlEventHandler = onControlEvent;
  }

  /** Captures current viewport metrics for Debug Live Preview `hello` / `viewport_changed`. */
  capturePreviewViewport(): IronsidePreviewViewportMetrics {
    const scale = Math.max(1, vp2px(1));
    return {
      logical_width: 390,
      logical_height: 844,
      scale_factor: scale,
      safe_area: this.lastSafeAreaLogical,
      platform: 'harmonyos',
      dark_mode: this.currentColorMode === 0,
      font_scale: 1.0,
      reduce_motion: false,
    };
  }

  applyPreviewSceneJson(wrappedSceneJson: string): void {
    if (!this.alive || wrappedSceneJson.length === 0) {
      return;
    }
    this.previewDisconnectHandler?.();
    this.setPreviewRebuildingBanner(
      'Preview Error (renderer_capability_missing): HarmonyOS Live Preview is experimentally gated (ADR-0053)'
    );
  }

  applyPreviewNativeControls(controlsJson: string): void {
    if (!this.alive || controlsJson.length === 0) {
      return;
    }
    this.nativeControls = this.nativeIslandHost.syncFromEngineJson(controlsJson);
  }

  setPreviewRebuildingBanner(reason: string | null): void {
    this.previewBannerText = reason ? reason.trim() : '';
  }

  /** Native 8-domain OS capability callback entry ready for N-API host binding. */
  executeNativeOsCapabilityJson(requestJson: string): string {
    return this.osCapabilities.executeNativeRequestJson(requestJson);
  }

  onColorModeChange(): void {
    this.syncColorScheme();
  }

  private syncColorScheme(): void {
    // OHOS ConfigurationConstant.ColorMode: COLOR_MODE_DARK = 0, COLOR_MODE_LIGHT = 1
    const isDark = this.currentColorMode === 0;
    if (ironsideNative.setSystemColorScheme(isDark) === 1) {
      this.syncAndRenderWithBridges();
    }
  }

  private syncAndRenderWithBridges(): void {
    this.syncNativeControlsFromEngine();
    ironsideNative.syncAndRender();
    this.syncNativeControlsFromEngine();
    this.imeBridge.syncSoftKeyboardBridge();
    this.imeBridge.syncCursorInfo();
    const a11yPresentation = this.a11yRelay.sync();
    if (a11yPresentation !== null) {
      this.a11ySummary = a11yPresentation.summary;
      this.a11yFocusedLabel = a11yPresentation.focusedLabel;
    }
  }

  private syncNativeControlsFromEngine(): void {
    const raw = ironsideNative.exportNativeControlsJson();
    if (raw !== null && raw !== undefined) {
      this.nativeControls = this.nativeIslandHost.syncFromEngineJson(raw);
    }
  }

  private dispatchNativeControlEvent(eventJson: string): void {
    this.previewControlEventHandler?.(eventJson);
    ironsideNative.dispatchNativeControlEventJson(eventJson);
    this.frameLoop.markDirty();
    this.ensureAnimationTickLoop();
  }

  private handleXComponentSurfaceLoaded(): void {
    if (!this.alive) {
      return;
    }
    ironsideNative.setDisplayScale(vp2px(1));
    ironsideNative.resumeSurface();
    this.imeBridge.resetCursorKey();
    this.syncColorScheme();
    this.syncAndRenderWithBridges();
    this.ensureAnimationTickLoop();
  }

  private handleXComponentSurfaceDestroyed(): void {
    this.frameLoop.stop();
    this.imeBridge.resetCursorKey();
    this.imeBridge.detach();
    this.nativeIslandHost.suspendBackground();
    this.nativeControls = this.nativeIslandHost.controlModels();
    ironsideNative.onBackground();
  }

  private registerImeListeners(): void {
    this.imeBridge.registerListeners({
      isAlive: (): boolean => this.alive,
      updatePreedit: (text: string, cursorStart: number, cursorEnd: number): void => {
        this.updateImePreedit(text, cursorStart, cursorEnd);
      },
      commitText: (text: string): void => {
        this.commitImeText(text);
      },
      backspace: (): void => {
        this.dispatchBackspace();
      },
      submit: (): void => {
        this.dispatchSubmit();
      },
      queryTextContext: (maxBefore: number, maxAfter: number): IronsideImeContext | null => {
        return this.queryImeTextContext(maxBefore, maxAfter);
      },
    });
  }

  queryImeCaretRect(): IronsideImeRect | null {
    return this.imeBridge.queryCaretRect();
  }

  queryImeTextContext(maxBeforeChars: number = 256, maxAfterChars: number = 256): IronsideImeContext | null {
    return this.imeBridge.queryTextContext(maxBeforeChars, maxAfterChars);
  }

  updateSafeAreaInsets(top: number, right: number, bottom: number, left: number): void {
    this.lastSafeAreaLogical = [top, right, bottom, left];
    ironsideNative.setSafeAreaInsets(top, right, bottom, left);
    this.syncAndRenderWithBridges();
  }

  updateSoftKeyboardHeight(logicalHeight: number): void {
    ironsideNative.setSoftKeyboardHeight(logicalHeight);
    this.syncAndRenderWithBridges();
  }

  commitImeText(text: string): void {
    ironsideNative.textInput(text);
    this.syncAndRenderWithBridges();
  }

  updateImePreedit(text: string, cursorStart: number = -1, cursorEnd: number = -1): void {
    ironsideNative.onImePreedit(text, cursorStart, cursorEnd);
    this.syncAndRenderWithBridges();
  }

  dispatchBackspace(): void {
    ironsideNative.backspace();
    this.syncAndRenderWithBridges();
  }

  dispatchSubmit(): void {
    ironsideNative.submit();
    this.syncAndRenderWithBridges();
  }

  dispatchSpecialKey(keyCode: number): void {
    ironsideNative.onKeySpecial(keyCode);
    this.syncAndRenderWithBridges();
  }

  exportA11ySnapshotJson(): string | null {
    return this.a11yRelay.exportSnapshotJson();
  }

  dispatchA11yActionJson(actionJson: string): number {
    const rc = this.a11yRelay.dispatchActionJson(actionJson);
    if (rc === 0) {
      this.syncAndRenderWithBridges();
    }
    return rc;
  }

  dispatchA11yAction(request: IronsideA11yActionRequest): number {
    return this.dispatchA11yActionJson(JSON.stringify(request));
  }

  queryPendingApprovalsJson(): string {
    return ironsideNative.pendingApprovalsJson();
  }

  submitApprovalDecision(approvalId: number, approve: boolean, reason: string = ''): number {
    const rc = ironsideNative.decideApproval(approvalId, approve, reason);
    this.syncAndRenderWithBridges();
    return rc;
  }

  private ensureAnimationTickLoop(): void {
    this.frameLoop.ensureRunning(
      (): boolean => this.alive,
      (): void => {
        this.syncAndRenderWithBridges();
      }
    );
  }

  build() {
    Stack({ alignContent: Alignment.TopStart }) {
      TextInput({ text: this.imeProxyText })
        .width(0)
        .height(0)
        .opacity(0)
        .onChange((value: string) => {
          if (value.length > 0) {
            this.commitImeText(value);
            this.imeProxyText = '';
          }
        })
        .onSubmit(() => {
          this.dispatchSubmit();
        })

      XComponent({
        id: 'ironside_xcomponent',
        type: XComponentType.SURFACE,
        libraryname: 'ironside_napi',
        controller: this.xComponentController,
      })
        .width('100%')
        .height('100%')
        .onLoad(() => {
          this.handleXComponentSurfaceLoaded();
        })
        .onDestroy(() => {
          this.handleXComponentSurfaceDestroyed();
        })
        .accessibilityText(this.a11ySummary)
        .accessibilityDescription(this.a11yFocusedLabel)

      Text('')
        .width('100%')
        .height('100%')
        .hitTestBehavior(HitTestMode.Block)
        .id('ironside_surface')
        .focusable(true)
        .focusOnTouch(true)
        .accessibilityLevel('no')
        .onTouch((event: TouchEvent) => {
          const nowMs = this.frameLoop.currentTimestampMs();
          let dirty = false;
          if (event.touches.length <= 1) {
            const touch = event.changedTouches[0] ?? event.touches[0];
            if (touch) {
              if (touch.type === TouchType.Down) {
                if (this.nativeIslandHost.onGpuSurfaceTouch() !== null) {
                  this.getUIContext().getFocusController().requestFocus('ironside_surface');
                }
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
          if (dirty) {
            this.frameLoop.markDirty();
          }
          this.ensureAnimationTickLoop();
        })

      ForEach(
        this.nativeControls,
        (ctrl: NativeControlModel) => {
          NativeControlOverlayItem({
            ctrl: ctrl,
            nativeIslandHost: this.nativeIslandHost,
            onDispatchEvent: (eventJson: string) => {
              this.dispatchNativeControlEvent(eventJson);
            },
          })
        },
        (ctrl: NativeControlModel) => `${ctrl.id}_${ctrl.kind}_${ctrl.returnKey}`
      )

      if (this.previewBannerText.length > 0) {
        Text(this.previewBannerText)
          .fontSize(12)
          .fontColor('#FFFFFF')
          .backgroundColor('#CC000000')
          .borderRadius(14)
          .padding({ left: 12, right: 12, top: 6, bottom: 6 })
          .margin({ top: 8, left: 12 })
      }
    }
    .width('100%')
    .height('100%')
  }
}
