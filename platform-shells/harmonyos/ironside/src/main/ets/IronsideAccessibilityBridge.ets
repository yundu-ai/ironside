// IronsideAccessibilityBridge.ets
// Screen-reader-gated incremental accessibility patch consumer, SemanticKey -> id passthrough,
// and LiveRegion announcement bridge for HarmonyOS NEXT (ADR-0040 §4).

export interface A11yLiveAnnouncement {
  node_id: number;
  semantic_key: string;
  politeness: 'polite' | 'assertive' | string;
  message: string;
}

export interface A11yNodeRecord {
  id: number;
  semantic_key?: string;
  role: string;
  label?: string;
  value?: string;
  description?: string;
  children: number[];
}

export interface A11yTreeUpdatePayload {
  revision: number;
  is_full_tree: boolean;
  scale_factor: number;
  root_id?: number;
  focus_id?: number;
  focus_changed: boolean;
  updated_nodes: A11yNodeRecord[];
  removed_nodes: number[];
  live_announcements: A11yLiveAnnouncement[];
}

export class IronsideAccessibilityBridge {
  private screenReaderActive: boolean = false;
  private nodes: Map<number, A11yNodeRecord> = new Map();
  private announcements: A11yLiveAnnouncement[] = [];

  setScreenReaderActive(active: boolean): void {
    this.screenReaderActive = active;
    if (!active) {
      this.nodes.clear();
      this.announcements = [];
    }
  }

  isScreenReaderActive(): boolean {
    return this.screenReaderActive;
  }

  applyUpdate(patch: A11yTreeUpdatePayload): A11yLiveAnnouncement[] {
    if (!this.screenReaderActive) {
      return [];
    }
    if (patch.is_full_tree) {
      this.nodes.clear();
    }
    for (const removed of patch.removed_nodes) {
      this.nodes.delete(removed);
    }
    for (const node of patch.updated_nodes) {
      this.nodes.set(node.id, node);
    }
    const fresh = patch.live_announcements.filter((a) => a.message.length > 0);
    this.announcements.push(...fresh);
    return fresh;
  }

  nativeIdentifierFor(nodeId: number): string | undefined {
    const node = this.nodes.get(nodeId);
    if (!node) {
      return undefined;
    }
    return node.semantic_key ?? String(node.id);
  }

  liveNodeCount(): number {
    return this.nodes.size;
  }

  summaryText(): string {
    const labels: string[] = [];
    this.nodes.forEach((node) => {
      if (node.label && node.label.length > 0) {
        labels.push(node.label);
      }
    });
    return labels.length > 0 ? labels.join(', ') : 'Ironside Surface';
  }

  focusedDescription(focusId?: number | null): string {
    if (focusId === undefined || focusId === null) {
      return '';
    }
    const node = this.nodes.get(focusId);
    return node?.label ?? node?.description ?? '';
  }
}
