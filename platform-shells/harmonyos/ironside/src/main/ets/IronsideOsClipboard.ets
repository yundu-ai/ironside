// Domain 7: Clipboard (@kit.BasicServicesKit pasteboard).

import { pasteboard } from '@kit.BasicServicesKit';
import { IronsideOsCapabilityRuntime } from './IronsideOsCapabilityRuntime';
import {
  ClipboardClearData,
  ClipboardHasImageData,
  ClipboardReadData,
  EmptyData,
} from './IronsideOsCapabilityTypes';

export class IronsideOsClipboardHandler {
  private runtime: IronsideOsCapabilityRuntime;

  constructor(runtime: IronsideOsCapabilityRuntime) {
    this.runtime = runtime;
  }

  handle(op: string, params: Record<string, Object>): string {
    try {
      const board = pasteboard.getSystemPasteboard();
      if (op === 'read_text') {
        if (!board.hasDataSync()) {
          const emptyRes: ClipboardReadData = { found: false };
          return this.runtime.encodeOk(emptyRes);
        }
        const data = board.getDataSync();
        const text = data.getPrimaryText();
        if (text !== undefined && text !== null) {
          const foundRes: ClipboardReadData = { found: true, text };
          return this.runtime.encodeOk(foundRes);
        }
        const emptyRes: ClipboardReadData = { found: false };
        return this.runtime.encodeOk(emptyRes);
      }
      if (op === 'write_text') {
        const text = this.runtime.getStr(params, 'text');
        const data = pasteboard.createData(pasteboard.MIMETYPE_TEXT_PLAIN, text);
        board.setDataSync(data);
        const emptyData: EmptyData = {};
        return this.runtime.encodeOk(emptyData);
      }
      if (op === 'clear') {
        board.clearDataSync();
        const clearRes: ClipboardClearData = { cleared: true };
        return this.runtime.encodeOk(clearRes);
      }
      if (op === 'has_image') {
        const hasImg: boolean = board.hasDataType(pasteboard.MIMETYPE_PIXELMAP);
        const imgRes: ClipboardHasImageData = { has_image: hasImg };
        return this.runtime.encodeOk(imgRes);
      }
      if (op === 'read') {
        const fmt = this.runtime.getStr(params, 'format') || 'text';
        if (!board.hasDataSync()) {
          const emptyRes: ClipboardReadData = { found: false };
          return this.runtime.encodeOk(emptyRes);
        }
        const data = board.getDataSync();
        if (fmt === 'text') {
          const text = data.getPrimaryText();
          const res: ClipboardReadData = text ? { found: true, text } : { found: false };
          return this.runtime.encodeOk(res);
        }
        if (fmt === 'html') {
          const html = data.getPrimaryHtml();
          const res: ClipboardReadData = html ? { found: true, html } : { found: false };
          return this.runtime.encodeOk(res);
        }
        return this.runtime.encodeError('unsupported', `unsupported clipboard format: ${fmt}`);
      }
      if (op === 'write') {
        const fmt = this.runtime.getStr(params, 'format') || 'text';
        if (fmt === 'text') {
          const data = pasteboard.createData(pasteboard.MIMETYPE_TEXT_PLAIN, this.runtime.getStr(params, 'text'));
          board.setDataSync(data);
          const emptyData: EmptyData = {};
          return this.runtime.encodeOk(emptyData);
        }
        if (fmt === 'html') {
          const data = pasteboard.createData(pasteboard.MIMETYPE_TEXT_HTML, this.runtime.getStr(params, 'html'));
          board.setDataSync(data);
          const emptyData: EmptyData = {};
          return this.runtime.encodeOk(emptyData);
        }
        return this.runtime.encodeError('unsupported', `unsupported clipboard write format: ${fmt}`);
      }
      return this.runtime.encodeError('unsupported', `unknown clipboard op: ${op}`);
    } catch (err) {
      return this.runtime.encodeOhosException(err, 'pasteboard operation failed');
    }
  }
}
