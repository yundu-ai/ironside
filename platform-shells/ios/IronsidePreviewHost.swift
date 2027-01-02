#if DEBUG
import AVFoundation
import Foundation
import Network
import UIKit

/// Parsed `ironside-dev://<host>:<port>?token=<token>&v=1` QR connection URI (ADR-0042).
struct IronsidePreviewUri: Equatable {
    let host: String; let port: UInt16; let token: String; let version: UInt8
    var uriString: String { "ironside-dev://\(host):\(port)?token=\(token)&v=\(version)" }

    static func parse(_ raw: String) throws -> IronsidePreviewUri {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard trimmed.hasPrefix("ironside-dev://") else { throw err("URI 必须以 ironside-dev:// 开头") }
        let rest = String(trimmed.dropFirst("ironside-dev://".count))
        guard let qIdx = rest.firstIndex(of: "?") else { throw err("URI 缺少查询参数") }
        let auth = String(rest[..<qIdx]), query = String(rest[rest.index(after: qIdx)...])
        guard let cIdx = auth.lastIndex(of: ":") else { throw err("URI 缺少端口") }
        let host = String(auth[..<cIdx]), portStr = String(auth[auth.index(after: cIdx)...])
        guard !host.isEmpty, let port = UInt16(portStr) else { throw err("无效主机或端口: \(auth)") }
        var token: String?; var version: UInt8 = 1
        for pair in query.split(separator: "&") {
            guard let eq = pair.firstIndex(of: "=") else { continue }
            let k = String(pair[..<eq]), v = String(pair[pair.index(after: eq)...])
            if k == "token", !v.isEmpty { token = v }
            if k == "v" { guard let p = UInt8(v) else { throw err("无效协议版本: \(v)") }; version = p }
        }
        guard let finalToken = token else { throw err("URI 缺少 token 参数") }
        return IronsidePreviewUri(host: host, port: port, token: finalToken, version: version)
    }

    private static func err(_ msg: String) -> NSError { NSError(domain: "IronsidePreview", code: 1, userInfo: [NSLocalizedDescriptionKey: msg]) }
}

struct PreviewViewportMetrics: Equatable {
    let logicalWidth: Float; let logicalHeight: Float; let scaleFactor: Float
    let safeArea: [Float]; let platform: String; let darkMode: Bool; let fontScale: Float; let reduceMotion: Bool

    static func capture(from view: UIView, traitCollection: UITraitCollection) -> PreviewViewportMetrics {
        let scale = Float(traitCollection.displayScale > 0 ? traitCollection.displayScale : (view.window?.windowScene?.screen.scale ?? 3.0))
        let safe = view.safeAreaInsets
        let fontScale = Float(max(0.5, min(3.0, UIFont.preferredFont(forTextStyle: .body).pointSize / 17.0)))
        return PreviewViewportMetrics(
            logicalWidth: Float(max(1.0, view.bounds.width)), logicalHeight: Float(max(1.0, view.bounds.height)),
            scaleFactor: scale, safeArea: [Float(safe.top), Float(safe.right), Float(safe.bottom), Float(safe.left)],
            platform: "ios", darkMode: traitCollection.userInterfaceStyle == .dark,
            fontScale: fontScale, reduceMotion: UIAccessibility.isReduceMotionEnabled
        )
    }

    func toJson() -> [String: Any] {
        ["logical_width": logicalWidth, "logical_height": logicalHeight, "scale_factor": scaleFactor,
         "safe_area": safeArea, "platform": platform, "dark_mode": darkMode, "font_scale": fontScale, "reduce_motion": reduceMotion]
    }
}

struct PreviewPoint { let x: Float; let y: Float }
enum PreviewPointerKind: String { case down, move, up, cancel }

enum PreviewInputEvent {
    case pointer(pointerId: UInt64, kind: PreviewPointerKind, position: PreviewPoint)
    case scroll(position: PreviewPoint, deltaX: Float, deltaY: Float)
    case imePreedit(text: String, cursor: Int?), imeCommit(text: String), keyboardHeight(Float), nativeControlJson([String: Any])

