// Debug-only generic HarmonyOS Live Preview Client (ADR-0042 / Ticket 08).
// Strictly excluded from release HAP/HAR builds; speaks the identical versioned length-prefixed
// `"IP"` v1 JSON protocol with 128-bit Token auth, 1-slot coalescing, heartbeat keep-alive,
// `.native()` sync_revision guard, and cold state reset.

import socket from '@ohos.net.socket';

export interface PreviewViewportMetrics {
  logical_width: number;
  logical_height: number;
  scale_factor: number;
  safe_area: [number, number, number, number];
  platform: string;
  dark_mode: boolean;
  font_scale: number;
  reduce_motion: boolean;
}

export interface PreviewClientCallbacks {
  onRenderSceneJson: (wrappedSceneJson: string) => void;
  onUploadImageRgba: (imageId: number, width: number, height: number, rgbaBase64: string) => void;
  onRegisterVectorJson: (contentHash: number, vectorJson: string) => void;
  onNativeControlsUpdated: (controls: Array<Record<string, Object>>) => void;
  onRebuildingStatus: (reason: string | null) => void;
}

export class IronsidePreviewClient {
  private tcp: socket.TCPSocket | null = null;
  private connected: boolean = false;
  private lastFrameSeq: number = 0;
  private localEditRevisions: Map<number, number> = new Map();
  private appliedRevisions: Map<number, number> = new Map();
  private cachedAssetKeys: Set<string> = new Set();
  private callbacks: PreviewClientCallbacks;

  constructor(callbacks: PreviewClientCallbacks) {
    this.callbacks = callbacks;
  }

  public isConnected(): boolean {
    return this.connected;
  }

  public recordLocalNativeEdit(widgetId: number, baseRevision: number): void {
    const prev = this.localEditRevisions.get(widgetId) ?? 0;
    if (baseRevision >= prev) {
      this.localEditRevisions.set(widgetId, baseRevision);
    }
  }

  public clearLocalNativeEdit(widgetId: number): void {
    this.localEditRevisions.delete(widgetId);
  }

  public shouldApplyNativeControl(widgetId: number, syncRevision: number): boolean {
    const localRev = this.localEditRevisions.get(widgetId);
    if (localRev !== undefined && syncRevision <= localRev) {
      return false;
    }
    const applied = this.appliedRevisions.get(widgetId);
    if (applied !== undefined && syncRevision < applied) {
      return false;
    }
    this.appliedRevisions.set(widgetId, syncRevision);
    return true;
  }

  public async connect(uriString: string, viewport: PreviewViewportMetrics): Promise<void> {
    const parsed = this.parseUri(uriString);
    if (!parsed) {
      return;
    }
    this.disconnect();
    const tcp = socket.constructTCPSocketInstance();
    this.tcp = tcp;
    await tcp.connect({ address: { address: parsed.host, port: parsed.port, family: 1 }, timeout: 5000 });
    this.connected = true;

    tcp.on('message', (info: socket.SocketMessageInfo) => {
      if (this.tcp === tcp) {
        this.handleRawBytes(new Uint8Array(info.message));
      }
    });
    tcp.on('close', () => {
      if (this.tcp === tcp) {
        this.disconnect();
      }
    });

    this.sendJson({
      kind: 'hello',
      protocol_version: 1,
      supported_encodings: ['json'],
      token: parsed.token,
      viewport,
      supports_remote_scene: false,
      capabilities: {
        remote_scene_renderer: false,
        experimental_opt_in: false,
      },
    });
  }

  public sendResetState(): void {
    if (this.connected) {
      this.sendJson({ kind: 'reset_state' });
    }
  }

  public sendInputBatch(events: Array<Record<string, Object>>): void {
    if (this.connected) {
      this.sendJson({ kind: 'input_batch', events });
    }
  }

  public sendViewportChanged(viewport: PreviewViewportMetrics): void {
    if (this.connected) {
      this.sendJson({ kind: 'viewport_changed', viewport });
    }
  }

  public sendDebugEvents(events: Array<Record<string, Object>>): void {
    if (this.connected) {
      this.sendJson({ kind: 'debug_events', events });
    }
  }

  public disconnect(reason: string | null = null): void {
    this.connected = false;
    this.lastFrameSeq = 0;
    const closing = this.tcp;
    this.tcp = null;
    if (closing) {
      closing.close().catch(() => {});
    }
    this.callbacks.onRebuildingStatus(reason);
  }

