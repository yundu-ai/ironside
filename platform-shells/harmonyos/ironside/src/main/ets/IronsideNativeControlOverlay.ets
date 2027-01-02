// ArkUI native overlay control mapping for Rust `.native()` descriptors.

import {
  IronsideNativeIslandHost,
  NativeControlModel,
} from './IronsideNativeIslandHost';

@Component
export struct NativeControlOverlayItem {
  @ObjectLink ctrl: NativeControlModel;
  private lineController: TextInputController = new TextInputController();
  private areaController: TextAreaController = new TextAreaController();
  nativeIslandHost: IronsideNativeIslandHost = new IronsideNativeIslandHost();
  onDispatchEvent: (eventJson: string) => void = (_eventJson: string) => {};

  private mapArkInputType(keyboard: string): InputType {
    switch (keyboard) {
      case 'email':
        return InputType.Email;
      case 'number':
        return InputType.Number;
      case 'decimal':
        return InputType.NUMBER_DECIMAL;
      case 'phone':
        return InputType.PhoneNumber;
      case 'password':
        return InputType.Password;
      default:
        return InputType.Normal;
    }
  }

  private mapArkEnterKey(returnKey: string): EnterKeyType {
    switch (returnKey) {
      case 'go':
        return EnterKeyType.Go;
      case 'next':
        return EnterKeyType.Next;
      case 'search':
        return EnterKeyType.Search;
      case 'send':
        return EnterKeyType.Send;
      default:
        return EnterKeyType.Done;
    }
  }

  private fieldBg(): string {
    return this.ctrl.isDark ? '#262422' : '#FFFFFF';
  }

  private fieldBorder(): string {
    return this.ctrl.isDark ? '#3A3632' : '#E5DFD6';
  }

  private fieldText(): string {
    return this.ctrl.isDark ? '#F5F2ED' : '#1C1917';
  }

  private fieldPlaceholder(): string {
    return this.ctrl.isDark ? '#9E968C' : '#8C857B';
  }

  private controlAccessibilityName(fallback: string): string {
    const label = this.ctrl.label.trim();
    if (label.length > 0) {
      return label;
    }
    const placeholder = this.ctrl.placeholder.trim();
    return placeholder.length > 0 ? placeholder : fallback;
  }