    func toJson() -> [String: Any] {
        switch self {
        case let .pointer(id, kind, p): return ["type": "pointer", "pointer_id": id, "kind": kind.rawValue, "position": ["x": p.x, "y": p.y]]
        case let .scroll(p, dx, dy): return ["type": "scroll", "position": ["x": p.x, "y": p.y], "delta_x": dx, "delta_y": dy]
        case let .imePreedit(t, c): var o: [String: Any] = ["type": "ime_preedit", "text": t]; if let c { o["cursor"] = c }; return o
        case let .imeCommit(t): return ["type": "ime_commit", "text": t]
        case let .keyboardHeight(h): return ["type": "keyboard_height", "height": h]
        case let .nativeControlJson(ev): return ["type": "native_control", "event": ev]
        }
    }
}

struct PreviewClientDebugEvent {
    let timestampMicros: UInt64; let frameSeq: UInt64; let gpuFrameUs: UInt64
    let droppedFrames: UInt32; let rttUs: UInt64; let message: String
    func toJson() -> [String: Any] {
        ["timestamp_micros": timestampMicros, "frame_seq": frameSeq, "gpu_frame_us": gpuFrameUs,
         "dropped_frames": droppedFrames, "rtt_us": rttUs, "message": message]
    }
}

struct PreviewCoalescedFrame {
    let frameSeq: UInt64; let kernelRevision: UInt64
    let sceneJson: [String: Any]; let nativeControls: [[String: Any]]
    let requiredAssets: [[String: Any]]; let vectorRefs: [[UInt64]]
}

/// Echo-suppression guard preventing RTT-induced cursor jumps during local `.native()` edits
/// without conflating client `event_sequence` with server `sync_revision` (ADR-0054).
final class PreviewNativeControlSyncGuard {
    private var localBaseSyncRevisions: [UInt64: (mountId: UInt64, baseSyncRev: UInt64)] = [:]
    private var appliedSnapshots: [UInt64: (mountId: UInt64, syncRev: UInt64)] = [:]

    func recordLocalEdit(widgetId: UInt64, mountInstanceId: UInt64 = 0, baseSyncRevision: UInt64) {
        let prev = localBaseSyncRevisions[widgetId]
        if prev == nil || mountInstanceId != prev!.mountId || baseSyncRevision >= prev!.baseSyncRev {
            localBaseSyncRevisions[widgetId] = (mountId: mountInstanceId, baseSyncRev: baseSyncRevision)
        }
    }

    func shouldApply(widgetId: UInt64, mountInstanceId: UInt64 = 0, syncRevision: UInt64) -> Bool {
        if let local = localBaseSyncRevisions[widgetId] {
            if mountInstanceId != 0 && local.mountId != 0 && mountInstanceId < local.mountId {
                return false
            }
            if mountInstanceId == local.mountId && syncRevision <= local.baseSyncRev {
                return false
            }
            if syncRevision > local.baseSyncRev || mountInstanceId > local.mountId {
                localBaseSyncRevisions.removeValue(forKey: widgetId)
            }
        }
        if let applied = appliedSnapshots[widgetId] {
            if mountInstanceId != 0 && applied.mountId != 0 && mountInstanceId < applied.mountId {
                return false
            }
            if mountInstanceId == applied.mountId && syncRevision < applied.syncRev {
                return false
            }
        }
        appliedSnapshots[widgetId] = (mountId: mountInstanceId, syncRev: syncRevision)
        return true
    }

    func clearLocalEdit(widgetId: UInt64) { localBaseSyncRevisions.removeValue(forKey: widgetId) }
}

typealias IronsidePreviewHost = IronsidePreviewClient

/// Debug-only modular iOS Preview Client (ADR-0041 / ADR-0042):
/// TCP length-prefixed frame client, token handshake, 1-slot frame coalescing,
/// high-frequency input coalescing, `.native()` sync_revision guard, asset cache,
/// Rebuilding capsule, cold state reset, and QR scanner entry.
final class IronsidePreviewClient {
    private static let magic: [UInt8] = [0x49, 0x50] // "IP"
    private static let protocolVersion: UInt8 = 1, encodingJson: UInt8 = 1
    private static let maxPayloadBytes = 16 * 1024 * 1024, maxCachedAssets = 128

