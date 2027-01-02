// IronsideOsCapabilities.swift
// Real 8-domain native iOS OS capabilities coordinator and shared runtime helpers (ADR-0035).

#if canImport(UIKit)
import Foundation
import Network
import UIKit

public enum IronsideOsErrorCode: String, Codable, Error {
    case denied
    case restricted
    case permanentlyDenied = "permanently_denied"
    case cancelled
    case unavailable
    case unsupported
    case invalidInput = "invalid_input"
    case internalError = "internal"
}

public struct IronsideOsError: Error {
    public let code: IronsideOsErrorCode
    public let detail: String

    public init(_ code: IronsideOsErrorCode, _ detail: String) {
        self.code = code
        self.detail = detail
    }
}

public struct IronsideOsCapabilityResponse: Codable {
    public let ok: Bool
    public let status: String?
    public let code: String?
    public let error: String?
    public let approvalId: UInt64?

    enum CodingKeys: String, CodingKey {
        case ok, status, code, error
        case approvalId = "approval_id"
    }
}

@objc(IronsideOsCapabilitiesBridge)
public final class IronsideOsCapabilitiesBridge: NSObject, IronsideOsCapabilitiesHost {
    let decoder = JSONDecoder()
    weak var viewController: UIViewController?
    let stateLock = NSLock()
    var pendingDeepLinks: [[String: Any]] = []
    var apnsPushToken: String?
    let pathMonitor = NWPathMonitor()
    let pathQueue = DispatchQueue(label: "ai.yundu.ironside.os.netpath")
    var currentNetwork: String = "unknown"
    var currentNetworkMetered: Bool = false
    var activePickerDelegate: IronsideDocumentPickerDelegate?

    @objc public override init() {
        super.init()
        startPathMonitor()
    }

    public convenience init(viewController: UIViewController?) {
        self.init()
        self.viewController = viewController
    }

    deinit {
        pathMonitor.cancel()
    }

    @objc public func attachViewController(_ viewController: UIViewController?) {
        self.viewController = viewController
    }

    /// Registers an APNs hex token received by `AppDelegate` for `request_push_token`.
    public func setApnsPushToken(_ token: String?) {
        stateLock.lock()
        apnsPushToken = token?.trimmingCharacters(in: .whitespacesAndNewlines)
        stateLock.unlock()
    }

    /// Enqueues an inbound URL from `UIApplicationDelegate` / `UISceneDelegate` for `consume_pending`.
    @objc public func handleIncomingUrl(_ url: URL) {
        let scheme = (url.scheme ?? "").lowercased()
        let record: [String: Any] = [
            "url": url.absoluteString,
            "scheme": scheme,
            "is_universal": scheme == "https" || scheme == "http",
        ]
        stateLock.lock()
        pendingDeepLinks.append(record)
        stateLock.unlock()
    }

    /// Dispatches any of the 8 unified `os.*` capability actions through Rust `AgentKernel`
    /// governance via generated `IronsideControlPlane` bindings.
    public func dispatchGovernedAction(
        handle: OpaquePointer,
        action: String,
        actor: String = "human",
        params: [String: Any]
    ) -> (rc: Int32, response: IronsideOsCapabilityResponse?) {
        let envelope: [String: Any] = [
            "action": action,
            "actor": actor,
            "params": params,
        ]
        guard JSONSerialization.isValidJSONObject(envelope),
              let data = try? JSONSerialization.data(withJSONObject: envelope),
              let jsonStr = String(data: data, encoding: .utf8)
        else {
            return (-1, IronsideOsCapabilityResponse(
                ok: false,
                status: nil,
                code: IronsideOsErrorCode.invalidInput.rawValue,
                error: "invalid JSON payload",
                approvalId: nil
            ))
        }
        let rc = IronsideControlPlane.dispatchOsCapabilityJson(handle, requestJson: jsonStr)
        guard let rawResult = IronsideControlPlane.takeOsCapabilityResultJson(handle),
              let resultData = rawResult.data(using: .utf8),
              let parsed = try? decoder.decode(IronsideOsCapabilityResponse.self, from: resultData)
        else {
            return (rc, nil)
        }
        return (rc, parsed)
    }

