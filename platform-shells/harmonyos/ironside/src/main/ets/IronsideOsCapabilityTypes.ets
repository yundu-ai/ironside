// Shared contracts for HarmonyOS 8-domain OS capability bridge (ADR-0035).

export type IronsideOsErrorCode =
  | 'denied'
  | 'restricted'
  | 'permanently_denied'
  | 'cancelled'
  | 'unavailable'
  | 'unsupported'
  | 'invalid_input'
  | 'internal';

export interface IronsideOsCapabilityOutcome {
  rc: number;
  rawJson: string | null;
}

export interface NativeCapabilityEnvelope {
  domain?: string;
  op?: string;
  params?: Record<string, Object>;
}

export interface DeepLinkEntry {
  url: string;
  scheme: string;
  is_universal: boolean;
}

export interface OhosBusinessError {
  code?: number;
  message?: string;
}

export interface BiometricAvailability {
  available: boolean;
  enrolled: boolean;
  kind: string;
  fallbackAvailable: boolean;
}

export interface SecretFoundData {
  found: boolean;
  secret_base64?: string;
}

export interface DeletedData {
  deleted: boolean;
}

export interface StatusData {
  status: string;
}

export interface BiometricAvailabilityData {
  available: boolean;
  enrolled: boolean;
  kind: string;
  fallback_available: boolean;
}

export interface NotificationAuthData {
  granted: boolean;
  status: string;
}

export interface NotificationPostData {
  id: string;
  delivered: boolean;
}

export interface NotificationCancelData {
  cancelled: boolean;
}

export interface PushTokenData {
  token: string;
  provider: string;
}

export interface CompletedData {
  completed: boolean;
}

export interface DeepLinksData {
  links: DeepLinkEntry[];
}

export interface OpenedData {
  opened: boolean;
}

export interface ClipboardReadData {
  found: boolean;
  text?: string;
  html?: string;
}

export interface ClipboardClearData {
  cleared: boolean;
}

export interface ClipboardHasImageData {
  has_image: boolean;
}

export interface DeviceStateData {
  network: string;
  network_metered: boolean;
  charging: boolean;
  power_source: string;
  low_power_mode: boolean;
  thermal_state: string;
  battery_level_percent?: number;
  battery_level?: number;
}

export interface EmptyData {}

export interface OkEnvelope {
  ok: boolean;
  data: Object;
}

export interface ErrEnvelope {
  ok: boolean;
  code: IronsideOsErrorCode;
  error: string;
}

export interface GovernedRequestEnvelope {
  action: string;
  actor: 'human' | 'agent';
  params: Record<string, Object>;
}
