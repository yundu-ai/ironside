// Index.ets
// Main ArkUI entry page hosting the pure-native Ironside embedder (zero ArkWeb).
// Daypulse-specific overlays (floating TabBar and ArkUI Island section catalog) live strictly
// in this business app shell while `@ironside/shell` stays 100% app-agnostic (ADR-0054).

import {
  ArkUiIslandEvent,
  ArkUiIslandSectionOption,
  IronsideArkUiIslandDemoPanel,
  IronsideHostController,
  IronsideHostOverlayState,
  IronsideHostView,
} from '@ironside/shell';
import { DaypulseGlassTabBar } from '../components/DaypulseGlassTabBar';

const DAYPULSE_ISLAND_ID = 'daypulse-settings';

const DAYPULSE_ISLAND_OPTIONS: ArkUiIslandSectionOption[] = [
  {
    value: 'tab:today',
    slug: 'today',
    label: 'Today',
    subtitle: 'Daypulse GPU tab: today',
    a11yLabel: '切换到 Daypulse 的 Today 页面',
  },
  {
    value: 'tab:sheet',
    slug: 'sheet',
    label: 'New session',
    subtitle: 'Daypulse GPU sheet: toggle',
    a11yLabel: '切换 Daypulse 的新建记录面板',
  },
  {
    value: 'tab:shelf',
    slug: 'shelf',
    label: 'My shelf',
    subtitle: 'Daypulse GPU tab: my_shelf',
    a11yLabel: '切换到 Daypulse 的 My shelf 页面',
  },
  {
    value: 'tab:history',
    slug: 'history',
    label: 'History',
    subtitle: 'Daypulse GPU tab: history',
    a11yLabel: '切换到 Daypulse 的 History 页面',
  },
];

@Entry
@Component
struct Index {
  private hostController: IronsideHostController = new IronsideHostController();
  @State activeTabId: string = 'tab:today';
  @State hasVisibleNativeControls: boolean = false;
  @State safeBottomVp: number = 24;
  @State isDark: boolean = false;
  @State engineRevision: number = -1;
  @State arkUiIslandStatusText: string = 'idle';
  @State arkUiIslandMountGeneration: number = 0;

  private handleHostStateChanged(state: IronsideHostOverlayState): void {
    this.hasVisibleNativeControls = state.hasVisibleNativeControls;
    this.safeBottomVp = state.safeBottomVp;
    this.isDark = state.isDark;
    this.engineRevision = state.engineRevision;
    this.arkUiIslandStatusText = state.arkUiIslandStatusText;
    this.arkUiIslandMountGeneration = state.arkUiIslandMountGeneration;
  }

  private handleDaypulseTabSelect(tabId: string): void {
    if (tabId !== 'tab:sheet') {
      this.activeTabId = tabId;
    }
    this.hostController.selectNativeControl(tabId, 0);
  }

  private handleDaypulseIslandEventHandled(event: ArkUiIslandEvent, rc: number): void {
    if (event.kind === 'selection_changed' && event.value !== undefined) {
      if (event.value === 'tab:today' || event.value === 'tab:shelf' || event.value === 'tab:history') {
        this.activeTabId = event.value;
      }
      return;
    }
    if (event.kind === 'a11y_action' && rc === 0 && event.targetKey !== undefined) {
      if (event.targetKey === 'daypulse/nav/today' || event.targetKey === 'daypulse/today/recap') {
        this.activeTabId = 'tab:today';
      } else if (event.targetKey === 'daypulse/nav/my_shelf') {
        this.activeTabId = 'tab:shelf';
      } else if (event.targetKey === 'daypulse/nav/history') {
        this.activeTabId = 'tab:history';
      }
    }
  }

  @Builder
  buildDaypulseOverlay() {
    Row() {
      DaypulseGlassTabBar({
        activeTabId: this.activeTabId,
        hidden: this.hasVisibleNativeControls,
        safeBottomVp: this.safeBottomVp,
        isDark: this.isDark,
        onSelect: (tabId: string): void => {
          this.handleDaypulseTabSelect(tabId);
        },
      })
    }
    .width('100%')
    .justifyContent(FlexAlign.Center)
    .position({ x: 0, y: '100%' })
    .markAnchor({ x: 0, y: '100%' })
    .zIndex(20)
  }

  @Builder
  buildDaypulseIslandPanel() {
    IronsideArkUiIslandDemoPanel({
      islandId: DAYPULSE_ISLAND_ID,
      panelTitle: 'Daypulse ArkUI Island',
      isDark: this.isDark,
      engineRevision: this.engineRevision,
      statusLine: this.arkUiIslandStatusText,
      mountGeneration: this.arkUiIslandMountGeneration,
      activeTabValue: this.activeTabId,
      options: DAYPULSE_ISLAND_OPTIONS,
      a11yActionButtonText: 'A11y action -> Weekly recap',
      a11yActionTargetKey: 'daypulse/today/recap',
      a11yActionAccessibilityText: '无障碍动作：打开 Daypulse Weekly recap',
      a11yActionAccessibilityDescription: 'Dispatches Ironside accessibility click for daypulse/today/recap',
      onIslandEvent: (event: ArkUiIslandEvent): void => {
        this.hostController.handleArkUiIslandEvent(event);
      },
      onClose: (): void => {
        this.hostController.setArkUiIslandOpen(false, 'panel_close');
      },
    })
  }

  build() {
    Column() {
      IronsideHostView({
        registeredAppName: 'daypulse',
        controller: this.hostController,
        arkUiIslandEnabled: true,
        arkUiIslandId: DAYPULSE_ISLAND_ID,
        arkUiIslandTitle: 'Daypulse ArkUI Island',
        useCustomArkUiIslandContent: true,
        onHostStateChanged: (state: IronsideHostOverlayState): void => {
          this.handleHostStateChanged(state);
        },
        onArkUiIslandEventHandled: (event: ArkUiIslandEvent, rc: number): void => {
          this.handleDaypulseIslandEventHandled(event, rc);
        },
        overlayContent: () => {
          this.buildDaypulseOverlay()
        },
        arkUiIslandContent: () => {
          this.buildDaypulseIslandPanel()
        },
      })
    }
    .width('100%')
    .height('100%')
  }
}