    private weak var hostViewController: UIViewController?
    private let queue = DispatchQueue(label: "ai.yundu.ironside.preview.net", qos: .userInteractive)
    private var connection: NWConnection?, activeUri: IronsidePreviewUri?
    private(set) var isConnected = false, sessionId: UInt64?
    private var lastAppliedFrameSeq: UInt64 = 0, pendingFrameSlot: PreviewCoalescedFrame?, droppedOutOfOrderFrames: UInt32 = 0
    private var pendingInputs: [PreviewInputEvent] = [], assetCache: [String: [String: Any]] = [:], assetCacheOrder: [String] = []
    private var inflightAssets = Set<String>(), pingNonce: UInt64 = 0, pendingPingSentAtUs: [UInt64: UInt64] = [:], lastRttUs: UInt64 = 0
    private var rebuildingCapsule: UILabel?, launcherButton: UIButton?
    let nativeSyncGuard = PreviewNativeControlSyncGuard()
    var onFrameReady: ((PreviewCoalescedFrame) -> Void)?
    var onAssetReceived: (([String: Any], [String: Any]) -> Void)?
    var onConnectionStateChanged: ((Bool, String?) -> Void)?

    init(hostViewController: UIViewController) { self.hostViewController = hostViewController }

    func installDebugLauncherButton(in container: UIView) {
        guard launcherButton == nil else { return }
        let btn = UIButton(type: .system)
        btn.setTitle("QR", for: .normal); btn.titleLabel?.font = .monospacedSystemFont(ofSize: 11, weight: .semibold)
        btn.setTitleColor(.white, for: .normal); btn.backgroundColor = UIColor.black.withAlphaComponent(0.55)
        btn.layer.cornerRadius = 14; btn.translatesAutoresizingMaskIntoConstraints = false
        btn.addAction(UIAction { [weak self] _ in self?.presentConnectMenu() }, for: .touchUpInside)
        container.addSubview(btn)
        NSLayoutConstraint.activate([
            btn.topAnchor.constraint(equalTo: container.safeAreaLayoutGuide.topAnchor, constant: 6),
            btn.trailingAnchor.constraint(equalTo: container.safeAreaLayoutGuide.trailingAnchor, constant: -10),
            btn.widthAnchor.constraint(equalToConstant: 36), btn.heightAnchor.constraint(equalToConstant: 28),
        ])
        launcherButton = btn
    }

    func presentConnectMenu() {
        guard let vc = hostViewController else { return }
        let msg = isConnected ? "已连接: \(activeUri?.host ?? "")" : "扫码或输入 is dev --qr 连接串"
        let sheet = UIAlertController(title: "Ironside Preview (Debug)", message: msg, preferredStyle: .actionSheet)
        sheet.addAction(UIAlertAction(title: "扫描二维码", style: .default) { [weak self] _ in self?.presentQRScanner() })
        sheet.addAction(UIAlertAction(title: "手动输入 URI", style: .default) { [weak self] _ in self?.presentManualUriPrompt() })
        if isConnected {
            sheet.addAction(UIAlertAction(title: "冷重置状态 (Reset State)", style: .default) { [weak self] _ in self?.sendResetState() })
            sheet.addAction(UIAlertAction(title: "断开预览连接", style: .destructive) { [weak self] _ in self?.disconnect() })
        }
        sheet.addAction(UIAlertAction(title: "取消", style: .cancel))
        if let pop = sheet.popoverPresentationController { pop.sourceView = launcherButton ?? vc.view; pop.sourceRect = (launcherButton ?? vc.view).bounds }
        vc.present(sheet, animated: true)
    }

    func presentQRScanner() {
        guard let vc = hostViewController else { return }
        let scanner = IronsideQRScannerViewController(
            onUriScanned: { [weak self] raw in self?.connect(uriString: raw) },
            onRequestManualInput: { [weak self] in self?.presentManualUriPrompt() }
        )
        scanner.modalPresentationStyle = .fullScreen; vc.present(scanner, animated: true)
    }

    func presentManualUriPrompt() {
        guard let vc = hostViewController else { return }
        let alert = UIAlertController(title: "连接本地开发机", message: "输入 ironside-dev:// URI", preferredStyle: .alert)
        alert.addTextField { tf in
            tf.placeholder = "ironside-dev://192.168.1.10:9742?token=...&v=1"
            tf.text = self.activeUri?.uriString; tf.autocapitalizationType = .none; tf.autocorrectionType = .no
        }
        alert.addAction(UIAlertAction(title: "取消", style: .cancel))
        alert.addAction(UIAlertAction(title: "连接", style: .default) { [weak self] _ in
            if let text = alert.textFields?.first?.text, !text.isEmpty { self?.connect(uriString: text) }
        })
        vc.present(alert, animated: true)
    }

