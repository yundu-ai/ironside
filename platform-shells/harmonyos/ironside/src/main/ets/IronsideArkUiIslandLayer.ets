// IronsideArkUiIslandLayer.ets
// Reusable ArkUI Native Island overlay layer (frame + panel + toggle pill) rendered
// above the Ironside GPU surface when `arkUiIslandEnabled` is active (ADR-0048 decision 4).

import { IronsideArkUiIslandFrame } from './IronsideArkUiIslandFrame';
import { IronsideArkUiIslandDemoPanel } from './IronsideArkUiIslandDemoPanel';
import { ArkUiIslandEvent, ArkUiIslandRect } from './IronsideArkUiIslandHost';

@Component
export struct IronsideArkUiIslandLayer {
  @Prop islandId: string = 'arkui-island';
  @Prop title: string = 'ArkUI Island';
  @Prop open: boolean = false;
  @Prop isDark: boolean = false;
  @Prop safeBottomVp: number = 24;
  @Prop engineRevision: number = -1;
  @Prop statusText: string = 'idle';
  @Prop mountGeneration: number = 0;
  @Prop rectX: number = 24;
  @Prop rectY: number = 64;
  @Prop rectWidth: number = 392;
  @Prop rectHeight: number = 456;
  useCustomContent: boolean = false;
  onFocusChanged: (focused: boolean) => void = (_focused: boolean) => {};
  onLifecycle: (phase: string) => void = (_phase: string) => {};
  onIslandEvent: (event: ArkUiIslandEvent) => void = (_event: ArkUiIslandEvent) => {};
  onSetOpen: (open: boolean, reason: string) => void = (_open: boolean, _reason: string) => {};

  @Builder
  defaultEmptyBuilder() {
  }

  @BuilderParam customContent: () => void = this.defaultEmptyBuilder;

  build() {
    Stack({ alignContent: Alignment.TopStart }) {
      if (this.open) {
        IronsideArkUiIslandFrame({
          islandId: this.islandId,
          rectX: this.rectX,
          rectY: this.rectY,
          rectWidth: this.rectWidth,
          rectHeight: this.rectHeight,
          visible: this.open,
          isDark: this.isDark,
          title: this.title,
          onFocusChanged: (focused: boolean): void => this.onFocusChanged(focused),
          onLifecycle: (phase: string): void => this.onLifecycle(phase),
        }) {
          if (this.useCustomContent) {
            this.customContent()
          } else {
            IronsideArkUiIslandDemoPanel({
              islandId: this.islandId,
              panelTitle: this.title,
              isDark: this.isDark,
              engineRevision: this.engineRevision,
              statusLine: this.statusText,
              mountGeneration: this.mountGeneration,
              onIslandEvent: (event: ArkUiIslandEvent): void => this.onIslandEvent(event),
              onClose: (): void => this.onSetOpen(false, 'panel_close'),
            })
          }
        }
      }

      Row() {
        Button(this.open ? 'Hide Island' : 'ArkUI Island')
          .type(ButtonType.Capsule)
          .height(32)
          .fontSize(12)
          .fontWeight(FontWeight.Bold)
          .fontColor(this.isDark ? '#10141C' : '#FFFFFF')
          .backgroundColor(this.isDark ? '#F5D96B' : '#111418')
          .id('ironside_arkui_island_toggle')
          .accessibilityText(this.open ? '隐藏 ArkUI 原生岛' : '显示 ArkUI 原生岛')
          .accessibilityDescription('Toggle the real ArkUI Native Island overlay')
          .onClick(() => this.onSetOpen(!this.open, 'toggle_chip'))
      }
      .padding({ bottom: this.safeBottomVp + 110 })
      .position({ x: 12, y: '100%' })
      .markAnchor({ x: 0, y: '100%' })
      .hitTestBehavior(HitTestMode.None)
      .zIndex(40)
    }
    .width('100%')
    .height('100%')
    .hitTestBehavior(HitTestMode.Transparent)
  }
}

export function resolveIslandRectOrDefault(rect: ArkUiIslandRect): ArkUiIslandRect {
  return rect;
}
