// IronsideOsCapabilitiesDevice.swift
// iOS OS capability domains: DeepLinks and DeviceState (battery, thermal, NWPathMonitor).

#if canImport(UIKit)
import Foundation
import Network
import UIKit

extension IronsideOsCapabilitiesBridge {
    // MARK: - 6. DeepLink

    func handleDeepLinks(op: String, params: [String: Any]) -> String {
        switch op {
        case "consume_pending":
            stateLock.lock()
            let drained = pendingDeepLinks
            pendingDeepLinks.removeAll(keepingCapacity: true)
            stateLock.unlock()
            return encodeOk(["links": drained])
        case "open_url":
            guard let raw = params["url"] as? String,
                  !raw.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
                  let url = URL(string: raw),
                  let scheme = url.scheme?.lowercased()
            else {
                return encodeError(.invalidInput, detail: "invalid URL")
            }
            if ["javascript", "file", "data", "vbscript"].contains(scheme) {
                return encodeError(.denied, detail: "blocked unsafe URL scheme: \(scheme)")
            }
            let opened: Bool? = awaitAsync(timeoutSeconds: 10.0) { finish in
                DispatchQueue.main.async {
                    UIApplication.shared.open(url, options: [:]) { success in
                        finish(success)
                    }
                }
            }
            return encodeOk(["opened": opened ?? false])
        case "register_scheme":
            guard let scheme = params["scheme"] as? String, !scheme.isEmpty else {
                return encodeError(.invalidInput, detail: "missing scheme")
            }
            let target = scheme.lowercased()
            let urlTypes = Bundle.main.object(forInfoDictionaryKey: "CFBundleURLTypes") as? [[String: Any]] ?? []
            let declared = urlTypes.contains { entry in
                let schemes = entry["CFBundleURLSchemes"] as? [String] ?? []
                return schemes.contains { $0.lowercased() == target }
            }
            return declared
                ? encodeOk(["registered": true])
                : encodeError(.unsupported, detail: "URL scheme '\(scheme)' must be declared in Info.plist CFBundleURLTypes")
        default:
            return encodeError(.unsupported, detail: "unknown deep_links op: \(op)")
        }
    }

    // MARK: - 8. DeviceState

    func handleDeviceState(op: String) -> String {
        guard op == "sample" else {
            return encodeError(.unsupported, detail: "unknown device_state op: \(op)")
        }
        return encodeOk(sampleRichDeviceState())
    }

    public func sampleRichDeviceState() -> [String: Any] {
        let (level, state, osVersion): (Float, UIDevice.BatteryState, String) = runOnMainSync {
            let device = UIDevice.current
            device.isBatteryMonitoringEnabled = true
            return (device.batteryLevel, device.batteryState, device.systemVersion)
        }
        let charging = (state == .charging || state == .full)
        let powerSource: String
        switch state {
        case .charging, .full: powerSource = "ac"
        case .unplugged: powerSource = "battery"
        case .unknown: powerSource = "unknown"
        @unknown default: powerSource = "unknown"
        }
        let thermal: String
        switch ProcessInfo.processInfo.thermalState {
        case .nominal: thermal = "nominal"
        case .fair: thermal = "fair"
        case .serious: thermal = "serious"
        case .critical: thermal = "critical"
        @unknown default: thermal = "nominal"
        }
        stateLock.lock()
        let net = currentNetwork
        let metered = currentNetworkMetered
        stateLock.unlock()

        var out: [String: Any] = [
            "network": net,
            "network_metered": metered,
            "charging": charging,
            "power_source": powerSource,
            "low_power_mode": ProcessInfo.processInfo.isLowPowerModeEnabled,
            "thermal_state": thermal,
            "os_version": osVersion,
            "battery_level": level >= 0 ? level : -1.0,
        ]
        if level >= 0 {
            out["battery_level_percent"] = Int((Double(level) * 100.0).rounded().clamped(to: 0.0...100.0))
        }
        return out
    }

    /// Samples current iOS device power & thermal state without spawning subprocesses.
    public static func sampleDeviceState() -> [String: Any] {
        let device = UIDevice.current
        device.isBatteryMonitoringEnabled = true
        let thermal: String = switch ProcessInfo.processInfo.thermalState {
        case .nominal: "nominal"
        case .fair: "fair"
        case .serious: "serious"
        case .critical: "critical"
        @unknown default: "nominal"
        }
        var out: [String: Any] = [
            "battery_level": device.batteryLevel >= 0 ? device.batteryLevel : -1.0,
            "low_power_mode": ProcessInfo.processInfo.isLowPowerModeEnabled,
            "thermal_state": thermal,
            "os_version": device.systemVersion,
        ]
        if device.batteryLevel >= 0 {
            out["battery_level_percent"] = Int((Double(device.batteryLevel) * 100.0).rounded())
        }
        return out
    }

    func startPathMonitor() {
        pathMonitor.pathUpdateHandler = { [weak self] path in
            guard let self else { return }
            let kind: String
            if path.status != .satisfied {
                kind = "offline"
            } else if path.usesInterfaceType(.wifi) {
                kind = "wifi"
            } else if path.usesInterfaceType(.cellular) {
                kind = "cellular"
            } else if path.usesInterfaceType(.wiredEthernet) {
                kind = "ethernet"
            } else {
                kind = "unknown"
            }
            self.stateLock.lock()
            self.currentNetwork = kind
            self.currentNetworkMetered = path.isExpensive
            self.stateLock.unlock()
        }
        pathMonitor.start(queue: pathQueue)
    }
}

private extension Double {
    func clamped(to range: ClosedRange<Double>) -> Double {
        min(max(self, range.lowerBound), range.upperBound)
    }
}
#endif
