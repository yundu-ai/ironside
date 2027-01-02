// Accessibility snapshot/action relay between the N-API bridge and IronsideAccessibilityBridge.

import { accessibility } from '@kit.AccessibilityKit';
import { hilog } from '@kit.PerformanceAnalysisKit';
import ironsideNative from 'libironside_napi.so';
import {
  A11yTreeUpdatePayload,
  IronsideAccessibilityBridge,
} from './IronsideAccessibilityBridge';
import {
  IronsideA11yActionRequest,
  IronsideA11yNode,
  IronsideA11yOverlayItemModel,
  IronsideA11ySnapshot,
} from './IronsideHostContracts';
import { NativeControlModel } from './IronsideNativeControlModel';

export interface IronsideHostA11yPresentation {
  summary: string;
  focusedLabel: string;
}

export class IronsideHostAccessibilityRelay {
  private bridge: IronsideAccessibilityBridge = new IronsideAccessibilityBridge();
  private lastSnapshotRaw: string = '';
  private lastSnapshot: IronsideA11ySnapshot | null = null;
  private lastOverlaySignature: string = '';
  private lastOverlayNodes: IronsideA11yOverlayItemModel[] = [];
  private overlayItemsByKey: Map<string, IronsideA11yOverlayItemModel> =
    new Map<string, IronsideA11yOverlayItemModel>();
  private screenReaderOpen: boolean = false;
  private screenReaderEventBound: boolean = false;

  startScreenReaderMonitor(onStateChange: () => void): void {
    this.screenReaderOpen = this.readScreenReaderOpen();
    ironsideNative.setScreenReaderActive(this.screenReaderOpen);
    try {
      accessibility.on('screenReaderStateChange', (active: boolean): void => {
        this.screenReaderOpen = active;
        ironsideNative.setScreenReaderActive(active);
        onStateChange();
      });
      this.screenReaderEventBound = true;
    } catch {
      this.screenReaderEventBound = false;
    }
  }

  stopScreenReaderMonitor(): void {
    if (this.screenReaderEventBound) {
      try {
        accessibility.off('screenReaderStateChange');
      } catch {
        // Listener may already be absent during teardown.
      }
      this.screenReaderEventBound = false;
    }
  }

  refreshOverlayNodes(
    controls: NativeControlModel[],
    safeTopPx: number,
  ): IronsideA11yOverlayItemModel[] | null {
    if (!this.screenReaderEventBound) {
      const detected = this.readScreenReaderOpen();
      if (detected !== this.screenReaderOpen) {
        this.screenReaderOpen = detected;
        ironsideNative.setScreenReaderActive(detected);
      }
    }
    const overlayNodes = this.buildOverlayNodes(
      this.screenReaderOpen,
      controls,
      this.overlayOriginYVp(safeTopPx)
    );
    if (overlayNodes !== null) {
      hilog.info(
        0x0000,
        'IronsideHost',
        'a11y overlay nodes=%{public}d reader=%{public}d',
        overlayNodes.length,
        this.screenReaderOpen ? 1 : 0
      );
    }
    return overlayNodes;
  }

  activateOverlayNode(
    node: IronsideA11yOverlayItemModel,
    dispatch: (request: IronsideA11yActionRequest) => number,
  ): number {
    const request: IronsideA11yActionRequest = node.semanticKey.length > 0
      ? { target_key: node.semanticKey, action: 'click' }
      : { target_id: node.targetId, action: 'click' };
    const rc = dispatch(request);
    hilog.info(
      0x0000,
      'IronsideHost',
      'a11y overlay activate key=%{public}s target=%{public}d rc=%{public}d',
      node.semanticKey,
      node.targetId,
      rc
    );
    return rc;
  }

  private readScreenReaderOpen(): boolean {
    try {
      return accessibility.isScreenReaderOpenSync();
    } catch {
      return false;
    }
  }

  private overlayOriginYVp(safeTopPx: number): number {
    const topPx = safeTopPx > 0
      ? safeTopPx
      : (AppStorage.get<number>('ironside_safe_top_px') ?? 0);
    return topPx > 0 ? topPx / Math.max(1, vp2px(1)) : 0;
  }

  exportSnapshotJson(): string | null {
    return ironsideNative.exportA11ySnapshotJson();
  }

  dispatchActionJson(actionJson: string): number {
    return ironsideNative.dispatchA11yActionJson(actionJson);
  }

  dispatchAction(request: IronsideA11yActionRequest): number {
    return this.dispatchActionJson(JSON.stringify(request));
  }

  sync(): IronsideHostA11yPresentation | null {
    if (this.bridge.isScreenReaderActive()) {
      const patchRaw = ironsideNative.exportA11yUpdateJson();
      if (patchRaw) {
        try {
          const patch = JSON.parse(patchRaw) as A11yTreeUpdatePayload;
          this.bridge.applyUpdate(patch);
          return {
            summary: this.bridge.summaryText(),
            focusedLabel: this.bridge.focusedDescription(patch.focus_id),
          };
        } catch {
          // Fall through to full snapshot.
        }
      }
    }
    const rawJson = this.exportSnapshotJson();
    if (!rawJson || rawJson === this.lastSnapshotRaw) {
      return null;
    }
    try {
      const snapshot = JSON.parse(rawJson) as IronsideA11ySnapshot;
      this.lastSnapshotRaw = rawJson;
      this.lastSnapshot = snapshot;
      const focused = snapshot.focus_id !== undefined
        ? snapshot.nodes.find((node: IronsideA11yNode) => node.id === snapshot.focus_id)
        : undefined;
      const focusedLabel = focused?.label ?? focused?.description ?? '';
      const labels: string[] = [];
      for (const node of snapshot.nodes) {
        if (node.label && node.label.length > 0) {
          labels.push(node.label);
        }
      }
      const summary = labels.length > 0 ? labels.join(', ') : 'Ironside Surface';
      return { summary, focusedLabel };
    } catch {
      return null;
    }
  }

