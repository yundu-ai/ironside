import ironsideNative from 'libironside_ui.so';

/**
 * Ironside HarmonyOS ArkUI XComponent 最小薄壳模板（ADR-0011）。
 * 仅向 Rust AppController（经 N-API）转发 OHNativeWindow、尺寸倍率、单指触摸与前后台生命周期。
 */
@Entry
@Component
struct IronsidePage {
  private xComponentController: XComponentController = new XComponentController();

  onPageShow(): void {
    ironsideNative.resumeSurface();
    ironsideNative.renderFrame();
  }

  onPageHide(): void {
    ironsideNative.detachSurface();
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
            ironsideNative.renderFrame();
          }
        })
    }
    .width('100%')
    .height('100%')
  }
}
