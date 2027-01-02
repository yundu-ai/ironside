// IronsideArkUiIslandDemoPanel.ets
// Reusable ArkUI settings/detail panel for bidirectional mixed rendering: native
// Button/Toggle/TextInput/List controls hosted as an Island over Ironside's GPU surface.
// Events are forwarded to the host through onIslandEvent for engine/a11y dispatch.

import { ArkUiIslandEvent } from './IronsideArkUiIslandHost';

export interface ArkUiIslandSectionOption {
  value: string;
  slug: string;
  label: string;
  subtitle: string;
  a11yLabel: string;
}

const DEFAULT_ISLAND_OPTIONS: ArkUiIslandSectionOption[] = [
  {
    value: 'section:primary',
    slug: 'primary',
    label: 'Primary',
    subtitle: 'GPU surface section: primary',
    a11yLabel: '切换到 Primary 页面',
  },
  {
    value: 'section:compose',
    slug: 'compose',
    label: 'Compose',
    subtitle: 'GPU surface sheet: compose',
    a11yLabel: '切换新建面板',
  },
  {
    value: 'section:library',
    slug: 'library',
    label: 'Library',
    subtitle: 'GPU surface section: library',
    a11yLabel: '切换到 Library 页面',
  },
  {
    value: 'section:history',
    slug: 'history',
    label: 'History',
    subtitle: 'GPU surface section: history',
    a11yLabel: '切换到 History 页面',
  },
];

@Component
export struct IronsideArkUiIslandDemoPanel {
  @Prop islandId: string = 'arkui-island';
  @Prop panelTitle: string = 'ArkUI Island';
  @Prop isDark: boolean = false;
  @Prop engineRevision: number = 0;
  @Prop statusLine: string = 'idle';
  @Prop mountGeneration: number = 0;
  @Prop activeTabValue: string = 'section:primary';
  options: ArkUiIslandSectionOption[] = DEFAULT_ISLAND_OPTIONS;
  @Prop a11yActionButtonText: string = 'A11y action -> Primary';
  @Prop a11yActionTargetKey: string = 'app/action/primary';
  @Prop a11yActionAccessibilityText: string = '无障碍动作：触发默认语义节点';
  @Prop a11yActionAccessibilityDescription: string = 'Dispatches Ironside accessibility click action';
  onIslandEvent: (event: ArkUiIslandEvent) => void = (_event: ArkUiIslandEvent) => {};
  onClose: () => void = () => {};

  @State filterText: string = '';
  @State showDetails: boolean = true;
  @State localEventCount: number = 0;
  @State lastEventLabel: string = 'none';

  private ink(): string {
    return this.isDark ? '#F5F7FA' : '#1C1917';
  }

  private subInk(): string {
    return this.isDark ? '#A7B0C0' : '#78716C';
  }

  private fieldBg(): string {
    return this.isDark ? '#2A303C' : '#FFFFFF';
  }

  private rowBg(): string {
    return this.isDark ? '#343B49' : '#F7F1E6';
  }

  private accent(): string {
    return this.isDark ? '#F5D96B' : '#F2C94C';
  }

  private accentInk(): string {
    return '#111418';
  }

  private revisionLabel(): string {
    return this.engineRevision >= 0 ? `Rev #${this.engineRevision}` : 'Rev n/a';
  }

  private filteredOptions(): ArkUiIslandSectionOption[] {
    const query = this.filterText.trim().toLowerCase();
    if (query.length === 0) {
      return this.options;
    }
    return this.options.filter((opt: ArkUiIslandSectionOption): boolean => {
      return opt.label.toLowerCase().includes(query) ||
        opt.subtitle.toLowerCase().includes(query) ||
        opt.slug.toLowerCase().includes(query);
    });
  }

  private emitSelection(value: string): void {
    this.localEventCount += 1;
    this.lastEventLabel = `selection_changed ${value}`;
    const event: ArkUiIslandEvent = {
      islandId: this.islandId,
      kind: 'selection_changed',
      action: 'tap',
      value: value,
      widgetId: 0,
      source: 'pointer',
    };
    this.onIslandEvent(event);
  }

