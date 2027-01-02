import Foundation
import UIKit
#if canImport(CIronsideBridge)
import CIronsideBridge
#endif

// All Layer B A11y DTO types (`A11yRectDto`, `A11yStateDto`, `A11yNodeDto`, `A11ySnapshotDto`,
// `A11yActionPayloadDto`, `A11yActionRequestDto`, including `A11yRectDto.cgRect`) are generated
// from the single Rust source of truth in `Generated/IronsideControlPlane.swift` via
// `cargo run -p ironside-xtask -- bindgen`.

// MARK: - Live UIAccessibilityElement Wrapper

final class IronsideAccessibilityElement: UIAccessibilityElement {
    private(set) var node: A11yNodeDto
    private weak var hostView: UIView?
    private weak var bridge: IronsideAccessibilityBridge?

    init(
        accessibilityContainer container: UIView,
        node: A11yNodeDto,
        bridge: IronsideAccessibilityBridge
    ) {
        self.node = node
        self.hostView = container
        self.bridge = bridge
        super.init(accessibilityContainer: container)
        applyNodeProperties(node)
    }

    /// Updates mutable accessibility attributes in-place only when the node actually changed,
    /// preserving object identity so VoiceOver / automation focus never drifts on unrelated edits.
    func update(node next: A11yNodeDto) {
        guard self.node != next else { return }
        self.node = next
        applyNodeProperties(next)
    }

    private func applyNodeProperties(_ node: A11yNodeDto) {
        self.isAccessibilityElement = true
        self.accessibilityIdentifier = node.semanticKey ?? String(node.id)
        self.accessibilityLabel = node.label ?? node.description
        if let value = node.value {
            self.accessibilityValue = value
        } else if let checked = node.state.checked {
            self.accessibilityValue = checked ? "1" : "0"
        } else {
            self.accessibilityValue = nil
        }
        if node.label != nil, let desc = node.description, desc != node.label {
            self.accessibilityHint = desc
        } else {
            self.accessibilityHint = nil
        }
        self.accessibilityTraits = Self.mapTraits(for: node)
        self.accessibilityViewIsModal = node.state.modal ?? false
    }

    override var accessibilityFrame: CGRect {
        get {
            guard let hostView else { return node.bounds.cgRect }
            return UIAccessibility.convertToScreenCoordinates(node.bounds.cgRect, in: hostView)
        }
        set {
            super.accessibilityFrame = newValue
        }
    }

    override func accessibilityActivate() -> Bool {
        guard let bridge else { return false }
        return bridge.dispatchAction(for: node, action: "click", payload: nil)
    }

    override func accessibilityElementDidBecomeFocused() {
        super.accessibilityElementDidBecomeFocused()
        _ = bridge?.dispatchAction(for: node, action: "focus", payload: nil)
    }

    override func accessibilityElementDidLoseFocus() {
        super.accessibilityElementDidLoseFocus()
        _ = bridge?.dispatchAction(for: node, action: "blur", payload: nil)
    }

    override func accessibilityIncrement() {
        _ = bridge?.dispatchAction(for: node, action: "increment", payload: nil)
    }

    override func accessibilityDecrement() {
        _ = bridge?.dispatchAction(for: node, action: "decrement", payload: nil)
    }

    private static func mapTraits(for node: A11yNodeDto) -> UIAccessibilityTraits {
        var traits: UIAccessibilityTraits = []
        switch node.role.lowercased() {
        case "button", "menu_item", "disclosure", "tab", "radio":
            traits.insert(.button)
        case "check_box", "checkbox", "switch":
            traits.insert(.button)
            if node.state.checked == true {
                traits.insert(.selected)
            }
        case "link":
            traits.insert(.link)
        case "heading":
            traits.insert(.header)
        case "text_input", "text_field", "combobox":
            traits.insert(.allowsDirectInteraction)
        case "image", "graphics_object", "canvas":
            traits.insert(.image)
        case "text", "label", "paragraph", "code", "blockquote":
            traits.insert(.staticText)
        case "slider", "spin_button":
            traits.insert(.adjustable)
        case "progress_bar", "meter", "status", "spinner":
            traits.insert(.updatesFrequently)
        case "dialog", "alert_dialog", "alert":
            traits.insert(.summaryElement)
        default:
            if node.supportedActions.contains("click") {
                traits.insert(.button)
            }
        }

        if node.state.selected == true {
            traits.insert(.selected)
        }
        if node.state.disabled == true {
            traits.insert(.notEnabled)
        }
        return traits
    }
}

// MARK: - Accessibility Tree Bridge