  /**
   * Projects GPU-drawn semantic nodes into transparent ArkUI overlay elements while the
   * system screen reader is active, so touch exploration and focus follow native ArkUI paths.
   */
  buildOverlayNodes(
    active: boolean,
    controls: NativeControlModel[],
    originYVp: number,
  ): IronsideA11yOverlayItemModel[] | null {
    if (!active) {
      if (this.lastOverlaySignature === 'off') {
        return null;
      }
      this.lastOverlaySignature = 'off';
      this.overlayItemsByKey.clear();
      this.lastOverlayNodes = [];
      return this.lastOverlayNodes;
    }
    const snapshot = this.lastSnapshot;
    if (snapshot === null) {
      return null;
    }
    const rootId = snapshot.root_id;
    const items: IronsideA11yOverlayItemModel[] = [];
    const nextByKey: Map<string, IronsideA11yOverlayItemModel> =
      new Map<string, IronsideA11yOverlayItemModel>();
    for (let index = 0; index < snapshot.nodes.length; index++) {
      const node = snapshot.nodes[index];
      if (!this.shouldExposeNode(node, rootId, controls, originYVp)) {
        continue;
      }
      const bounds = node.bounds;
      if (!bounds) {
        continue;
      }
      const text = this.primaryText(node);
      const semanticKey = node.semantic_key ?? '';
      const key = semanticKey.length > 0 ? semanticKey : `a11y-node-${index}`;
      let item = this.overlayItemsByKey.get(key);
      if (!item) {
        item = new IronsideA11yOverlayItemModel();
        item.key = key;
      }
      item.semanticKey = semanticKey;
      item.targetId = node.id;
      item.text = text;
      item.description = this.secondaryText(node, text);
      item.clickable = this.isClickable(node);
      item.x = bounds.x;
      item.y = bounds.y + originYVp;
      item.width = bounds.width;
      item.height = bounds.height;
      nextByKey.set(key, item);
      items.push(item);
    }
    const signature = this.overlaySignature(items);
    if (signature === this.lastOverlaySignature) {
      return null;
    }
    this.lastOverlaySignature = signature;
    this.overlayItemsByKey = nextByKey;
    this.lastOverlayNodes = items;
    return items;
  }

  private isClickable(node: IronsideA11yNode): boolean {
    const actions = node.supported_actions;
    if (!actions) {
      return false;
    }
    for (const action of actions) {
      if (action === 'click') {
        return true;
      }
    }
    return false;
  }

  private primaryText(node: IronsideA11yNode): string {
    const label = (node.label ?? '').trim();
    if (label.length > 0) {
      return label;
    }
    const value = (node.value ?? '').trim();
    if (value.length > 0) {
      return value;
    }
    return (node.description ?? '').trim();
  }

  private secondaryText(node: IronsideA11yNode, primary: string): string {
    const parts: string[] = [];
    const value = (node.value ?? '').trim();
    if (value.length > 0 && value !== primary) {
      parts.push(value);
    }
    const description = (node.description ?? '').trim();
    if (description.length > 0 && description !== primary && description !== value) {
      parts.push(description);
    }
    return parts.join(', ');
  }

  private shouldExposeNode(
    node: IronsideA11yNode,
    rootId: number | undefined,
    controls: NativeControlModel[],
    originYVp: number,
  ): boolean {
    if (rootId !== undefined && node.id === rootId) {
      return false;
    }
    if (node.role === 'window' || node.role === 'document' || node.role === 'application') {
      return false;
    }
    const bounds = node.bounds;
    if (!bounds || bounds.width <= 0 || bounds.height <= 0) {
      return false;
    }
    if (this.matchesNativeControl(node, controls, originYVp)) {
      return false;
    }
    const clickable = this.isClickable(node);
    if (!clickable && this.primaryText(node).length === 0) {
      return false;
    }
    return true;
  }

  private matchesNativeControl(
    node: IronsideA11yNode,
    controls: NativeControlModel[],
    originYVp: number,
  ): boolean {
    const bounds = node.bounds;
    if (!bounds) {
      return false;
    }
    for (const ctrl of controls) {
      if (!ctrl.visible || ctrl.width <= 0 || ctrl.height <= 0) {
        continue;
      }
      if (
        Math.abs(ctrl.x - bounds.x) <= 3 &&
        Math.abs(ctrl.y - (bounds.y + originYVp)) <= 3 &&
        Math.abs(ctrl.width - bounds.width) <= 3 &&
        Math.abs(ctrl.height - bounds.height) <= 3
      ) {
        return true;
      }
    }
    return false;
  }

  private overlaySignature(items: IronsideA11yOverlayItemModel[]): string {
    const parts: string[] = [];
    for (const item of items) {
      const bounds = `${item.x.toFixed(1)},${item.y.toFixed(1)},${item.width.toFixed(1)},${item.height.toFixed(1)}`;
      const kind = item.clickable ? '1' : '0';
      parts.push(`${item.key}|${item.text}|${item.description}|${kind}|${bounds}`);
    }
    return parts.join(';');
  }
}