  private emitTextChanged(value: string): void {
    this.localEventCount += 1;
    this.lastEventLabel = `text_changed "${value}"`;
    const event: ArkUiIslandEvent = {
      islandId: this.islandId,
      kind: 'text_changed',
      action: 'filter',
      value: value,
      widgetId: 0,
      source: 'input',
    };
    this.onIslandEvent(event);
  }

  private emitSwitchToggled(checked: boolean): void {
    this.localEventCount += 1;
    this.lastEventLabel = `switch_toggled ${checked ? 'on' : 'off'}`;
    const event: ArkUiIslandEvent = {
      islandId: this.islandId,
      kind: 'switch_toggled',
      action: 'toggle',
      checked: checked,
      widgetId: 0,
      source: 'pointer',
    };
    this.onIslandEvent(event);
  }

  private emitA11yAction(targetKey: string): void {
    this.localEventCount += 1;
    this.lastEventLabel = `a11y_action ${targetKey}`;
    const event: ArkUiIslandEvent = {
      islandId: this.islandId,
      kind: 'a11y_action',
      action: 'click',
      targetKey: targetKey,
      source: 'accessibility',
    };
    this.onIslandEvent(event);
  }

  private emitFocus(action: string, focused: boolean): void {
    const event: ArkUiIslandEvent = {
      islandId: this.islandId,
      kind: focused ? 'focus' : 'blur',
      action: action,
      source: 'input',
    };
    this.onIslandEvent(event);
  }