    func connect(uriString: String) {
        do { connect(uri: try IronsidePreviewUri.parse(uriString)) } catch { showBanner(error.localizedDescription, autoHide: true) }
    }
    func connect(uri: IronsidePreviewUri) {
        disconnect()
        guard let nwPort = NWEndpoint.Port(rawValue: uri.port) else { return }
        activeUri = uri; let params = NWParameters.tcp; params.allowLocalEndpointReuse = true
        let conn = NWConnection(host: NWEndpoint.Host(uri.host), port: nwPort, using: params)
        connection = conn
        conn.stateUpdateHandler = { [weak self] state in
            guard let self else { return }
            switch state {
            case .ready: self.sendHello(token: uri.token); self.receiveNextFrameHeader(on: conn)
            case let .failed(err): DispatchQueue.main.async { self.handleDisconnect(reason: "连接失败: \(err.localizedDescription)") }
            case .cancelled: DispatchQueue.main.async { self.handleDisconnect(reason: nil) }
            default: break
            }
        }
        conn.start(queue: queue)
    }
    func disconnect(reason: String? = nil) {
        connection?.stateUpdateHandler = nil; connection?.cancel(); connection = nil
        isConnected = false; sessionId = nil; lastAppliedFrameSeq = 0; pendingFrameSlot = nil
        pendingInputs.removeAll(); inflightAssets.removeAll()
        if let reason, !reason.isEmpty {
            showBanner(reason, autoHide: true)
            onConnectionStateChanged?(false, reason)
        } else {
            hideBanner()
        }
    }
    func sendViewportChanged() {
        guard isConnected, let m = captureCurrentViewport() else { return }
        sendJsonObject(["kind": "viewport_changed", "viewport": m.toJson()])
    }

    func sendResetState() {
        guard isConnected else { return }
        sendJsonObject(["kind": "reset_state"])
    }

    func enqueueInputEvent(_ event: PreviewInputEvent) {
        guard isConnected else { return }
        switch event {
        case let .pointer(id, .move, pos):
            if case let .pointer(prevId, .move, _) = pendingInputs.last, prevId == id {
                pendingInputs[pendingInputs.count - 1] = .pointer(pointerId: id, kind: .move, position: pos); return
            }
        case let .scroll(pos, dx, dy):
            if case let .scroll(_, pdx, pdy) = pendingInputs.last {
                pendingInputs[pendingInputs.count - 1] = .scroll(position: pos, deltaX: pdx + dx, deltaY: pdy + dy); return
            }
        case .keyboardHeight:
            if case .keyboardHeight = pendingInputs.last { pendingInputs[pendingInputs.count - 1] = event; return }
        default: break
        }
        pendingInputs.append(event)
    }

    func flushInputBatchIfNeeded() {
        guard isConnected, !pendingInputs.isEmpty else { return }
        let batch = pendingInputs.map { $0.toJson() }; pendingInputs.removeAll(keepingCapacity: true)
        sendJsonObject(["kind": "input_batch", "events": batch])
    }
    func reportFrameMetrics(frameSeq: UInt64, gpuFrameUs: UInt64, message: String = "ios_gpu_frame") {
        sendDebugEvents([PreviewClientDebugEvent(timestampMicros: Self.nowMicros(), frameSeq: frameSeq, gpuFrameUs: gpuFrameUs, droppedFrames: droppedOutOfOrderFrames, rttUs: lastRttUs, message: message)])
    }
    func sendDebugEvents(_ events: [PreviewClientDebugEvent]) {
        guard isConnected, !events.isEmpty else { return }
        sendJsonObject(["kind": "debug_events", "events": events.map { $0.toJson() }])
    }
    func sendPing() {
        guard isConnected else { return }
        pingNonce &+= 1; pendingPingSentAtUs[pingNonce] = Self.nowMicros(); sendJsonObject(["kind": "ping", "nonce": pingNonce])
    }
    func cachedAsset(forCacheKey key: String) -> [String: Any]? { assetCache[key] }

