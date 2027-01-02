// DaypulseGlassTabBar.ets
// Daypulse showcase floating frosted-glass pill TabBar hosted by the HarmonyOS entry app shell.

export interface DaypulseTabItem {
  id: string;
  title: string;
  isAction: boolean;
}

const DAYPULSE_TABS: DaypulseTabItem[] = [
  { id: 'tab:today', title: 'Today', isAction: false },
  { id: 'tab:sheet', title: '+', isAction: true },
  { id: 'tab:shelf', title: 'My shelf', isAction: false },
  { id: 'tab:history', title: '10k', isAction: false },
];

@Component
export struct DaypulseGlassTabBar {
  @Prop activeTabId: string = 'tab:today';
  @Prop hidden: boolean = false;
  @Prop safeBottomVp: number = 24;
  @Prop isDark: boolean = false;
  onSelect: (tabId: string) => void = (_tabId: string) => {};

  build() {
    if (!this.hidden) {
      Row({ space: 6 }) {
        ForEach(
          DAYPULSE_TABS,
          (item: DaypulseTabItem) => {
            if (item.isAction) {
              Button(item.title)
                .type(ButtonType.Circle)
                .width(44)
                .height(44)
                .fontSize(22)
                .fontWeight(FontWeight.Bold)
                .fontColor(this.isDark ? '#10141C' : '#FFFFFF')
                .backgroundColor(this.isDark ? '#F5F7FA' : '#111418')
                .onClick(() => {
                  this.onSelect(item.id);
                })
            } else {
              Button(item.title)
                .type(ButtonType.Capsule)
                .height(44)
                .padding({ left: 16, right: 16 })
                .fontSize(14)
                .fontWeight(this.activeTabId === item.id ? FontWeight.Bold : FontWeight.Medium)
                .fontColor(
                  this.activeTabId === item.id
                    ? (this.isDark ? '#10141C' : '#FFFFFF')
                    : (this.isDark ? '#E2E8F0' : '#1E293B')
                )
                .backgroundColor(
                  this.activeTabId === item.id
                    ? (this.isDark ? '#F5F7FA' : '#111418')
                    : Color.Transparent
                )
                .onClick(() => {
                  this.onSelect(item.id);
                })
            }
          },
          (item: DaypulseTabItem) => item.id
        )
      }
      .padding({ left: 8, right: 8, top: 6, bottom: 6 })
      .borderRadius(32)
      .backgroundColor(this.isDark ? 'rgba(24, 30, 42, 0.72)' : 'rgba(255, 255, 255, 0.78)')
      .backgroundBlurStyle(BlurStyle.Thin)
      .border({
        width: 0.75,
        color: this.isDark ? 'rgba(255, 255, 255, 0.16)' : 'rgba(15, 23, 42, 0.10)',
      })
      .shadow({
        radius: 24,
        color: 'rgba(15, 23, 42, 0.18)',
        offsetX: 0,
        offsetY: 8,
      })
      .margin({ bottom: Math.max(12, this.safeBottomVp) })
    }
  }
}