    /// Executes a canonical `CallbackOsCapabilityHost` JSON envelope
    /// `{"domain":"...","op":"...","params":{...}}` against real iOS frameworks.
    @objc public func executeNativeRequestJson(_ requestJson: String) -> String {
        guard let data = requestJson.data(using: .utf8),
              let root = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              let domain = root["domain"] as? String,
              let op = root["op"] as? String
        else {
            return encodeError(.invalidInput, detail: "malformed capability JSON envelope")
        }
        let params = (root["params"] as? [String: Any]) ?? [:]
        switch domain {
        case "secure_storage":
            return handleSecureStorage(op: op, params: params)
        case "biometrics":
            return handleBiometrics(op: op, params: params)
        case "notifications":
            return handleNotifications(op: op, params: params)
        case "clipboard":
            return handleClipboard(op: op, params: params)
        case "share_picker":
            return handleSharePicker(op: op, params: params)
        case "deep_links":
            return handleDeepLinks(op: op, params: params)
        case "permissions":
            return handlePermissions(op: op, params: params)
        case "device_state":
            return handleDeviceState(op: op)
        default:
            return encodeError(.unsupported, detail: "unknown domain: \(domain)")
        }
    }

    // MARK: - Shared Internal Helpers

    func currentPresenter() -> UIViewController? {
        runOnMainSync {
            guard let root = self.viewController else { return nil }
            var top = root
            while let presented = top.presentedViewController {
                top = presented
            }
            return top
        }
    }

    func runOnMainSync<T>(_ work: () -> T) -> T {
        if Thread.isMainThread {
            return work()
        }
        return DispatchQueue.main.sync(execute: work)
    }

    /// Bridges an async iOS system API synchronously without deadlocking the main thread:
    /// pumps `RunLoop.current` if invoked on the main thread, or waits on `DispatchSemaphore` off-main.
    func awaitAsync<T>(
        timeoutSeconds: TimeInterval,
        _ start: (@escaping (T) -> Void) -> Void
    ) -> T? {
        let lock = NSLock()
        var result: T?
        var completed = false
        let sem = DispatchSemaphore(value: 0)
        start { value in
            lock.lock()
            if !completed {
                result = value
                completed = true
                lock.unlock()
                sem.signal()
            } else {
                lock.unlock()
            }
        }
        let deadline = Date(timeIntervalSinceNow: timeoutSeconds)
        if Thread.isMainThread {
            while Date() < deadline {
                lock.lock()
                let done = completed
                let val = result
                lock.unlock()
                if done { return val }
                RunLoop.current.run(mode: .default, before: Date(timeIntervalSinceNow: 0.015))
            }
            lock.lock()
            let val = completed ? result : nil
            lock.unlock()
            return val
        }
        _ = sem.wait(timeout: .now() + timeoutSeconds)
        lock.lock()
        let val = completed ? result : nil
        lock.unlock()
        return val
    }

    func isValidIdentifier(_ value: String) -> Bool {
        !value.isEmpty && !value.unicodeScalars.contains { CharacterSet.controlCharacters.contains($0) }
    }

    func encodeOk(_ data: [String: Any]) -> String {
        encodeJson(["ok": true, "data": data])
    }

    func encodeError(_ code: IronsideOsErrorCode, detail: String) -> String {
        encodeJson(["ok": false, "code": code.rawValue, "error": detail])
    }

    func encodeJson(_ object: [String: Any]) -> String {
        guard JSONSerialization.isValidJSONObject(object),
              let data = try? JSONSerialization.data(withJSONObject: object),
              let str = String(data: data, encoding: .utf8)
        else {
            return "{\"ok\":false,\"code\":\"internal\",\"error\":\"json encoding failed\"}"
        }
        return str
    }
}
#endif