    private func sendHello(token: String) {
        DispatchQueue.main.async { [weak self] in
            guard let self, let m = self.captureCurrentViewport() else { return }
            #if IRONSIDE_PREVIEW_CLIENT
            let supportsRemoteScene = true
            #else
            let supportsRemoteScene = false
            #endif
            self.sendJsonObject([
                "kind": "hello",
                "protocol_version": Int(Self.protocolVersion),
                "supported_encodings": ["json"],
                "token": token,
                "viewport": m.toJson(),
                "supports_remote_scene": supportsRemoteScene,
                "capabilities": [
                    "remote_scene_renderer": supportsRemoteScene,
                    "experimental_opt_in": false,
                ],
            ])
        }
    }

    private func sendJsonObject(_ dict: [String: Any]) {
        guard let conn = connection, let payload = try? JSONSerialization.data(withJSONObject: dict), payload.count <= Self.maxPayloadBytes else { return }
        var frame = Data(capacity: 8 + payload.count)
        frame.append(contentsOf: Self.magic); frame.append(Self.protocolVersion); frame.append(Self.encodingJson)
        var lenBE = UInt32(payload.count).bigEndian
        withUnsafeBytes(of: &lenBE) { frame.append(contentsOf: $0) }
        frame.append(payload)
        conn.send(content: frame, completion: .contentProcessed { _ in })
    }

    private func receiveNextFrameHeader(on conn: NWConnection) {
        conn.receive(minimumIncompleteLength: 8, maximumLength: 8) { [weak self] data, _, isComplete, error in
            guard let self, self.connection === conn else { return }
            if let error { DispatchQueue.main.async { if self.connection === conn { self.handleDisconnect(reason: error.localizedDescription) } }; return }
            guard let h = data, h.count == 8 else {
                if isComplete { DispatchQueue.main.async { if self.connection === conn { self.handleDisconnect(reason: "连接已关闭") } } }; return
            }
            guard h[0] == Self.magic[0], h[1] == Self.magic[1], h[2] == Self.protocolVersion, h[3] == Self.encodingJson else {
                DispatchQueue.main.async { if self.connection === conn { self.handleDisconnect(reason: "协议帧头不匹配") } }; return
            }
            let len = Int(UInt32(h[4]) << 24 | UInt32(h[5]) << 16 | UInt32(h[6]) << 8 | UInt32(h[7]))
            guard len > 0, len <= Self.maxPayloadBytes else { DispatchQueue.main.async { if self.connection === conn { self.handleDisconnect(reason: "帧长度越界") } }; return }
            conn.receive(minimumIncompleteLength: len, maximumLength: len) { [weak self] payload, _, _, err in
                guard let self, self.connection === conn else { return }
                if let err { DispatchQueue.main.async { if self.connection === conn { self.handleDisconnect(reason: err.localizedDescription) } }; return }
                var terminalError = false
                if let p = payload, let obj = try? JSONSerialization.jsonObject(with: p) as? [String: Any] {
                    terminalError = (obj["kind"] as? String) == "error"
                    DispatchQueue.main.async {
                        guard self.connection === conn else { return }
                        self.handleHostMessage(obj)
                    }
                }
                if !terminalError && self.connection === conn {
                    self.receiveNextFrameHeader(on: conn)
                }
            }
        }
    }