/// Exposes stable `SemanticKey`-addressed `IronsideAccessibilityElement` instances for both
/// VoiceOver and UI automation (XCUITest / Appium, even when VoiceOver is disabled), reusing
/// existing element instances across incremental updates to prevent screen-reader focus drift
/// (ADR-0040 / ADR-0050 / ADR-0054).
final class IronsideAccessibilityBridge {
    private weak var hostView: UIView?
    private var appHandle: OpaquePointer?
    private var lastRevision: UInt64?
    private var rootId: UInt64?
    private var focusId: UInt64?
    private var nodesById: [UInt64: A11yNodeDto] = [:]
    private var elementsById: [UInt64: IronsideAccessibilityElement] = [:]
    private var elementsBySemanticKey: [String: IronsideAccessibilityElement] = [:]
    private var orderedElementIds: [UInt64] = []
    private let decoder = JSONDecoder()
    private let encoder = JSONEncoder()

    var onDidDispatchAction: (() -> Void)?

    init(hostView: UIView) {
        self.hostView = hostView
        hostView.isAccessibilityElement = false
        NotificationCenter.default.addObserver(
            self,
            selector: #selector(handleVoiceOverStatusDidChange),
            name: UIAccessibility.voiceOverStatusDidChangeNotification,
            object: nil
        )
    }

    deinit {
        NotificationCenter.default.removeObserver(self)
    }

    @objc private func handleVoiceOverStatusDidChange() {
        refresh(handle: appHandle)
        onDidDispatchAction?()
    }

    func attach(handle: OpaquePointer?) {
        self.appHandle = handle
        self.lastRevision = nil
        self.rootId = nil
        self.focusId = nil
        self.nodesById.removeAll()
        self.elementsById.removeAll()
        self.elementsBySemanticKey.removeAll()
        self.orderedElementIds.removeAll()
        if let handle {
            _ = ironside_app_set_screen_reader_active(handle, UIAccessibility.isVoiceOverRunning ? 1 : 0)
        }
    }

    /// Looks up a live element by its stable `SemanticKey` (`accessibilityIdentifier`).
    func element(forSemanticKey key: String) -> IronsideAccessibilityElement? {
        elementsBySemanticKey[key]
    }

    /// Returns the ordered accessibility elements currently exposed on the host view.
    func currentElements() -> [IronsideAccessibilityElement] {
        orderedElementIds.compactMap { elementsById[$0] }
    }

    func refresh(handle: OpaquePointer?) {
        self.appHandle = handle
        guard let handle, let hostView else { return }
        let voiceOverRunning = UIAccessibility.isVoiceOverRunning
        _ = ironside_app_set_screen_reader_active(handle, voiceOverRunning ? 1 : 0)

        // When VoiceOver is running, prefer minimal incremental A11yTreeUpdateDto patches so
        // live-region announcements and focus deltas stream cleanly.
        if voiceOverRunning, let rawPatch = ironside_app_export_a11y_update_json(handle) {
            defer { ironside_string_free(rawPatch) }
            let jsonStr = String(cString: rawPatch)
            if let data = jsonStr.data(using: .utf8),
               let update = try? decoder.decode(A11yTreeUpdateDto.self, from: data)
            {
                applyIncrementalUpdate(update, in: hostView, voiceOverRunning: true)
                return
            }
        }
        if voiceOverRunning && !nodesById.isEmpty {
            return
        }

        // Even when VoiceOver is disabled, keep the SemanticKey-indexed accessibility elements
        // synchronized via incremental in-place reuse so XCUITest / Appium can query & activate.
        guard let rawJson = ironside_app_export_a11y_snapshot_json(handle) else { return }
        defer { ironside_string_free(rawJson) }

        let jsonStr = String(cString: rawJson)
        guard let data = jsonStr.data(using: .utf8),
              let snapshot = try? decoder.decode(A11ySnapshotDto.self, from: data)
        else { return }

        applyFullSnapshot(snapshot, in: hostView, voiceOverRunning: voiceOverRunning)
    }

    func applyFullSnapshot(
        _ snapshot: A11ySnapshotDto,
        in hostView: UIView,
        voiceOverRunning: Bool
    ) {
        var nextById: [UInt64: A11yNodeDto] = [:]
        nextById.reserveCapacity(snapshot.nodes.count)
        for node in snapshot.nodes {
            nextById[node.id] = node
        }
        let focusChanged = (focusId != snapshot.focusId)
        let unchanged = (rootId == snapshot.rootId)
            && !focusChanged
            && nextById == nodesById
            && hostView.accessibilityElements != nil
        if unchanged {
            lastRevision = snapshot.revision
            return
        }
        nodesById = nextById
        rootId = snapshot.rootId
        focusId = snapshot.focusId
        reconcileElements(
            revision: snapshot.revision,
            focusChanged: focusChanged,
            in: hostView,
            voiceOverRunning: voiceOverRunning
        )
    }

