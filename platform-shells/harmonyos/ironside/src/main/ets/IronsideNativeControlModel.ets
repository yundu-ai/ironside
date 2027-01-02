// ArkUI `.native()` 6-control state model and raw engine snapshot DTOs (ADR-0041 / ADR-0050 / ADR-0054).

export type NativeControlKindTag =
  | 'text_input'
  | 'number_input'
  | 'text_area'
  | 'date_picker'
  | 'select'
  | 'switch';

export interface NativeSelectOption {
  value: string;
  label: string;
}

@Observed
export class NativeControlModel {
  id: number = 0;
  mountInstanceId: number = 0;
  eventSequence: number = 0;
  kind: NativeControlKindTag = 'text_input';
  x: number = 0;
  y: number = 0;
  width: number = 1;
  height: number = 1;
  clipX: number = 0;
  clipY: number = 0;
  clipWidth: number = 0;
  clipHeight: number = 0;
  cornerRadius: number = 8;
  visible: boolean = true;
  disabled: boolean = false;
  isDark: boolean = false;
  syncRevision: number = 0;
  textValue: string = '';
  placeholder: string = '';
  keyboard: string = 'default';
  returnKey: string = 'default';
  numValue: number = 0;
  minVal: number = 0;
  maxVal: number = 100;
  stepVal: number = 1;
  precision: number = 0;
  year: number = 2026;
  month: number = 1;
  day: number = 1;
  mode: string = 'date';
  options: NativeSelectOption[] = [];
  selectedValue: string = '';
  checked: boolean = false;
  label: string = '';
}

export interface RawColorDto {
  r: number;
  g: number;
  b: number;
  a: number;
}

export interface RawControlKindDto {
  kind: string;
  value?: string | number;
  placeholder?: string;
  keyboard?: string;
  return_key?: string;
  disabled?: boolean;
  min?: number;
  max?: number;
  step?: number;
  precision?: number;
  year?: number;
  month?: number;
  day?: number;
  mode?: string;
  options?: NativeSelectOption[];
  selected_value?: string;
  checked?: boolean;
  label?: string;
}

export interface RawControlDescriptorDto {
  kind: RawControlKindDto;
  corner_radius?: number;
  accent_color?: RawColorDto;
  is_dark?: boolean;
  sync_revision?: number;
  mount_instance_id?: number;
  event_sequence?: number;
}

export interface RawControlSnapshotDto {
  id: number;
  x: number;
  y: number;
  width: number;
  height: number;
  clip_x?: number | null;
  clip_y?: number | null;
  clip_width?: number | null;
  clip_height?: number | null;
  visible: boolean;
  descriptor: RawControlDescriptorDto;
}