    private func handleHostMessage(_ msg: [String: Any]) {
        guard let kind = msg["kind"] as? String else { return }
        switch kind {
        case "hello_ack":
            sessionId = (msg["session_id"] as? NSNumber)?.uint64Value; isConnected = true
            launcherButton?.backgroundColor = UIColor.systemGreen.withAlphaComponent(0.75)
            hideBanner(); onConnectionStateChanged?(true, nil)
        case "frame":
            guard let seq = (msg["frame_seq"] as? NSNumber)?.uint64Value, let scene = msg["scene"] as? [String: Any] else { return }
            if seq <= lastAppliedFrameSeq { droppedOutOfOrderFrames &+= 1; return }
            let rev = (msg["kernel_revision"] as? NSNumber)?.uint64Value ?? 0
            let controls = msg["native_controls"] as? [[String: Any]] ?? [], assets = msg["required_assets"] as? [[String: Any]] ?? []
            requestMissingAssets(assets)
            let wasEmpty = (pendingFrameSlot == nil)
            let rawVecRefs = (msg["vector_refs"] as? [[Any]]) ?? []
            let vecRefs: [[UInt64]] = rawVecRefs.compactMap { pair in
                guard pair.count == 2,
                      let idx = (pair[0] as? NSNumber)?.uint64Value,
                      let hash = (pair[1] as? NSNumber)?.uint64Value else { return nil }
                return [idx, hash]
            }
            pendingFrameSlot = PreviewCoalescedFrame(frameSeq: seq, kernelRevision: rev, sceneJson: scene, nativeControls: controls, requiredAssets: assets, vectorRefs: vecRefs)
            if wasEmpty { DispatchQueue.main.async { [weak self] in self?.drainPendingFrame() } }
        case "rebuilding": showBanner("Rebuilding... \((msg["reason"] as? String) ?? "")", autoHide: false)
        case "asset_data":
            if let keyObj = msg["key"] as? [String: Any], let payload = msg["payload"] as? [String: Any], let k = Self.assetCacheKey(from: keyObj) {
                inflightAssets.remove(k); storeAsset(key: k, payload: payload)
                onAssetReceived?(keyObj, payload)
            }
        case "error": disconnect(reason: "Preview Error (\(msg["code"] as? String ?? "unknown")): \(msg["message"] as? String ?? "")")
        case "pong":
            if let n = (msg["nonce"] as? NSNumber)?.uint64Value, let sent = pendingPingSentAtUs.removeValue(forKey: n) { lastRttUs = Self.nowMicros() &- sent }
        default: break
        }
    }

    private func drainPendingFrame() {
        guard let frame = pendingFrameSlot else { return }
        pendingFrameSlot = nil
        guard frame.frameSeq > lastAppliedFrameSeq else { droppedOutOfOrderFrames &+= 1; return }
        lastAppliedFrameSeq = frame.frameSeq; hideBanner(); onFrameReady?(frame)
    }
    private func requestMissingAssets(_ assets: [[String: Any]]) {
        for keyObj in assets {
            guard let k = Self.assetCacheKey(from: keyObj), assetCache[k] == nil, !inflightAssets.contains(k) else { continue }
            inflightAssets.insert(k); sendJsonObject(["kind": "request_asset", "key": keyObj])
        }
    }
    private func storeAsset(key: String, payload: [String: Any]) {
        if assetCache[key] == nil {
            assetCacheOrder.append(key)
            if assetCacheOrder.count > Self.maxCachedAssets, let oldest = assetCacheOrder.first { assetCacheOrder.removeFirst(); assetCache.removeValue(forKey: oldest) }
        }
        assetCache[key] = payload
    }
    private static func assetCacheKey(from obj: [String: Any]) -> String? {
        guard let kind = obj["asset_kind"] as? String, let hash = (obj["content_hash"] as? NSNumber)?.uint64Value else { return nil }
        return (obj["id"] as? NSNumber).map { "\(kind):\($0.uint64Value):\(hash)" } ?? "\(kind):\(hash)"
    }
    private func handleDisconnect(reason: String?) {
        connection?.stateUpdateHandler = nil; connection?.cancel(); connection = nil
        isConnected = false; sessionId = nil; launcherButton?.backgroundColor = UIColor.black.withAlphaComponent(0.55)
        if let reason, !reason.isEmpty { showBanner(reason, autoHide: true) }
        onConnectionStateChanged?(false, reason)
    }
    private func captureCurrentViewport() -> PreviewViewportMetrics? {
        guard let vc = hostViewController, vc.isViewLoaded else { return nil }
        return PreviewViewportMetrics.capture(from: vc.view, traitCollection: vc.traitCollection)
    }

    private func showBanner(_ text: String, autoHide: Bool) {
        guard let container = hostViewController?.view else { return }
        let capsule: UILabel = rebuildingCapsule ?? {
            let lbl = UILabel()
            lbl.font = .systemFont(ofSize: 12, weight: .semibold); lbl.textColor = .white; lbl.backgroundColor = UIColor.black.withAlphaComponent(0.78)
            lbl.textAlignment = .center; lbl.layer.cornerRadius = 14; lbl.layer.masksToBounds = true; lbl.translatesAutoresizingMaskIntoConstraints = false
            container.addSubview(lbl)
            NSLayoutConstraint.activate([
                lbl.topAnchor.constraint(equalTo: container.safeAreaLayoutGuide.topAnchor, constant: 6), lbl.centerXAnchor.constraint(equalTo: container.centerXAnchor),
                lbl.heightAnchor.constraint(equalToConstant: 28), lbl.widthAnchor.constraint(lessThanOrEqualTo: container.widthAnchor, multiplier: 0.72),
            ])
            rebuildingCapsule = lbl; return lbl
        }()
        capsule.text = "  \(text.trimmingCharacters(in: .whitespaces))  "; capsule.isHidden = false; container.bringSubviewToFront(capsule)
        if autoHide { DispatchQueue.main.asyncAfter(deadline: .now() + 3.0) { [weak capsule] in capsule?.isHidden = true } }
    }