    func applyIncrementalUpdate(
        _ update: A11yTreeUpdateDto,
        in hostView: UIView,
        voiceOverRunning: Bool
    ) {
        if update.isFullTree {
            nodesById.removeAll(keepingCapacity: true)
        }
        for removed in update.removedNodes {
            nodesById.removeValue(forKey: removed)
        }
        for updated in update.updatedNodes {
            nodesById[updated.id] = updated
        }
        let focusChanged = update.focusChanged || (focusId != update.focusId)
        rootId = update.rootId
        focusId = update.focusId
        reconcileElements(
            revision: update.revision,
            focusChanged: focusChanged,
            in: hostView,
            voiceOverRunning: voiceOverRunning
        )
        if voiceOverRunning {
            for ann in update.liveAnnouncements where !ann.message.isEmpty {
                UIAccessibility.post(notification: .announcement, argument: ann.message)
            }
        }
    }

    private func reconcileElements(
        revision: UInt64,
        focusChanged: Bool,
        in hostView: UIView,
        voiceOverRunning: Bool
    ) {
        let orderedNodes = collectAccessibleNodes(from: nodesById, rootId: rootId)
        var nextElementsById: [UInt64: IronsideAccessibilityElement] = [:]
        var nextElementsByKey: [String: IronsideAccessibilityElement] = [:]
        nextElementsById.reserveCapacity(orderedNodes.count)
        nextElementsByKey.reserveCapacity(orderedNodes.count)

        var ordered: [IronsideAccessibilityElement] = []
        ordered.reserveCapacity(orderedNodes.count)
        var nextIds: [UInt64] = []
        nextIds.reserveCapacity(orderedNodes.count)

        for node in orderedNodes {
            let element: IronsideAccessibilityElement
            if let existingById = elementsById[node.id] {
                existingById.update(node: node)
                element = existingById
            } else if let key = node.semanticKey, let existingByKey = elementsBySemanticKey[key] {
                existingByKey.update(node: node)
                element = existingByKey
            } else {
                element = IronsideAccessibilityElement(
                    accessibilityContainer: hostView,
                    node: node,
                    bridge: self
                )
            }
            nextElementsById[node.id] = element
            if let key = node.semanticKey {
                nextElementsByKey[key] = element
            }
            ordered.append(element)
            nextIds.append(node.id)
        }

        let structureChanged = (nextIds != orderedElementIds) || (hostView.accessibilityElements == nil)
        elementsById = nextElementsById
        elementsBySemanticKey = nextElementsByKey
        orderedElementIds = nextIds

        if structureChanged {
            hostView.accessibilityElements = ordered
        }

        let revisionChanged = (lastRevision != revision)
        lastRevision = revision
        if voiceOverRunning && revisionChanged && (structureChanged || focusChanged) {
            let focusedElement = focusId.flatMap { elementsById[$0] }
            UIAccessibility.post(notification: .layoutChanged, argument: focusedElement)
        }
    }

    @discardableResult
    func dispatchAction(
        for node: A11yNodeDto,
        action: String,
        payload: A11yActionPayloadDto?
    ) -> Bool {
        guard let handle = appHandle else { return false }
        let request = A11yActionRequestDto(
            targetId: node.semanticKey == nil ? node.id : nil,
            targetKey: node.semanticKey,
            action: action,
            payload: payload
        )
        guard let jsonData = try? encoder.encode(request), !jsonData.isEmpty else {
            return false
        }
        let rc: Int32 = jsonData.withUnsafeBytes { rawBuf in
            guard let ptr = rawBuf.bindMemory(to: UInt8.self).baseAddress else { return -1 }
            return ironside_app_dispatch_a11y_action_json(handle, ptr, rawBuf.count)
        }
        if rc == 0 {
            onDidDispatchAction?()
            return true
        }
        return false
    }

    private func collectAccessibleNodes(
        from byId: [UInt64: A11yNodeDto],
        rootId: UInt64?
    ) -> [A11yNodeDto] {
        var ordered: [A11yNodeDto] = []
        var visited = Set<UInt64>()

        func visit(_ id: UInt64) {
            guard visited.insert(id).inserted, let node = byId[id] else { return }
            if shouldExposeElement(node) {
                ordered.append(node)
            }
            for childId in node.children {
                visit(childId)
            }
        }

        if let rootId {
            visit(rootId)
        }
        for id in byId.keys.sorted() where !visited.contains(id) {
            if let node = byId[id], shouldExposeElement(node) {
                ordered.append(node)
            }
        }
        return ordered
    }

    private func shouldExposeElement(_ node: A11yNodeDto) -> Bool {
        let role = node.role.lowercased()
        if role == "none" {
            return false
        }
        let hasContent = !(node.label?.isEmpty ?? true)
            || !(node.value?.isEmpty ?? true)
            || !(node.description?.isEmpty ?? true)
        let hasActions = !node.supportedActions.isEmpty
        let hasChildren = !node.children.isEmpty

        let containerRoles: Set<String> = [
            "window", "region", "group", "list", "form", "main", "navigation",
            "banner", "content_info", "complementary", "article", "table",
            "grid", "row", "tab_list", "menu", "radio_group", "tree",
        ]
        if containerRoles.contains(role) && hasChildren && !hasActions && !hasContent {
            return false
        }
        return hasContent || hasActions || !hasChildren
    }
}
