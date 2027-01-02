// @kit.IMEKit & ArkUI TextInput bridge hooks for IronsideHostView.

import { inputMethod } from '@kit.IMEKit';
import ironsideNative from 'libironside_napi.so';
import {
  IronsideImeContext,
  IronsideImeRect,
} from './IronsideHostContracts';

export interface IronsideImeBridgeCallbacks {
  isAlive: () => boolean;
  updatePreedit: (text: string, cursorStart: number, cursorEnd: number) => void;
  commitText: (text: string) => void;
  backspace: () => void;
  submit: () => void;
  queryTextContext: (maxBefore: number, maxAfter: number) => IronsideImeContext | null;
}

export class IronsideHostImeBridge {
  private controller: inputMethod.InputMethodController = inputMethod.getController();
  private attached: boolean = false;
  private lastCursorKey: string = '';

  registerListeners(callbacks: IronsideImeBridgeCallbacks): void {
    try {
      this.controller.on('insertText', (text: string) => {
        if (!callbacks.isAlive() || text.length === 0) {
          return;
        }
        callbacks.updatePreedit('', -1, -1);
        callbacks.commitText(text);
      });
      this.controller.on('deleteLeft', (length: number) => {
        if (!callbacks.isAlive()) {
          return;
        }
        const steps = Math.max(1, length);
        for (let i = 0; i < steps; i++) {
          callbacks.backspace();
        }
      });
      this.controller.on('sendFunctionKey', (functionKey: inputMethod.FunctionKey) => {
        if (!callbacks.isAlive()) {
          return;
        }
        if (functionKey.enterKeyType !== inputMethod.EnterKeyType.UNSPECIFIED) {
          callbacks.submit();
        }
      });
      this.controller.on('setPreviewText', (text: string, range: inputMethod.Range) => {
        if (!callbacks.isAlive()) {
          return;
        }
        const cursorStart = this.utf16IndexToUtf8ByteOffset(text, range.start);
        const cursorEnd = range.end < 0
          ? cursorStart
          : Math.max(cursorStart, this.utf16IndexToUtf8ByteOffset(text, range.end));
        callbacks.updatePreedit(text, cursorStart, cursorEnd);
      });
      this.controller.on('finishTextPreview', () => {
        if (!callbacks.isAlive()) {
          return;
        }
        callbacks.updatePreedit('', -1, -1);
      });
      this.controller.on('getLeftTextOfCursor', (length: number): string => {
        const ctx = callbacks.queryTextContext(Math.max(0, length), 0);
        return ctx ? ctx.text_before : '';
      });
      this.controller.on('getRightTextOfCursor', (length: number): string => {
        const ctx = callbacks.queryTextContext(0, Math.max(0, length));
        return ctx ? ctx.text_after : '';
      });
    } catch {
      // Fallback hidden TextInput hook below handles IME input when preview hooks are unavailable.
    }
  }

  private utf16IndexToUtf8ByteOffset(text: string, utf16Index: number): number {
    if (utf16Index < 0) {
      return -1;
    }
    const clamped = Math.min(Math.floor(utf16Index), text.length);
    let byteOffset = 0;
    let i = 0;
    while (i < clamped) {
      const code = text.charCodeAt(i);
      if (code <= 0x7f) {
        byteOffset += 1;
        i += 1;
      } else if (code <= 0x7ff) {
        byteOffset += 2;
        i += 1;
      } else if (code >= 0xd800 && code <= 0xdbff && i + 1 < text.length) {
        const low = text.charCodeAt(i + 1);
        if (low >= 0xdc00 && low <= 0xdfff) {
          if (i + 1 >= clamped) {
            break;
          }
          byteOffset += 4;
          i += 2;
        } else {
          byteOffset += 3;
          i += 1;
        }
      } else {
        byteOffset += 3;
        i += 1;
      }
    }
    return byteOffset;
  }

  unregisterListeners(): void {
    try {
      this.controller.off('insertText');
      this.controller.off('deleteLeft');
      this.controller.off('sendFunctionKey');
      this.controller.off('setPreviewText');
      this.controller.off('finishTextPreview');
      this.controller.off('getLeftTextOfCursor');
      this.controller.off('getRightTextOfCursor');
    } catch {
      // Ignore cleanup errors on partial SDK runtimes.
    }
  }

  queryCaretRect(): IronsideImeRect | null {
    return ironsideNative.imeCaretRect() as IronsideImeRect | null;
  }

  queryTextContext(
    maxBeforeChars: number = 256,
    maxAfterChars: number = 256
  ): IronsideImeContext | null {
    const raw = ironsideNative.imeTextContextJson(
      Math.max(0, maxBeforeChars),
      Math.max(0, maxAfterChars)
    );
    if (!raw) {
      return null;
    }
    try {
      return JSON.parse(raw) as IronsideImeContext;
    } catch {
      return null;
    }
  }

  resetCursorKey(): void {
    this.lastCursorKey = '';
  }

  syncCursorInfo(): void {
    if (!this.attached) {
      return;
    }
    const rect = this.queryCaretRect();
    if (!rect) {
      return;
    }
    const left = Math.round(vp2px(rect.x));
    const top = Math.round(vp2px(rect.y));
    const width = Math.max(1, Math.round(vp2px(rect.width)));
    const height = Math.max(1, Math.round(vp2px(rect.height)));
    const key = `${left}:${top}:${width}:${height}`;
    if (key === this.lastCursorKey) {
      return;
    }
    this.lastCursorKey = key;
    const cursorInfo: inputMethod.CursorInfo = {
      left,
      top,
      width,
      height,
    };
    this.controller.updateCursor(cursorInfo).catch(() => {});
  }

  syncSoftKeyboardBridge(): void {
    const shouldShow = ironsideNative.softKeyboardVisible();
    if (shouldShow && !this.attached) {
      this.attach();
    } else if (!shouldShow && this.attached) {
      this.detach();
    }
  }

  private attach(): void {
    const textConfig: inputMethod.TextConfig = {
      inputAttribute: {
        textInputType: inputMethod.TextInputType.TEXT,
        enterKeyType: inputMethod.EnterKeyType.DONE,
      },
    };
    this.controller.attach(true, textConfig)
      .then(() => {
        this.attached = true;
        this.lastCursorKey = '';
        this.syncCursorInfo();
      })
      .catch(() => {
        this.attached = false;
      });
  }

  detach(): void {
    if (!this.attached) {
      return;
    }
    this.attached = false;
    this.lastCursorKey = '';
    this.controller.detach().catch(() => {});
  }
}