  build() {
    Column() {
      Row() {
        Column() {
          Text(this.panelTitle)
            .fontSize(16)
            .fontWeight(FontWeight.Bold)
            .fontColor(this.ink())
          Text(`real ArkUI · mount #${this.mountGeneration}`)
            .fontSize(10)
            .fontColor(this.subInk())
            .margin({ top: 1 })
        }
        .alignItems(HorizontalAlign.Start)
        .layoutWeight(1)

        Button('Close')
          .id('arkui_island_close')
          .type(ButtonType.Capsule)
          .height(30)
          .fontSize(12)
          .fontColor(this.isDark ? '#10141C' : '#FFFFFF')
          .backgroundColor(this.isDark ? '#F5F7FA' : '#111418')
          .padding({ left: 12, right: 12 })
          .accessibilityText('关闭 ArkUI 原生岛')
          .accessibilityDescription('Hides the ArkUI Native Island and restores GPU interaction')
          .onClick(() => {
            this.onClose();
          })
      }
      .width('100%')
      .alignItems(VerticalAlign.Center)

      Column() {
        Row({ space: 8 }) {
          Text(this.revisionLabel())
            .id('arkui_island_revision')
            .fontSize(11)
            .fontWeight(FontWeight.Bold)
            .fontColor(this.ink())
          Text(this.statusLine)
            .id('arkui_island_status_line')
            .fontSize(11)
            .fontColor(this.subInk())
            .maxLines(1)
            .textOverflow({ overflow: TextOverflow.Ellipsis })
            .layoutWeight(1)
        }
        .width('100%')

        Text(`mount #${this.mountGeneration} · active ${this.activeTabValue} · events ${this.localEventCount}`)
          .id('arkui_island_mount')
          .fontSize(10)
          .fontColor(this.subInk())
          .margin({ top: 2 })
          .width('100%')
      }
      .width('100%')
      .padding({ left: 8, right: 8, top: 6, bottom: 6 })
      .borderRadius(12)
      .backgroundColor(this.fieldBg())
      .margin({ top: 6 })

      TextInput({ text: this.filterText, placeholder: 'Filter Island sections...' })
        .id('arkui_island_filter')
        .height(36)
        .fontSize(13)
        .fontColor(this.ink())
        .placeholderColor(this.subInk())
        .backgroundColor(this.fieldBg())
        .borderRadius(10)
        .padding({ left: 10, right: 10 })
        .margin({ top: 8 })
        .enterKeyType(EnterKeyType.Done)
        .accessibilityText('筛选 ArkUI 岛选项')
        .accessibilityDescription('TextInput filter for the real ArkUI List below')
        .onFocus(() => {
          this.emitFocus('filter_input', true);
        })
        .onBlur(() => {
          this.emitFocus('filter_input', false);
        })
        .onChange((value: string) => {
          this.filterText = value;
          this.emitTextChanged(value);
        })

      Row() {
        Text('Show event details')
          .fontSize(12)
          .fontColor(this.ink())
          .layoutWeight(1)
        Toggle({ type: ToggleType.Switch, isOn: this.showDetails })
          .id('arkui_island_toggle')
          .width(44)
          .height(24)
          .accessibilityText('切换 ArkUI 岛事件详情')
          .accessibilityDescription('ArkUI Toggle forwarding switch_toggled to the Ironside engine')
          .onChange((isOn: boolean) => {
            this.showDetails = isOn;
            this.emitSwitchToggled(isOn);
          })
      }
      .width('100%')
      .height(34)
      .margin({ top: 6 })

      List({ space: 4 }) {
        ForEach(
          this.filteredOptions(),
          (opt: ArkUiIslandSectionOption) => {
            ListItem() {
              Row() {
                Column() {
                  Text(opt.label)
                    .fontSize(13)
                    .fontWeight(this.activeTabValue === opt.value ? FontWeight.Bold : FontWeight.Medium)
                    .fontColor(this.activeTabValue === opt.value ? this.accentInk() : this.ink())
                  Text(opt.subtitle)
                    .fontSize(10)
                    .fontColor(this.activeTabValue === opt.value ? '#42403A' : this.subInk())
                }
                .alignItems(HorizontalAlign.Start)
                .layoutWeight(1)

                Text(this.activeTabValue === opt.value ? 'active' : 'tap')
                  .fontSize(10)
                  .fontWeight(FontWeight.Medium)
                  .fontColor(this.activeTabValue === opt.value ? this.accentInk() : this.subInk())
              }
              .id(`arkui_island_tab_${opt.slug}`)
              .width('100%')
              .height(32)
              .padding({ left: 10, right: 10 })
              .borderRadius(10)
              .backgroundColor(this.activeTabValue === opt.value ? this.accent() : this.rowBg())
              .focusable(true)
              .accessibilityText(opt.a11yLabel)
              .accessibilityDescription(opt.subtitle)
              .onClick(() => {
                this.emitSelection(opt.value);
              })
            }
          },
          (opt: ArkUiIslandSectionOption) => opt.value
        )
      }
      .id('arkui_island_list')
      .width('100%')
      .height(140)
      .margin({ top: 6 })

      Button(this.a11yActionButtonText)
        .id('arkui_island_a11y_action')
        .width('100%')
        .height(32)
        .fontSize(12)
        .fontWeight(FontWeight.Medium)
        .fontColor(this.isDark ? '#10141C' : '#FFFFFF')
        .backgroundColor(this.isDark ? '#F5D96B' : '#2F6BFF')
        .margin({ top: 6 })
        .accessibilityText(this.a11yActionAccessibilityText)
        .accessibilityDescription(this.a11yActionAccessibilityDescription)
        .onClick(() => {
          this.emitA11yAction(this.a11yActionTargetKey);
        })

      if (this.showDetails) {
        Text(`local event: ${this.lastEventLabel}`)
          .id('arkui_island_event_detail')
          .fontSize(10)
          .fontColor(this.subInk())
          .maxLines(1)
          .textOverflow({ overflow: TextOverflow.Ellipsis })
          .margin({ top: 6 })
          .width('100%')
      }
    }
    .width('100%')
    .height('100%')
    .padding(12)
    .alignItems(HorizontalAlign.Start)
  }
}
