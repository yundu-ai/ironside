// IronsideOsCapabilitiesSharing.swift
// iOS OS capability domains: Notifications (UserNotifications), Clipboard (UIPasteboard),
// and Share & Picker (UIActivityViewController / UIDocumentPickerViewController).

#if canImport(UIKit)
import CoreGraphics
import Foundation
import UIKit
import UniformTypeIdentifiers
import UserNotifications

final class IronsideDocumentPickerDelegate: NSObject, UIDocumentPickerDelegate {
    private let onComplete: ([URL]?) -> Void
    private var finished = false

    init(onComplete: @escaping ([URL]?) -> Void) {
        self.onComplete = onComplete
        super.init()
    }

    func documentPicker(_ controller: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) {
        guard !finished else { return }
        finished = true
        onComplete(urls)
    }

    func documentPickerWasCancelled(_ controller: UIDocumentPickerViewController) {
        guard !finished else { return }
        finished = true
        onComplete(nil)
    }
}

extension IronsideOsCapabilitiesBridge {
    // MARK: - 3. Notifications (UserNotifications)

    public func authorizeNotifications() -> Result<Bool, IronsideOsError> {
        let center = UNUserNotificationCenter.current()
        let outcome: (Bool, Error?)? = awaitAsync(timeoutSeconds: 30.0) { finish in
            center.requestAuthorization(options: [.alert, .badge, .sound]) { granted, err in
                finish((granted, err))
            }
        }
        guard let (granted, err) = outcome else {
            return .failure(IronsideOsError(.cancelled, "notification authorization timed out"))
        }
        if let err {
            return .failure(IronsideOsError(.internalError, err.localizedDescription))
        }
        return .success(granted)
    }

    public func postNotification(
        id: String?,
        title: String,
        subtitle: String?,
        body: String,
        badge: NSNumber?,
        sound: Bool
    ) -> Result<[String: Any], IronsideOsError> {
        guard !title.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
            || !body.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        else {
            return .failure(IronsideOsError(.invalidInput, "notification title and body cannot both be empty"))
        }
        let identifier = (id?.isEmpty == false) ? id! : "ironside-\(UUID().uuidString)"
        let content = UNMutableNotificationContent()
        content.title = title
        if let subtitle, !subtitle.isEmpty {
            content.subtitle = subtitle
        }
        content.body = body
        if let badge {
            content.badge = badge
        }
        if sound {
            content.sound = .default
        }
        let request = UNNotificationRequest(identifier: identifier, content: content, trigger: nil)
        let center = UNUserNotificationCenter.current()
        let addErr: Error?? = awaitAsync(timeoutSeconds: 10.0) { finish in
            center.add(request) { err in
                finish(err)
            }
        }
        guard let unwrapped = addErr else {
            return .failure(IronsideOsError(.internalError, "notification scheduling timed out"))
        }
        if let err = unwrapped {
            return .failure(IronsideOsError(.internalError, err.localizedDescription))
        }
        return .success(["id": identifier, "delivered": true])
    }

