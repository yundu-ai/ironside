import ironsideNative from 'libironside_ui.so';

@Entry
@Component
struct IronsidePage {
  private xComponentController: XComponentController = new XComponentController();
  private alive: boolean = false;

  aboutToAppear(): void {
    this.alive = true;
    ironsideNative.createTodoKernel();
    // N-API bridge delivers worker wakeups via `napi_call_threadsafe_function(..., napi_tsfn_nonblocking)`.
    // Never synchronously block the ArkUI main thread inside the native callback.
    ironsideNative.registerRedrawCallback(() => {
      if (!this.alive) {
        return;
      }
      ironsideNative.syncAndRender();
    });
  }

  onPageShow(): void {
    ironsideNative.resumeSurface();
    ironsideNative.syncAndRender();
  }

  onPageHide(): void {
    // Clears focus, releases active EditLeases, and drops GPU surface while keeping KernelHandle alive.
    ironsideNative.onBackground();
  }

  aboutToDisappear(): void {
    this.alive = false;
    ironsideNative.clearRedrawCallback();
    ironsideNative.destroy();
  }

  commitImeText(text: string): void {
    ironsideNative.onTextInput(text);
    ironsideNative.syncAndRender();
  }

  dispatchBackspace(): void {
    ironsideNative.onBackspace();
    ironsideNative.syncAndRender();
  }

  dispatchSubmit(): void {
    ironsideNative.onSubmit();
    ironsideNative.syncAndRender();
  }

  dispatchSpecialKey(keyCode: number): void {
    ironsideNative.onKeySpecial(keyCode);
    ironsideNative.syncAndRender();
  }

  queryPendingApprovalsJson(): string {
    return ironsideNative.pendingApprovalsJson();
  }

  submitApprovalDecision(approvalId: number, approve: boolean, reason: string = ''): number {
    const rc = ironsideNative.decideApproval(approvalId, approve, reason);
    ironsideNative.syncAndRender();
    return rc;
  }

  build() {
    Column() {
      XComponent({
        id: 'ironside_xcomponent',
        type: XComponentType.SURFACE,
        libraryname: 'ironside_ui',
        controller: this.xComponentController,
      })
        .width('100%')
        .height('100%')
        .onTouch((event: TouchEvent) => {
          const touch = event.touches[0];
          if (touch) {
            ironsideNative.onTouch(touch.type, touch.x, touch.y);
            ironsideNative.syncAndRender();
          }
        })
    }
    .width('100%')
    .height('100%')
  }
}