  private handleRawBytes(bytes: Uint8Array): void {
    if (bytes.length < 8 || bytes[0] !== 0x49 || bytes[1] !== 0x50 || bytes[2] !== 1 || bytes[3] !== 1) {
      return;
    }
    const len = ((bytes[4] << 24) | (bytes[5] << 16) | (bytes[6] << 8) | bytes[7]) >>> 0;
    if (bytes.length < 8 + len) {
      return;
    }
    const text = decodeUtf8(bytes.slice(8, 8 + len));
    const msg = JSON.parse(text) as Record<string, Object>;
    const kind = msg['kind'] as string;

    if (kind === 'ping') {
      this.sendJson({ kind: 'pong', nonce: msg['nonce'] });
    } else if (kind === 'rebuilding') {
      this.callbacks.onRebuildingStatus((msg['reason'] as string) ?? 'Rebuilding...');
    } else if (kind === 'error') {
      const code = String(msg['code'] ?? 'unknown');
      const detail = String(msg['message'] ?? '');
      this.disconnect(`Preview Error (${code}): ${detail}`);
    } else if (kind === 'asset_data') {
      const key = msg['key'] as Record<string, Object>;
      const payload = msg['payload'] as Record<string, Object>;
      this.cachedAssetKeys.add(JSON.stringify(key));
      if (payload['payload_kind'] === 'image_rgba') {
        this.callbacks.onUploadImageRgba(
          Number(key['id'] ?? 0),
          Number(payload['width'] ?? 0),
          Number(payload['height'] ?? 0),
          String(payload['rgba_base64'] ?? ''),
        );
      } else if (payload['payload_kind'] === 'vector_graphic') {
        this.callbacks.onRegisterVectorJson(
          Number(key['content_hash'] ?? 0),
          JSON.stringify(payload['data']),
        );
      }
    } else if (kind === 'frame') {
      const seq = Number(msg['frame_seq'] ?? 0);
      if (seq <= this.lastFrameSeq) {
        return;
      }
      this.lastFrameSeq = seq;
      this.callbacks.onRebuildingStatus(null);

      const reqAssets = (msg['required_assets'] as Array<Record<string, Object>>) ?? [];
      for (const key of reqAssets) {
        const serialized = JSON.stringify(key);
        if (!this.cachedAssetKeys.has(serialized)) {
          this.sendJson({ kind: 'request_asset', key });
        }
      }

      this.callbacks.onRenderSceneJson(
        JSON.stringify({ scene: msg['scene'], vector_refs: msg['vector_refs'] ?? [] }),
      );

      const controls = (msg['native_controls'] as Array<Record<string, Object>>) ?? [];
      const filtered: Array<Record<string, Object>> = [];
      for (const item of controls) {
        const id = Number(item['id'] ?? 0);
        const desc = item['descriptor'] as Record<string, Object>;
        const rev = Number(desc?.['sync_revision'] ?? 0);
        if (this.shouldApplyNativeControl(id, rev)) {
          filtered.push(item);
        }
      }
      this.callbacks.onNativeControlsUpdated(filtered);
    }
  }

  private sendJson(obj: Record<string, Object>): void {
    if (!this.tcp) {
      return;
    }
    const payload = encodeUtf8(JSON.stringify(obj));
    const frame = new Uint8Array(8 + payload.length);
    frame[0] = 0x49;
    frame[1] = 0x50;
    frame[2] = 1;
    frame[3] = 1;
    frame[4] = (payload.length >>> 24) & 0xff;
    frame[5] = (payload.length >>> 16) & 0xff;
    frame[6] = (payload.length >>> 8) & 0xff;
    frame[7] = payload.length & 0xff;
    frame.set(payload, 8);
    this.tcp.send({ data: frame.buffer });
  }

  private parseUri(raw: string): { host: string; port: number; token: string } | null {
    const trimmed = raw.trim();
    if (!trimmed.startsWith('ironside-dev://')) {
      return null;
    }
    const rest = trimmed.slice('ironside-dev://'.length);
    const q = rest.indexOf('?');
    if (q < 0) {
      return null;
    }
    const auth = rest.slice(0, q);
    const query = rest.slice(q + 1);
    const colon = auth.lastIndexOf(':');
    if (colon <= 0) {
      return null;
    }
    const host = auth.slice(0, colon);
    const port = Number(auth.slice(colon + 1));
    let token = '';
    for (const pair of query.split('&')) {
      const [k, v] = pair.split('=');
      if (k === 'token' && v) {
        token = v;
      }
    }
    if (!host || !Number.isFinite(port) || !token) {
      return null;
    }
    return { host, port, token };
  }
}

function encodeUtf8(text: string): Uint8Array {
  const out: number[] = [];
  for (let i = 0; i < text.length; i++) {
    const c = text.charCodeAt(i);
    if (c < 0x80) {
      out.push(c);
    } else if (c < 0x800) {
      out.push(0xc0 | (c >> 6), 0x80 | (c & 0x3f));
    } else {
      out.push(0xe0 | (c >> 12), 0x80 | ((c >> 6) & 0x3f), 0x80 | (c & 0x3f));
    }
  }
  return new Uint8Array(out);
}

function decodeUtf8(bytes: Uint8Array): string {
  let out = '';
  for (let i = 0; i < bytes.length; i++) {
    out += String.fromCharCode(bytes[i]);
  }
  return out;
}