  build() {
    Stack({ alignContent: Alignment.TopStart }) {
      if (this.ctrl.kind === 'text_input') {
        TextInput({
          text: this.ctrl.textValue,
          placeholder: this.ctrl.placeholder,
          controller: this.lineController,
        })
          .type(this.mapArkInputType(this.ctrl.keyboard))
          .enterKeyType(this.mapArkEnterKey(this.ctrl.returnKey))
          .enabled(!this.ctrl.disabled)
          .fontSize(15)
          .fontColor(this.fieldText())
          .placeholderColor(this.fieldPlaceholder())
          .caretColor('#0A59F7')
          .backgroundColor(this.fieldBg())
          .border({ width: 1, color: this.fieldBorder() })
          .borderRadius(this.ctrl.cornerRadius)
          .padding({ left: 14, right: 14, top: 0, bottom: 0 })
          .translate({
            x: this.ctrl.x - this.ctrl.clipX,
            y: this.ctrl.y - this.ctrl.clipY,
          })
          .width(this.ctrl.width)
          .height(this.ctrl.height)
          .accessibilityText(this.controlAccessibilityName('Text input'))
          .onFocus(() => {
            this.nativeIslandHost.endInput = () => this.lineController.stopEditing();
            this.onDispatchEvent(this.nativeIslandHost.buildFocusEvent(this.ctrl.id, true));
          })
          .onBlur(() => {
            this.onDispatchEvent(this.nativeIslandHost.buildFocusEvent(this.ctrl.id, false));
          })
          .onChange((val: string) => {
            this.onDispatchEvent(this.nativeIslandHost.buildTextChangedEvent(this.ctrl.id, val));
          })
          .onSubmit(() => {
            if (this.ctrl.returnKey === 'search') {
              this.lineController.stopEditing();
            }
            this.onDispatchEvent(
              this.nativeIslandHost.buildSubmitEvent(this.ctrl.id, this.ctrl.textValue)
            );
          })
      } else if (this.ctrl.kind === 'number_input') {
        TextInput({ text: this.ctrl.textValue, placeholder: this.ctrl.placeholder })
          .type(this.ctrl.precision > 0 ? InputType.NUMBER_DECIMAL : InputType.Number)
          .enabled(!this.ctrl.disabled)
          .fontSize(15)
          .fontColor(this.fieldText())
          .placeholderColor(this.fieldPlaceholder())
          .caretColor('#0A59F7')
          .backgroundColor(this.fieldBg())
          .border({ width: 1, color: this.fieldBorder() })
          .borderRadius(this.ctrl.cornerRadius)
          .translate({
            x: this.ctrl.x - this.ctrl.clipX,
            y: this.ctrl.y - this.ctrl.clipY,
          })
          .width(this.ctrl.width)
          .height(this.ctrl.height)
          .accessibilityText(this.controlAccessibilityName('Number input'))
          .onFocus(() => {
            this.nativeIslandHost.endInput = () => this.lineController.stopEditing();
            this.onDispatchEvent(this.nativeIslandHost.buildFocusEvent(this.ctrl.id, true));
          })
          .onBlur(() => {
            this.onDispatchEvent(this.nativeIslandHost.buildFocusEvent(this.ctrl.id, false));
          })
          .onChange((val: string) => {
            const ev = this.nativeIslandHost.buildNumberChangedEvent(this.ctrl.id, val);
            if (ev) {
              this.onDispatchEvent(ev);
            }
          })
      } else if (this.ctrl.kind === 'text_area') {
        TextArea({
          text: this.ctrl.textValue,
          placeholder: this.ctrl.placeholder,
          controller: this.areaController,
        })
          .enabled(!this.ctrl.disabled)
          .fontSize(15)
          .fontColor(this.fieldText())
          .placeholderColor(this.fieldPlaceholder())
          .caretColor('#0A59F7')
          .backgroundColor(this.fieldBg())
          .border({ width: 1, color: this.fieldBorder() })
          .borderRadius(Math.max(10, this.ctrl.cornerRadius))
          .padding({ left: 14, right: 14, top: 12, bottom: 12 })
          .translate({
            x: this.ctrl.x - this.ctrl.clipX,
            y: this.ctrl.y - this.ctrl.clipY,
          })
          .width(this.ctrl.width)
          .height(this.ctrl.height)
          .accessibilityText(this.controlAccessibilityName('Text area'))
          .onFocus(() => {
            this.nativeIslandHost.endInput = () => this.areaController.stopEditing();
            this.onDispatchEvent(this.nativeIslandHost.buildFocusEvent(this.ctrl.id, true));
          })
          .onBlur(() => {
            this.onDispatchEvent(this.nativeIslandHost.buildFocusEvent(this.ctrl.id, false));
          })
          .onChange((val: string) => {
            this.onDispatchEvent(this.nativeIslandHost.buildTextChangedEvent(this.ctrl.id, val));
          })
      } else if (this.ctrl.kind === 'date_picker') {
        DatePicker({
          selected: new Date(this.ctrl.year, Math.max(0, this.ctrl.month - 1), this.ctrl.day),
        })
          .enabled(!this.ctrl.disabled)
          .position({
            x: this.ctrl.x - this.ctrl.clipX,
            y: this.ctrl.y - this.ctrl.clipY,
          })
          .width(this.ctrl.width)
          .height(this.ctrl.height)
          .accessibilityText(this.controlAccessibilityName('Date'))
          .onDateChange((date: Date) => {
            this.onDispatchEvent(
              this.nativeIslandHost.buildDateChangedEvent(
                this.ctrl.id,
                date.getFullYear(),
                date.getMonth() + 1,
                date.getDate()
              )
            );
          })
      } else if (this.ctrl.kind === 'select') {
        Select(this.ctrl.options.map((opt): SelectOption => ({ value: opt.label })))
          .selected(
            Math.max(0, this.ctrl.options.findIndex((opt) => opt.value === this.ctrl.selectedValue))
          )
          .value(
            this.ctrl.options.find((opt) => opt.value === this.ctrl.selectedValue)?.label ??
            (this.ctrl.placeholder || 'Select')
          )
          .enabled(!this.ctrl.disabled)
          .position({
            x: this.ctrl.x - this.ctrl.clipX,
            y: this.ctrl.y - this.ctrl.clipY,
          })
          .width(this.ctrl.width)
          .height(this.ctrl.height)
          .accessibilityText(this.controlAccessibilityName('Select'))
          .onSelect((index: number) => {
            const opt = this.ctrl.options[index];
            if (opt) {
              this.onDispatchEvent(
                this.nativeIslandHost.buildSelectionChangedEvent(this.ctrl.id, opt.value)
              );
            }
          })
      } else if (this.ctrl.kind === 'switch') {
        Toggle({ type: ToggleType.Switch, isOn: this.ctrl.checked })
          .enabled(!this.ctrl.disabled)
          .position({
            x: this.ctrl.x - this.ctrl.clipX,
            y: this.ctrl.y - this.ctrl.clipY,
          })
          .width(this.ctrl.width)
          .height(this.ctrl.height)
          .accessibilityText(this.controlAccessibilityName('Switch'))
          .onChange((isOn: boolean) => {
            this.onDispatchEvent(
              this.nativeIslandHost.buildSwitchToggledEvent(this.ctrl.id, isOn)
            );
          })
      }
    }
    .position({ x: this.ctrl.clipX, y: this.ctrl.clipY })
    .width(Math.max(0, this.ctrl.clipWidth))
    .height(Math.max(0, this.ctrl.clipHeight))
    .clip(true)
    // A drag inside a multi-line field belongs to its own scroller.
    .hitTestBehavior(HitTestMode.Default)
    .visibility(this.ctrl.visible ? Visibility.Visible : Visibility.None)
  }
}