    func handleNotifications(op: String, params: [String: Any]) -> String {
        switch op {
        case "authorize":
            switch authorizeNotifications() {
            case let .success(granted):
                return encodeOk(["granted": granted, "status": granted ? "granted" : "denied"])
            case let .failure(err):
                return encodeError(err.code, detail: err.detail)
            }
        case "post":
            let id = params["id"] as? String
            let title = params["title"] as? String ?? ""
            let subtitle = params["subtitle"] as? String
            let body = params["body"] as? String ?? ""
            let badge = params["badge"] as? NSNumber
            let sound = params["sound"] as? Bool ?? true
            switch postNotification(id: id, title: title, subtitle: subtitle, body: body, badge: badge, sound: sound) {
            case let .success(data):
                return encodeOk(data)
            case let .failure(err):
                return encodeError(err.code, detail: err.detail)
            }
        case "cancel":
            guard let id = params["id"] as? String, !id.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
                return encodeError(.invalidInput, detail: "missing notification id")
            }
            let center = UNUserNotificationCenter.current()
            center.removePendingNotificationRequests(withIdentifiers: [id])
            center.removeDeliveredNotifications(withIdentifiers: [id])
            return encodeOk(["cancelled": true])
        case "request_push_token":
            stateLock.lock()
            let tok = apnsPushToken
            stateLock.unlock()
            if let tok, !tok.isEmpty {
                return encodeOk(["token": tok, "provider": "apns"])
            }
            return encodeError(.unavailable, detail: "APNs push token not yet registered by AppDelegate")
        default:
            return encodeError(.unsupported, detail: "unknown notifications op: \(op)")
        }
    }

    // MARK: - 4. Clipboard (UIPasteboard.general)

    func handleClipboard(op: String, params: [String: Any]) -> String {
        switch op {
        case "read_text":
            let text: String? = runOnMainSync { UIPasteboard.general.string }
            if let text {
                return encodeOk(["found": true, "text": text])
            }
            return encodeOk(["found": false])
        case "write_text":
            guard let text = params["text"] as? String else {
                return encodeError(.invalidInput, detail: "missing clipboard text")
            }
            runOnMainSync { UIPasteboard.general.string = text }
            return encodeOk([:])
        case "clear":
            runOnMainSync { UIPasteboard.general.items = [] }
            return encodeOk(["cleared": true])
        case "has_image":
            let hasImage: Bool = runOnMainSync { UIPasteboard.general.hasImages }
            return encodeOk(["has_image": hasImage])
        case "read":
            let fmt = params["format"] as? String ?? "text"
            return handleClipboardRead(format: fmt)
        case "write":
            let fmt = params["format"] as? String ?? "text"
            return handleClipboardWrite(format: fmt, params: params)
        default:
            return encodeError(.unsupported, detail: "unknown clipboard op: \(op)")
        }
    }

    private func handleClipboardRead(format: String) -> String {
        switch format {
        case "text":
            let text: String? = runOnMainSync { UIPasteboard.general.string }
            return text.map { encodeOk(["found": true, "text": $0]) } ?? encodeOk(["found": false])
        case "html":
            let html: String? = runOnMainSync {
                if let data = UIPasteboard.general.data(forPasteboardType: UTType.html.identifier) {
                    return String(data: data, encoding: .utf8)
                }
                return UIPasteboard.general.value(forPasteboardType: UTType.html.identifier) as? String
            }
            let alt: String? = runOnMainSync { UIPasteboard.general.string }
            guard let html else { return encodeOk(["found": false]) }
            var out: [String: Any] = ["found": true, "html": html]
            if let alt { out["alt_text"] = alt }
            return encodeOk(out)
        case "image_rgba":
            let encoded: [String: Any]? = runOnMainSync {
                guard let image = UIPasteboard.general.image, let cgImage = image.cgImage else { return nil }
                let width = cgImage.width
                let height = cgImage.height
                guard width > 0, height > 0 else { return nil }
                var rgba = Data(count: width * height * 4)
                let ok: Bool = rgba.withUnsafeMutableBytes { raw in
                    guard let base = raw.baseAddress,
                          let ctx = CGContext(
                              data: base,
                              width: width,
                              height: height,
                              bitsPerComponent: 8,
                              bytesPerRow: width * 4,
                              space: CGColorSpaceCreateDeviceRGB(),
                              bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
                          )
                    else { return false }
                    ctx.draw(cgImage, in: CGRect(x: 0, y: 0, width: width, height: height))
                    return true
                }
                guard ok else { return nil }
                return ["found": true, "width": width, "height": height, "rgba_base64": rgba.base64EncodedString()]
            }
            return encoded.map { encodeOk($0) } ?? encodeOk(["found": false])
        case "files":
            let paths: [String] = runOnMainSync {
                (UIPasteboard.general.urls ?? []).map { $0.isFileURL ? $0.path : $0.absoluteString }
            }
            if paths.isEmpty { return encodeOk(["found": false]) }
            return encodeOk(["found": true, "paths": paths])
        default:
            return encodeError(.unsupported, detail: "unsupported clipboard format: \(format)")
        }
    }

    private func handleClipboardWrite(format: String, params: [String: Any]) -> String {
        switch format {
        case "text":
            guard let text = params["text"] as? String else {
                return encodeError(.invalidInput, detail: "missing text")
            }
            runOnMainSync { UIPasteboard.general.string = text }
            return encodeOk([:])
        case "html":
            guard let html = params["html"] as? String else {
                return encodeError(.invalidInput, detail: "missing html")
            }
            let alt = params["alt_text"] as? String
            runOnMainSync {
                var item: [String: Any] = [UTType.html.identifier: Data(html.utf8)]
                if let alt { item[UTType.utf8PlainText.identifier] = alt }
                UIPasteboard.general.setItems([item], options: [:])
            }
            return encodeOk([:])
        case "image_rgba":
            guard let width = (params["width"] as? NSNumber)?.intValue,
                  let height = (params["height"] as? NSNumber)?.intValue,
                  width > 0, height > 0,
                  let b64 = params["rgba_base64"] as? String,
                  let rgba = Data(base64Encoded: b64),
                  rgba.count == width * height * 4
            else {
                return encodeError(.invalidInput, detail: "invalid image_rgba payload")
            }
            let wrote: Bool = runOnMainSync {
                guard let provider = CGDataProvider(data: rgba as CFData),
                      let cgImage = CGImage(
                          width: width,
                          height: height,
                          bitsPerComponent: 8,
                          bitsPerPixel: 32,
                          bytesPerRow: width * 4,
                          space: CGColorSpaceCreateDeviceRGB(),
                          bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.last.rawValue),
                          provider: provider,
                          decode: nil,
                          shouldInterpolate: false,
                          intent: .defaultIntent
                      )
                else { return false }
                UIPasteboard.general.image = UIImage(cgImage: cgImage)
                return true
            }
            return wrote ? encodeOk([:]) : encodeError(.internalError, detail: "failed to construct UIImage")
        case "files":
            guard let paths = params["paths"] as? [String], !paths.isEmpty else {
                return encodeError(.invalidInput, detail: "missing file paths")
            }
            let urls = paths.compactMap { p -> URL? in
                p.contains("://") ? URL(string: p) : URL(fileURLWithPath: p)
            }
            runOnMainSync { UIPasteboard.general.urls = urls }
            return encodeOk([:])
        default:
            return encodeError(.unsupported, detail: "unsupported clipboard write format: \(format)")
        }
    }

    // MARK: - 5. ShareAndPicker (UIActivityViewController / UIDocumentPickerViewController)

    func handleSharePicker(op: String, params: [String: Any]) -> String {
        switch op {
        case "share", "share_text", "share_url":
            var items: [Any] = []
            if let text = params["text"] as? String, !text.isEmpty {
                items.append(text)
            }
            if let urlStr = params["url"] as? String, !urlStr.isEmpty, let url = URL(string: urlStr) {
                items.append(url)
            }
            if let paths = params["file_paths"] as? [String] {
                for p in paths where !p.isEmpty {
                    items.append(p.contains("://") ? (URL(string: p) ?? URL(fileURLWithPath: p)) : URL(fileURLWithPath: p))
                }
            }
            guard !items.isEmpty else {
                return encodeError(.invalidInput, detail: "share payload is empty")
            }
            guard let presenter = currentPresenter() else {
                return encodeError(.unavailable, detail: "no active UIViewController to present share sheet")
            }
            let outcome: (Bool, String?, Error?)? = awaitAsync(timeoutSeconds: 120.0) { finish in
                DispatchQueue.main.async {
                    let vc = UIActivityViewController(activityItems: items, applicationActivities: nil)
                    if let pop = vc.popoverPresentationController {
                        pop.sourceView = presenter.view
                        pop.sourceRect = CGRect(
                            x: presenter.view.bounds.midX,
                            y: presenter.view.bounds.midY,
                            width: 1,
                            height: 1
                        )
                    }
                    vc.completionWithItemsHandler = { activityType, completed, _, error in
                        finish((completed, activityType?.rawValue, error))
                    }
                    presenter.present(vc, animated: true)
                }
            }
            guard let (completed, activity, err) = outcome else {
                return encodeError(.cancelled, detail: "share sheet timed out")
            }
            if let err {
                return encodeError(.internalError, detail: err.localizedDescription)
            }
            if !completed {
                return encodeError(.cancelled, detail: "user dismissed share sheet")
            }
            var data: [String: Any] = ["completed": true]
            if let activity { data["target_activity"] = activity }
            return encodeOk(data)

        case "pick_files":
            guard let presenter = currentPresenter() else {
                return encodeError(.unavailable, detail: "no active UIViewController to present document picker")
            }
            let multiple = params["multiple"] as? Bool ?? false
            let directory = params["directory"] as? Bool ?? false
            let contentTypes = Self.resolveContentTypes(directory: directory, rawFilters: params["filters"] as? [[String: Any]])
            let picked: [URL]?? = awaitAsync(timeoutSeconds: 180.0) { [weak self] finish in
                DispatchQueue.main.async {
                    guard let self else { finish(nil); return }
                    let picker = UIDocumentPickerViewController(forOpeningContentTypes: contentTypes, asCopy: false)
                    picker.allowsMultipleSelection = multiple
                    let delegate = IronsideDocumentPickerDelegate { [weak self] urls in
                        self?.activePickerDelegate = nil
                        finish(urls)
                    }
                    self.activePickerDelegate = delegate
                    picker.delegate = delegate
                    presenter.present(picker, animated: true)
                }
            }
            guard let urlsOpt = picked else {
                return encodeError(.cancelled, detail: "document picker timed out")
            }
            guard let urls = urlsOpt else {
                return encodeError(.cancelled, detail: "user cancelled document picker")
            }
            return encodeOk(["items": urls.map(Self.pickedItemDictionary(for:))])

        case "pick_media", "save_file":
            return encodeError(.unsupported, detail: "\(op) requires host PHPicker/export delegate wiring")
        default:
            return encodeError(.unsupported, detail: "unknown share_picker op: \(op)")
        }
    }

    private static func resolveContentTypes(
        directory: Bool,
        rawFilters: [[String: Any]]?
    ) -> [UTType] {
        if directory { return [.folder] }
        var types: [UTType] = []
        for filter in rawFilters ?? [] {
            for ext in (filter["extensions"] as? [String]) ?? [] {
                let cleaned = ext.trimmingCharacters(in: CharacterSet(charactersIn: ". "))
                if let ut = UTType(filenameExtension: cleaned) {
                    types.append(ut)
                }
            }
        }
        return types.isEmpty ? [.item] : types
    }

    private static func pickedItemDictionary(for url: URL) -> [String: Any] {
        let accessed = url.startAccessingSecurityScopedResource()
        defer { if accessed { url.stopAccessingSecurityScopedResource() } }
        var item: [String: Any] = [
            "path_or_uri": url.isFileURL ? url.path : url.absoluteString,
            "display_name": url.lastPathComponent,
        ]
        if let ut = UTType(filenameExtension: url.pathExtension), let mime = ut.preferredMIMEType {
            item["mime_type"] = mime
        }
        if let values = try? url.resourceValues(forKeys: [.fileSizeKey]), let size = values.fileSize {
            item["size_bytes"] = size
        }
        return item
    }
}
#endif
