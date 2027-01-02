// IronsideOsCapabilitiesSecurity.swift
// iOS OS capability domains: SecureStorage (Keychain), Biometrics (LocalAuthentication),
// and Permissions (UserNotifications / AVFoundation / Photos / LocalAuthentication).

#if canImport(UIKit)
import AVFoundation
import Foundation
import LocalAuthentication
import Photos
import Security
import UserNotifications

extension IronsideOsCapabilitiesBridge {
    // MARK: - 1. SecureStorage (Keychain)

    public func secureStorageGet(service: String, account: String) -> Result<Data?, IronsideOsErrorCode> {
        guard isValidIdentifier(service), isValidIdentifier(account) else { return .failure(.invalidInput) }
        let query: [CFString: Any] = [
            kSecClass: kSecClassGenericPassword,
            kSecAttrService: service,
            kSecAttrAccount: account,
            kSecReturnData: true,
            kSecMatchLimit: kSecMatchLimitOne,
        ]
        var item: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &item)
        if status == errSecItemNotFound {
            return .success(nil)
        }
        guard status == errSecSuccess else {
            return .failure(Self.normalizeSecStatus(status))
        }
        return .success(item as? Data)
    }

    public func secureStorageSet(service: String, account: String, secret: Data) -> Result<Void, IronsideOsErrorCode> {
        guard isValidIdentifier(service), isValidIdentifier(account) else { return .failure(.invalidInput) }
        let addQuery: [CFString: Any] = [
            kSecClass: kSecClassGenericPassword,
            kSecAttrService: service,
            kSecAttrAccount: account,
            kSecAttrAccessible: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
            kSecValueData: secret,
        ]
        var status = SecItemAdd(addQuery as CFDictionary, nil)
        if status == errSecDuplicateItem {
            let matchQuery: [CFString: Any] = [
                kSecClass: kSecClassGenericPassword,
                kSecAttrService: service,
                kSecAttrAccount: account,
            ]
            let updateAttrs: [CFString: Any] = [
                kSecAttrAccessible: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
                kSecValueData: secret,
            ]
            status = SecItemUpdate(matchQuery as CFDictionary, updateAttrs as CFDictionary)
        }
        guard status == errSecSuccess else {
            return .failure(Self.normalizeSecStatus(status))
        }
        return .success(())
    }

    public func secureStorageDelete(service: String, account: String) -> Result<Bool, IronsideOsErrorCode> {
        guard isValidIdentifier(service), isValidIdentifier(account) else { return .failure(.invalidInput) }
        let query: [CFString: Any] = [
            kSecClass: kSecClassGenericPassword,
            kSecAttrService: service,
            kSecAttrAccount: account,
        ]
        let status = SecItemDelete(query as CFDictionary)
        if status == errSecItemNotFound {
            return .success(false)
        }
        guard status == errSecSuccess else {
            return .failure(Self.normalizeSecStatus(status))
        }
        return .success(true)
    }

    func handleSecureStorage(op: String, params: [String: Any]) -> String {
        let service = params["service"] as? String ?? ""
        let account = params["account"] as? String ?? ""
        switch op {
        case "get":
            switch secureStorageGet(service: service, account: account) {
            case let .success(data?):
                return encodeOk(["found": true, "secret_base64": data.base64EncodedString()])
            case .success(nil):
                return encodeOk(["found": false])
            case let .failure(code):
                return encodeError(code, detail: "keychain get failed")
            }
        case "set":
            let secretData: Data
            if let b64 = params["secret_base64"] as? String, let decoded = Data(base64Encoded: b64) {
                secretData = decoded
            } else if let plain = params["secret"] as? String, let utf8 = plain.data(using: .utf8) {
                secretData = utf8
            } else {
                return encodeError(.invalidInput, detail: "missing or invalid secret_base64")
            }
            switch secureStorageSet(service: service, account: account, secret: secretData) {
            case .success:
                return encodeOk([:])
            case let .failure(code):
                return encodeError(code, detail: "keychain set failed")
            }
        case "delete":
            switch secureStorageDelete(service: service, account: account) {
            case let .success(deleted):
                return encodeOk(["deleted": deleted])
            case let .failure(code):
                return encodeError(code, detail: "keychain delete failed")
            }
        default:
            return encodeError(.unsupported, detail: "unknown secure_storage op: \(op)")
        }
    }

    // MARK: - 2. Biometrics (LocalAuthentication)

    public func biometricsAvailability() -> [String: Any] {
        let bioCtx = LAContext()
        var bioErr: NSError?
        let bioAvailable = bioCtx.canEvaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, error: &bioErr)

        let fallbackCtx = LAContext()
        var fallbackErr: NSError?
        let fallbackAvailable = fallbackCtx.canEvaluatePolicy(.deviceOwnerAuthentication, error: &fallbackErr)

        let kind = Self.biometryKindString(bioCtx.biometryType)
        let enrolled: Bool
        if bioAvailable {
            enrolled = true
        } else if let err = bioErr, LAError.Code(rawValue: err.code) == .biometryNotEnrolled {
            enrolled = false
        } else {
            enrolled = false
        }
        var out: [String: Any] = [
            "available": bioAvailable,
            "enrolled": enrolled,
            "kind": kind,
            "fallback_available": fallbackAvailable,
        ]
        if let desc = bioErr?.localizedDescription {
            out["reason"] = desc
        }
        return out
    }

    public func biometricsAuthenticate(
        reason: String,
        allowDeviceCredentialFallback: Bool,
        cancelLabel: String?
    ) -> Result<[String: Any], IronsideOsError> {
        let trimmed = reason.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else {
            return .failure(IronsideOsError(.invalidInput, "biometric reason must not be empty"))
        }
        let context = LAContext()
        if let cancelLabel, !cancelLabel.isEmpty {
            context.localizedCancelTitle = cancelLabel
        }
        let policy: LAPolicy = allowDeviceCredentialFallback
            ? .deviceOwnerAuthentication
            : .deviceOwnerAuthenticationWithBiometrics
        var checkErr: NSError?
        guard context.canEvaluatePolicy(policy, error: &checkErr) else {
            let code = checkErr.map(Self.normalizeBiometricError) ?? .unavailable
            return .failure(IronsideOsError(code, checkErr?.localizedDescription ?? "biometrics unavailable"))
        }
        let usedKind = Self.biometryKindString(context.biometryType)
        let outcome: (Bool, NSError?)? = awaitAsync(timeoutSeconds: 60.0) { finish in
            context.evaluatePolicy(policy, localizedReason: trimmed) { success, err in
                finish((success, err as NSError?))
            }
        }
        guard let (success, evalErr) = outcome else {
            return .failure(IronsideOsError(.cancelled, "biometric evaluation timed out"))
        }
        if success {
            let resolvedKind = (usedKind == "none" && allowDeviceCredentialFallback)
                ? "device_credential"
                : usedKind
            return .success(["authenticated": true, "used_kind": resolvedKind])
        }
        let code = evalErr.map(Self.normalizeBiometricError) ?? .denied
        return .failure(IronsideOsError(code, evalErr?.localizedDescription ?? "authentication failed"))
    }

    func handleBiometrics(op: String, params: [String: Any]) -> String {
        switch op {
        case "availability":
            return encodeOk(biometricsAvailability())
        case "authenticate":
            let reason = params["reason"] as? String ?? ""
            let fallback = params["allow_device_credential_fallback"] as? Bool ?? false
            let cancelLabel = params["cancel_label"] as? String
            switch biometricsAuthenticate(
                reason: reason,
                allowDeviceCredentialFallback: fallback,
                cancelLabel: cancelLabel
            ) {
            case let .success(data):
                return encodeOk(data)
            case let .failure(err):
                return encodeError(err.code, detail: err.detail)
            }
        default:
            return encodeError(.unsupported, detail: "unknown biometrics op: \(op)")
        }
    }

    // MARK: - 7. Permissions

    func handlePermissions(op: String, params: [String: Any]) -> String {
        guard let perm = params["permission"] as? String, !perm.isEmpty else {
            return encodeError(.invalidInput, detail: "missing permission name")
        }
        switch op {
        case "check":
            return encodeOk(["status": checkPermissionStatus(perm)])
        case "request":
            return encodeOk(["status": requestPermissionStatus(perm)])
        default:
            return encodeError(.unsupported, detail: "unknown permissions op: \(op)")
        }
    }

    private func checkPermissionStatus(_ permission: String) -> String {
        switch permission {
        case "notifications":
            let settings: UNNotificationSettings? = awaitAsync(timeoutSeconds: 5.0) { finish in
                UNUserNotificationCenter.current().getNotificationSettings { finish($0) }
            }
            guard let settings else { return "not_determined" }
            switch settings.authorizationStatus {
            case .authorized, .ephemeral: return "granted"
            case .provisional: return "limited"
            case .denied: return "denied"
            case .notDetermined: return "not_determined"
            @unknown default: return "not_determined"
            }
        case "camera":
            return Self.mapAvStatus(AVCaptureDevice.authorizationStatus(for: .video))
        case "microphone":
            return Self.mapAvStatus(AVCaptureDevice.authorizationStatus(for: .audio))
        case "photos":
            return Self.mapPhotoStatus(PHPhotoLibrary.authorizationStatus(for: .readWrite))
        case "biometrics":
            var err: NSError?
            let ok = LAContext().canEvaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, error: &err)
            if ok { return "granted" }
            if let err, LAError.Code(rawValue: err.code) == .biometryLockout { return "restricted" }
            return "denied"
        case "files":
            return "granted"
        case "location_when_in_use", "location_always", "contacts", "bluetooth":
            return "not_determined"
        default:
            return "unsupported"
        }
    }

    private func requestPermissionStatus(_ permission: String) -> String {
        switch permission {
        case "notifications":
            switch authorizeNotifications() {
            case let .success(granted): return granted ? "granted" : "denied"
            case .failure: return "denied"
            }
        case "camera":
            let granted: Bool? = awaitAsync(timeoutSeconds: 30.0) { finish in
                AVCaptureDevice.requestAccess(for: .video) { finish($0) }
            }
            return (granted == true) ? "granted" : "denied"
        case "microphone":
            let granted: Bool? = awaitAsync(timeoutSeconds: 30.0) { finish in
                AVCaptureDevice.requestAccess(for: .audio) { finish($0) }
            }
            return (granted == true) ? "granted" : "denied"
        case "photos":
            let status: PHAuthorizationStatus? = awaitAsync(timeoutSeconds: 30.0) { finish in
                PHPhotoLibrary.requestAuthorization(for: .readWrite) { finish($0) }
            }
            return status.map(Self.mapPhotoStatus) ?? "denied"
        case "biometrics", "files":
            return checkPermissionStatus(permission)
        default:
            return "unsupported"
        }
    }

    /// Normalizes iOS Keychain `OSStatus` codes into canonical cross-platform error codes.
    public static func normalizeSecStatus(_ status: OSStatus) -> IronsideOsErrorCode {
        switch status {
        case errSecAuthFailed, errSecInteractionNotAllowed:
            return .denied
        case errSecUserCanceled:
            return .cancelled
        case errSecUnimplemented:
            return .unsupported
        case errSecParam:
            return .invalidInput
        default:
            return .internalError
        }
    }

    public static func normalizeBiometricError(_ error: NSError) -> IronsideOsErrorCode {
        switch LAError.Code(rawValue: error.code) {
        case .userCancel, .appCancel, .systemCancel:
            return .cancelled
        case .authenticationFailed:
            return .denied
        case .biometryLockout:
            return .restricted
        case .biometryNotAvailable, .biometryNotEnrolled, .passcodeNotSet:
            return .unavailable
        default:
            return .internalError
        }
    }

    private static func biometryKindString(_ biometryType: LABiometryType) -> String {
        switch biometryType {
        case .touchID:
            return "fingerprint"
        case .faceID:
            return "face"
        case .none:
            return "none"
        default:
            if #available(iOS 17.0, *), biometryType == .opticID {
                return "iris"
            }
            return "none"
        }
    }

    private static func mapAvStatus(_ status: AVAuthorizationStatus) -> String {
        switch status {
        case .authorized: return "granted"
        case .denied: return "denied"
        case .restricted: return "restricted"
        case .notDetermined: return "not_determined"
        @unknown default: return "not_determined"
        }
    }

    private static func mapPhotoStatus(_ status: PHAuthorizationStatus) -> String {
        switch status {
        case .authorized: return "granted"
        case .limited: return "limited"
        case .denied: return "denied"
        case .restricted: return "restricted"
        case .notDetermined: return "not_determined"
        @unknown default: return "not_determined"
        }
    }
}
#endif
