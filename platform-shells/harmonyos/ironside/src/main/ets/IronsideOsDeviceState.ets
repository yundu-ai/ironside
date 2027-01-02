// Domain 8: DeviceState (@kit.BasicServicesKit batteryInfo/power + @kit.NetworkKit).

import { batteryInfo, power } from '@kit.BasicServicesKit';
import { connection } from '@kit.NetworkKit';
import { IronsideOsCapabilityRuntime } from './IronsideOsCapabilityRuntime';
import { DeviceStateData } from './IronsideOsCapabilityTypes';

export class IronsideOsDeviceStateHandler {
  private runtime: IronsideOsCapabilityRuntime;

  constructor(runtime: IronsideOsCapabilityRuntime) {
    this.runtime = runtime;
  }

  handle(op: string): string {
    if (op !== 'sample') {
      return this.runtime.encodeError('unsupported', `unknown device_state op: ${op}`);
    }
    let pct: number | null = null;
    let charging = false;
    let powerSource = 'unknown';
    let lowPowerMode = false;
    let network = 'unknown';
    let networkMetered = false;

    try {
      const soc = batteryInfo.batterySOC;
      if (soc >= 0 && soc <= 100) {
        pct = soc;
      }
      const status = batteryInfo.chargingStatus;
      charging = status === batteryInfo.BatteryChargeState.ENABLE ||
        status === batteryInfo.BatteryChargeState.FULL;
      switch (batteryInfo.pluggedType) {
        case batteryInfo.BatteryPluggedType.AC:
          powerSource = 'ac';
          break;
        case batteryInfo.BatteryPluggedType.USB:
          powerSource = 'usb';
          break;
        case batteryInfo.BatteryPluggedType.NONE:
          powerSource = 'battery';
          break;
        default:
          powerSource = charging ? 'ac' : 'unknown';
      }
    } catch {
      // Fallback gracefully when batteryInfo kit is unavailable in simulator.
    }

    try {
      const mode = power.getPowerMode();
      lowPowerMode = mode === power.DevicePowerMode.MODE_POWER_SAVE ||
        mode === power.DevicePowerMode.MODE_EXTREME_POWER_SAVE;
    } catch {
      lowPowerMode = false;
    }

    try {
      const netHandle = connection.getDefaultNetSync();
      if (!netHandle || netHandle.netId === 0) {
        network = 'offline';
      } else {
        const caps = connection.getNetCapabilitiesSync(netHandle);
        const bearers = caps.bearerTypes ?? [];
        if (bearers.includes(connection.NetBearType.BEARER_WIFI)) {
          network = 'wifi';
        } else if (bearers.includes(connection.NetBearType.BEARER_CELLULAR)) {
          network = 'cellular';
        } else if (bearers.includes(connection.NetBearType.BEARER_ETHERNET)) {
          network = 'ethernet';
        }
        networkMetered = connection.isDefaultNetMeteredSync();
      }
    } catch {
      network = 'unknown';
    }

    const payload: DeviceStateData = {
      network,
      network_metered: networkMetered,
      charging,
      power_source: powerSource,
      low_power_mode: lowPowerMode,
      thermal_state: 'nominal',
    };
    if (pct !== null) {
      payload.battery_level_percent = pct;
      payload.battery_level = pct / 100.0;
    }
    return this.runtime.encodeOk(payload);
  }
}
