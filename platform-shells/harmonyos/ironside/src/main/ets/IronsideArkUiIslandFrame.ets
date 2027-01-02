// IronsideArkUiIslandFrame.ets
// Rect-clipped ArkUI container that hosts real ArkUI pages/components as a Native Island
// above the Ironside GPU surface (ADR-0048 decision 4).

@Component
export struct IronsideArkUiIslandFrame {
  @Prop islandId: string = 'arkui-island';
  @Prop rectX: number = 0;
  @Prop rectY: number = 0;
  @Prop rectWidth: number = 320;
  @Prop rectHeight: number = 420;
  @Prop visible: boolean = true;
  @Prop isDark: boolean = false;
  @Prop title: string = 'ArkUI Native Island';
  onFocusChanged: (focused: boolean) => void = (_focused: boolean) => {};
  onLifecycle: (phase: string) => void = (_phase: string) => {};
  @BuilderParam content: () => void = this.emptyContent;

  @Builder
  emptyContent() {
  }

  aboutToAppear(): void {
    this.onLifecycle('mounted');
  }

  aboutToDisappear(): void {
    this.onLifecycle('destroyed');
  }

  build() {
    if (this.visible) {
      Stack({ alignContent: Alignment.TopStart }) {
        this.content()
      }
      .id(`ironside_arkui_island_${this.islandId}`)
      .position({ x: this.rectX, y: this.rectY })
      .width(this.rectWidth)
      .height(this.rectHeight)
      .clip(true)
      .borderRadius(22)
      .backgroundColor(this.isDark ? '#1E222C' : '#FBF6EA')
      .border({
        width: 1,
        color: this.isDark ? 'rgba(255, 255, 255, 0.18)' : 'rgba(15, 23, 42, 0.14)',
      })
      .shadow({
        radius: 28,
        color: 'rgba(15, 23, 42, 0.32)',
        offsetX: 0,
        offsetY: 10,
      })
      .zIndex(10)
      .focusable(true)
      .focusOnTouch(true)
      .onFocus(() => {
        this.onFocusChanged(true);
      })
      .onBlur(() => {
        this.onFocusChanged(false);
      })
      .accessibilityLevel('auto')
      .accessibilityText(this.title)
      .accessibilityDescription('Real ArkUI component island overlaid on Ironside GPU content')
    }
  }
}
