// Domain 1: SecureStorage (@kit.AssetStoreKit).

import { asset } from '@kit.AssetStoreKit';
import { IronsideOsCapabilityRuntime } from './IronsideOsCapabilityRuntime';
import {
  DeletedData,
  EmptyData,
  OhosBusinessError,
  SecretFoundData,
} from './IronsideOsCapabilityTypes';

export class IronsideOsSecureStorageHandler {
  private runtime: IronsideOsCapabilityRuntime;

  constructor(runtime: IronsideOsCapabilityRuntime) {
    this.runtime = runtime;
  }

  handle(op: string, params: Record<string, Object>): string {
    const service = this.runtime.getStr(params, 'service');
    const account = this.runtime.getStr(params, 'account');
    if (!this.runtime.isValidIdentifier(service) || !this.runtime.isValidIdentifier(account)) {
      return this.runtime.encodeError('invalid_input', 'invalid secure storage key');
    }
    const aliasBytes = this.runtime.textEncoder.encodeInto(`${service}:${account}`);
    try {
      if (op === 'get') {
        const query: asset.AssetMap = new Map();
        query.set(asset.Tag.ALIAS, aliasBytes);
        query.set(asset.Tag.RETURN_TYPE, asset.ReturnType.ALL);
        const results = asset.querySync(query);
        if (!results || results.length === 0) {
          const emptyRes: SecretFoundData = { found: false };
          return this.runtime.encodeOk(emptyRes);
        }
        const secretBytes = results[0].get(asset.Tag.SECRET) as Uint8Array | undefined;
        if (!secretBytes) {
          const emptyRes: SecretFoundData = { found: false };
          return this.runtime.encodeOk(emptyRes);
        }
        const b64 = this.runtime.base64.encodeToStringSync(secretBytes);
        const foundRes: SecretFoundData = { found: true, secret_base64: b64 };
        return this.runtime.encodeOk(foundRes);
      }
      if (op === 'set') {
        const b64 = this.runtime.getStr(params, 'secret_base64');
        const plain = this.runtime.getStr(params, 'secret');
        let secretBytes: Uint8Array;
        if (b64.length > 0) {
          secretBytes = this.runtime.base64.decodeSync(b64);
        } else if (plain.length > 0) {
          secretBytes = this.runtime.textEncoder.encodeInto(plain);
        } else {
          return this.runtime.encodeError('invalid_input', 'missing secret_base64');
        }
        const attr: asset.AssetMap = new Map();
        attr.set(asset.Tag.ALIAS, aliasBytes);
        attr.set(asset.Tag.SECRET, secretBytes);
        attr.set(asset.Tag.ACCESSIBILITY, asset.Accessibility.DEVICE_FIRST_UNLOCKED);
        attr.set(asset.Tag.CONFLICT_RESOLUTION, asset.ConflictResolution.OVERWRITE);
        asset.addSync(attr);
        const emptyData: EmptyData = {};
        return this.runtime.encodeOk(emptyData);
      }
      if (op === 'delete') {
        const query: asset.AssetMap = new Map();
        query.set(asset.Tag.ALIAS, aliasBytes);
        try {
          asset.removeSync(query);
          const delRes: DeletedData = { deleted: true };
          return this.runtime.encodeOk(delRes);
        } catch (err) {
          const code = (err as OhosBusinessError)?.code ?? 0;
          if (code === 24000002) {
            const notDelRes: DeletedData = { deleted: false };
            return this.runtime.encodeOk(notDelRes);
          }
          return this.runtime.encodeOhosException(err, 'AssetStoreKit operation failed');
        }
      }
      return this.runtime.encodeError('unsupported', `unknown secure_storage op: ${op}`);
    } catch (err) {
      return this.runtime.encodeOhosException(err, 'AssetStoreKit operation failed');
    }
  }
}