    private func hideBanner() { rebuildingCapsule?.isHidden = true }
    private static func nowMicros() -> UInt64 { UInt64(Date().timeIntervalSince1970 * 1_000_000.0) }
}

/// Lightweight AVFoundation QR scanner modal with manual URI fallback (Debug-only).
final class IronsideQRScannerViewController: UIViewController, AVCaptureMetadataOutputObjectsDelegate {
    private let onUriScanned: (String) -> Void, onRequestManualInput: () -> Void
    private let session = AVCaptureSession(); private var previewLayer: AVCaptureVideoPreviewLayer?, didEmit = false

    init(onUriScanned: @escaping (String) -> Void, onRequestManualInput: @escaping () -> Void) {
        self.onUriScanned = onUriScanned; self.onRequestManualInput = onRequestManualInput; super.init(nibName: nil, bundle: nil)
    }
    @available(*, unavailable) required init?(coder: NSCoder) { fatalError("init(coder:) is not supported") }
    override func viewDidLoad() { super.viewDidLoad(); view.backgroundColor = .black; setupCameraIfAvailable(); installControls() }
    override func viewDidLayoutSubviews() { super.viewDidLayoutSubviews(); previewLayer?.frame = view.bounds }
    override func viewWillDisappear(_ animated: Bool) { super.viewWillDisappear(animated); if session.isRunning { session.stopRunning() } }

    private func setupCameraIfAvailable() {
        guard let device = AVCaptureDevice.default(for: .video), let input = try? AVCaptureDeviceInput(device: device), session.canAddInput(input) else { return }
        session.addInput(input); let output = AVCaptureMetadataOutput()
        guard session.canAddOutput(output) else { return }
        session.addOutput(output); output.setMetadataObjectsDelegate(self, queue: .main); output.metadataObjectTypes = [.qr]
        let layer = AVCaptureVideoPreviewLayer(session: session); layer.videoGravity = .resizeAspectFill; layer.frame = view.bounds
        view.layer.addSublayer(layer); previewLayer = layer
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in self?.session.startRunning() }
    }

    private func installControls() {
        let cancel = UIButton(type: .system); cancel.setTitle("取消", for: .normal); cancel.tintColor = .white; cancel.translatesAutoresizingMaskIntoConstraints = false
        cancel.addAction(UIAction { [weak self] _ in self?.dismiss(animated: true) }, for: .touchUpInside)
        let manual = UIButton(type: .system); manual.setTitle("手动输入 URI", for: .normal); manual.tintColor = .systemYellow; manual.translatesAutoresizingMaskIntoConstraints = false
        manual.addAction(UIAction { [weak self] _ in guard let self else { return }; self.dismiss(animated: true) { self.onRequestManualInput() } }, for: .touchUpInside)
        view.addSubview(cancel); view.addSubview(manual)
        NSLayoutConstraint.activate([
            cancel.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor, constant: 12), cancel.leadingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.leadingAnchor, constant: 16),
            manual.bottomAnchor.constraint(equalTo: view.safeAreaLayoutGuide.bottomAnchor, constant: -24), manual.centerXAnchor.constraint(equalTo: view.centerXAnchor),
        ])
    }

    func metadataOutput(_ output: AVCaptureMetadataOutput, didOutput metadataObjects: [AVMetadataObject], from connection: AVCaptureConnection) {
        guard !didEmit, let obj = metadataObjects.first as? AVMetadataMachineReadableCodeObject, let v = obj.stringValue, v.hasPrefix("ironside-dev://") else { return }
        didEmit = true; session.stopRunning(); dismiss(animated: true) { [onUriScanned] in onUriScanned(v) }
    }
}
#endif
