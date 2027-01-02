// Wire protocol definitions, URI parser, and UTF-8 framing codecs for HarmonyOS Live Preview.

export interface PreviewUriParts {
  host: string;
  port: number;
  token: string;
  version: number;
}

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

export interface PreviewCoalescedFrame {
  frameSeq: number;
  kernelRevision: number;
  wrappedSceneJson: string;
  nativeControls: Array<Record<string, Object>>;
}

export interface PreviewHostCallbacks {
  onFrameReady: (frame: PreviewCoalescedFrame) => void;
  onUploadImageRgba?: (imageId: number, width: number, height: number, rgbaBase64: string) => void;
  onRegisterVectorJson?: (contentHash: number, vectorJson: string) => void;
  onRebuildingStatus?: (reason: string | null) => void;
  onConnectionStateChanged?: (connected: boolean, reason: string | null) => void;
}

export interface IronsidePreviewPageBridge {
  registerPreviewHooks: (
    onPreviewUri: (uri: string) => void,
    onDisconnect: () => void,
    onControlEvent: (eventJson: string) => void,
  ) => void;
  capturePreviewViewport: () => PreviewViewportMetrics;
  applyPreviewSceneJson: (wrappedSceneJson: string) => void;
  applyPreviewNativeControls: (controlsJson: string) => void;
  setPreviewRebuildingBanner: (reason: string | null) => void;
}

export const MAGIC_0 = 0x49; // 'I'
export const MAGIC_1 = 0x50; // 'P'
export const PROTOCOL_VERSION = 1;
export const ENCODING_JSON = 1;
export const MAX_PAYLOAD_BYTES = 16 * 1024 * 1024;
export const MAX_CACHED_ASSETS = 128;
export const HEARTBEAT_INTERVAL_MS = 5000;

export function parsePreviewUri(raw: string): PreviewUriParts | null {
  const trimmed = raw.trim();
  if (!trimmed.startsWith('ironside-dev://')) {
    return null;
  }
  const rest = trimmed.slice('ironside-dev://'.length);
  const qIdx = rest.indexOf('?');
  if (qIdx <= 0) {
    return null;
  }
  const auth = rest.slice(0, qIdx);
  const query = rest.slice(qIdx + 1);
  const colon = auth.lastIndexOf(':');
  if (colon <= 0) {
    return null;
  }
  const host = auth.slice(0, colon);
  const port = Number(auth.slice(colon + 1));
  if (!host || !Number.isInteger(port) || port < 1 || port > 65535) {
    return null;
  }

  let token = '';
  let version = 1;
  for (const pair of query.split('&')) {
    const eq = pair.indexOf('=');
    if (eq <= 0) {
      continue;
    }
    const key = pair.slice(0, eq);
    const value = pair.slice(eq + 1);
    if (key === 'token' && value.length > 0) {
      token = value;
    } else if (key === 'v') {
      const parsedVer = Number(value);
      if (!Number.isInteger(parsedVer) || parsedVer <= 0) {
        return null;
      }
      version = parsedVer;
    }
  }
  if (!token) {
    return null;
  }
  return { host, port, token, version };
}

export function encodeProtocolFrame(obj: Record<string, Object>): Uint8Array | null {
  const payload = encodeUtf8(JSON.stringify(obj));
  if (payload.length > MAX_PAYLOAD_BYTES) {
    return null;
  }
  const frame = new Uint8Array(8 + payload.length);
  frame[0] = MAGIC_0;
  frame[1] = MAGIC_1;
  frame[2] = PROTOCOL_VERSION;
  frame[3] = ENCODING_JSON;
  frame[4] = (payload.length >>> 24) & 0xff;
  frame[5] = (payload.length >>> 16) & 0xff;
  frame[6] = (payload.length >>> 8) & 0xff;
  frame[7] = payload.length & 0xff;
  frame.set(payload, 8);
  return frame;
}

export function encodeUtf8(text: string): Uint8Array {
  const out: number[] = [];
  for (let i = 0; i < text.length; i++) {
    let c = text.charCodeAt(i);
    if (c >= 0xd800 && c <= 0xdbff && i + 1 < text.length) {
      const low = text.charCodeAt(i + 1);
      if (low >= 0xdc00 && low <= 0xdfff) {
        c = ((c - 0xd800) << 10) + (low - 0xdc00) + 0x10000;
        i += 1;
      }
    }
    if (c < 0x80) {
      out.push(c);
    } else if (c < 0x800) {
      out.push(0xc0 | (c >> 6), 0x80 | (c & 0x3f));
    } else if (c < 0x10000) {
      out.push(0xe0 | (c >> 12), 0x80 | ((c >> 6) & 0x3f), 0x80 | (c & 0x3f));
    } else {
      out.push(
        0xf0 | (c >> 18),
        0x80 | ((c >> 12) & 0x3f),
        0x80 | ((c >> 6) & 0x3f),
        0x80 | (c & 0x3f),
      );
    }
  }
  return new Uint8Array(out);
}

export function decodeUtf8(bytes: Uint8Array): string {
  let out = '';
  let i = 0;
  while (i < bytes.length) {
    const b0 = bytes[i++];
    if (b0 < 0x80) {
      out += String.fromCharCode(b0);
    } else if ((b0 & 0xe0) === 0xc0 && i < bytes.length) {
      const b1 = bytes[i++];
      out += String.fromCharCode(((b0 & 0x1f) << 6) | (b1 & 0x3f));
    } else if ((b0 & 0xf0) === 0xe0 && i + 1 < bytes.length) {
      const b1 = bytes[i++];
      const b2 = bytes[i++];
      out += String.fromCharCode(((b0 & 0x0f) << 12) | ((b1 & 0x3f) << 6) | (b2 & 0x3f));
    } else if ((b0 & 0xf8) === 0xf0 && i + 2 < bytes.length) {
      const b1 = bytes[i++];
      const b2 = bytes[i++];
      const b3 = bytes[i++];
      const cp = ((b0 & 0x07) << 18) | ((b1 & 0x3f) << 12) | ((b2 & 0x3f) << 6) | (b3 & 0x3f);
      const u = cp - 0x10000;
      out += String.fromCharCode(0xd800 | (u >> 10), 0xdc00 | (u & 0x3ff));
    }
  }
  return out;
}
