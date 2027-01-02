// IronsideHostController.ets
// Generic app-shell extension handle and state contract for IronsideHostView (ADR-0054).

import { ArkUiIslandEvent } from './IronsideArkUiIslandHost';

export interface IronsideHostOverlayState {
  hasVisibleNativeControls: boolean;
  safeBottomVp: number;
  isDark: boolean;
  engineRevision: number;
  arkUiIslandOpen: boolean;
  arkUiIslandStatusText: string;
  arkUiIslandMountGeneration: number;
}

export interface IronsideHostControllerBackend {
  dispatchNativeControlEvent: (eventJson: string) => number;
  dispatchA11yActionJson: (actionJson: string) => number;
  handleArkUiIslandEvent: (event: ArkUiIslandEvent) => number;
  setArkUiIslandOpen: (open: boolean, reason: string) => void;
  toggleArkUiIsland: () => void;
}

/**
 * Allows an application shell (such as an entry page) to dispatch native control events,
 * trigger accessibility actions, and drive custom ArkUI Native Islands without coupling
 * business widgets into `IronsideHostView`.
 */
export class IronsideHostController {
  private backend: IronsideHostControllerBackend | null = null;
  private selectionRevision: number = 0;

  attach(backend: IronsideHostControllerBackend | null): void {
    this.backend = backend;
  }

  selectNativeControl(value: string, widgetId: number = 0): number {
    if (this.backend === null) {
      return -1;
    }
    this.selectionRevision += 1;
    const eventJson = JSON.stringify({
      event: 'selection_changed',
      widget_id: widgetId,
      value: value,
      revision: this.selectionRevision,
    });
    return this.backend.dispatchNativeControlEvent(eventJson);
  }

  dispatchNativeControlEvent(eventJson: string): number {
    if (this.backend === null) {
      return -1;
    }
    return this.backend.dispatchNativeControlEvent(eventJson);
  }

  dispatchA11yActionJson(actionJson: string): number {
    if (this.backend === null) {
      return -1;
    }
    return this.backend.dispatchA11yActionJson(actionJson);
  }

  handleArkUiIslandEvent(event: ArkUiIslandEvent): number {
    if (this.backend === null) {
      return -1;
    }
    return this.backend.handleArkUiIslandEvent(event);
  }

  setArkUiIslandOpen(open: boolean, reason: string = 'controller'): void {
    this.backend?.setArkUiIslandOpen(open, reason);
  }

  toggleArkUiIsland(): void {
    this.backend?.toggleArkUiIsland();
  }
}
