// Shared ArkTS host contracts for IME, accessibility, and preview metrics.

export interface IronsideA11yRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface IronsideA11yNode {
  id: number;
  semantic_key?: string;
  role: string;
  label?: string;
  value?: string;
  description?: string;
  bounds?: IronsideA11yRect;
  supported_actions?: string[];
}

export interface IronsideA11ySnapshot {
  revision: number;
  scale_factor: number;
  root_id?: number;
  focus_id?: number;
  nodes: IronsideA11yNode[];
}

@Observed
export class IronsideA11yOverlayItemModel {
  key: string = '';
  semanticKey: string = '';
  targetId: number = 0;
  text: string = '';
  description: string = '';
  clickable: boolean = false;
  x: number = 0;
  y: number = 0;
  width: number = 0;
  height: number = 0;
}

export interface IronsideA11yActionPayload {
  kind: 'text' | 'numeric';
  value: string | number;
}

export interface IronsideA11yActionRequest {
  target_id?: number;
  target_key?: string;
  action: string;
  payload?: IronsideA11yActionPayload;
}

export interface IronsideImeRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface IronsideImeContext {
  caret_rect: IronsideImeRect;
  control_rect: IronsideImeRect;
  selection_rects: IronsideImeRect[];
  text_before: string;
  text_after: string;
  selected_text?: string;
  composing_text?: string;
  window_start_utf16: number;
  cursor_utf16_offset: number;
  selection_utf16_start: number;
  selection_utf16_end: number;
  composing_utf16_start?: number | null;
  composing_utf16_end?: number | null;
}

export interface IronsidePreviewViewportMetrics {
  logical_width: number;
  logical_height: number;
  scale_factor: number;
  safe_area: [number, number, number, number];
  platform: string;
  dark_mode: boolean;
  font_scale: number;
  reduce_motion: boolean;
}
