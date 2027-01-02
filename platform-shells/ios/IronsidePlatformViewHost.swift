import Foundation
import UIKit
#if canImport(CIronsideBridge)
import CIronsideBridge
#endif

final class HostedControlEntry {
    let kindTag: String
    let mountInstanceId: UInt64
    let view: UIView
    var lastAppliedSyncRevision: UInt64 = 0
    var lastEmittedEventSequence: UInt64 = 0
    var minVal: Double = 0
    var maxVal: Double = 100
    var stepVal: Double = 1
    var precision: UInt8 = 0

    init(kindTag: String, mountInstanceId: UInt64, view: UIView) {
        self.kindTag = kindTag
        self.mountInstanceId = mountInstanceId
        self.view = view
    }
}

/// Manages real UIKit native views for `.native()` widgets (Native View Island, ADR-0041):
/// `UITextField`, numeric `UITextField`, `UITextView`, `UIDatePicker`, `UIButton+UIMenu`, and
/// `UISwitch`, with layout/clip/theme sync, dual-check (`mount_instance_id` + monotonic
/// `event_sequence`/`sync_revision`) write-back guard (ADR-0050 / ADR-0054), and overlay hiding.
final class IronsidePlatformViewHost: NSObject {
    private weak var hostView: UIView?
    private var appHandle: OpaquePointer?
    private let onDidDispatchEvent: () -> Void
    let onNativeFocusChanged: (Bool) -> Void
    /// Optional interceptor for Debug Live Preview: returns `true` when forwarded remotely.
    var onOutboundControlEvent: (([String: Any]) -> Bool)?

    var entries: [UInt64: HostedControlEntry] = [:]
    var viewToId: [ObjectIdentifier: UInt64] = [:]
    private var retiredMountInstances: [UInt64: UInt64] = [:]
    private var localMountCounter: UInt64 = 0
    var focusedControlId: UInt64?
    private let decoder = JSONDecoder()
    var hasFocusedNativeControl: Bool { focusedControlId != nil }
    var hasVisibleControls: Bool { entries.values.contains { !$0.view.isHidden } }

    init(
        hostView: UIView,
        onDidDispatchEvent: @escaping () -> Void,
        onNativeFocusChanged: @escaping (Bool) -> Void
    ) {
        self.hostView = hostView
        self.onDidDispatchEvent = onDidDispatchEvent
        self.onNativeFocusChanged = onNativeFocusChanged
        super.init()
    }

    func attach(handle: OpaquePointer?) {
        appHandle = handle
        retiredMountInstances.removeAll()
    }

    func resignAllResponders() {
        guard let focusedId = focusedControlId, let entry = entries[focusedId] else { return }
        if entry.view.isFirstResponder { entry.view.resignFirstResponder() }
        focusedControlId = nil
        onNativeFocusChanged(false)
    }

    func destroyAll() {
        for id in Array(entries.keys) { removeControl(id: id) }
        focusedControlId = nil
    }

    func syncFromEngine() {
        guard let handle = appHandle,
              let json = IronsideControlPlane.exportNativeControlsJson(handle),
              let data = json.data(using: .utf8),
              let snapshots = try? decoder.decode([NativeControlSnapshotDto].self, from: data)
        else { return }

        var liveIds = Set<UInt64>()
        for snap in snapshots {
            liveIds.insert(snap.id)
            reconcile(snapshot: snap)
        }
        for existingId in Array(entries.keys) where !liveIds.contains(existingId) {
            removeControl(id: existingId)
        }
    }

    #if DEBUG
    func syncFromRemoteControls(_ remoteControls: [[String: Any]], syncGuard: PreviewNativeControlSyncGuard) {
        guard let data = try? JSONSerialization.data(withJSONObject: remoteControls),
              let snapshots = try? decoder.decode([NativeControlSnapshotDto].self, from: data)
        else { return }
        var liveIds = Set<UInt64>()
        for snap in snapshots {
            liveIds.insert(snap.id)
            if syncGuard.shouldApply(
                widgetId: snap.id,
                mountInstanceId: snap.mountInstanceId,
                syncRevision: snap.descriptor.syncRevision
            ) {
                reconcile(snapshot: snap)
            }
        }
        for existingId in Array(entries.keys) where !liveIds.contains(existingId) {
            removeControl(id: existingId)
        }
    }
    #endif

    private func allocLocalMountId(floor: UInt64) -> UInt64 {
        localMountCounter = max(localMountCounter, floor) &+ 1
        if localMountCounter == 0 { localMountCounter = 1 }
        return localMountCounter
    }

    private func reconcile(snapshot: NativeControlSnapshotDto) {
        guard let container = hostView else { return }
        let kindTag = snapshot.descriptor.kind.kind
        let incomingMount = snapshot.mountInstanceId

        if let existing = entries[snapshot.id] {
            if incomingMount > 0 && incomingMount < existing.mountInstanceId {
                // Drop stale snapshot targeting a retired mount instance.
                return
            }
            if existing.kindTag != kindTag || (incomingMount > 0 && incomingMount > existing.mountInstanceId) {
                removeControl(id: snapshot.id)
            }
        } else if incomingMount > 0, let retired = retiredMountInstances[snapshot.id], incomingMount <= retired {
            // Drop late snapshot for a control instance that was already unmounted.
            return
        }

        let entry: HostedControlEntry
        if let existing = entries[snapshot.id] {
            if snapshot.descriptor.syncRevision > 0
                && snapshot.descriptor.syncRevision < existing.lastAppliedSyncRevision
            {
                return
            }
            entry = existing
        } else {
            let resolvedMountId: UInt64
            if incomingMount > 0 {
                localMountCounter = max(localMountCounter, incomingMount)
                resolvedMountId = incomingMount
            } else {
                resolvedMountId = allocLocalMountId(floor: retiredMountInstances[snapshot.id] ?? 0)
            }
            let created = makeControl(id: snapshot.id, kind: snapshot.descriptor.kind)
            container.addSubview(created)
            entry = HostedControlEntry(
                kindTag: kindTag,
                mountInstanceId: resolvedMountId,
                view: created
            )
            entries[snapshot.id] = entry
            viewToId[ObjectIdentifier(created)] = snapshot.id
        }
        entry.lastAppliedSyncRevision = max(entry.lastAppliedSyncRevision, snapshot.descriptor.syncRevision)

        let rect = CGRect(
            x: CGFloat(snapshot.x),
            y: CGFloat(snapshot.y),
            width: max(1, CGFloat(snapshot.width)),
            height: max(1, CGFloat(snapshot.height))
        )
        if entry.view.frame != rect {
            entry.view.frame = rect
        }

        if !snapshot.visible && entry.view.isFirstResponder {
            entry.view.resignFirstResponder()
        }
        entry.view.isHidden = !snapshot.visible
        applyClipMask(entry: entry, rect: rect, snapshot: snapshot)
        entry.view.overrideUserInterfaceStyle = snapshot.descriptor.isDark ? .dark : .light
        if let accent = snapshot.descriptor.accentColor?.uiColor {
            entry.view.tintColor = accent
        }

        applyDescriptor(entry: entry, id: snapshot.id, descriptor: snapshot.descriptor)
    }

    private func applyClipMask(entry: HostedControlEntry, rect: CGRect, snapshot: NativeControlSnapshotDto) {
        guard let cx = snapshot.clipX, let cy = snapshot.clipY,
              let cw = snapshot.clipWidth, let ch = snapshot.clipHeight
        else {
            entry.view.layer.mask = nil
            return
        }
        let clipRect = CGRect(x: CGFloat(cx), y: CGFloat(cy), width: max(0, CGFloat(cw)), height: max(0, CGFloat(ch)))
        let visibleRect = rect.intersection(clipRect)
        if visibleRect.isNull || visibleRect.width < 1 || visibleRect.height < 1 {
            entry.view.isHidden = true
            entry.view.layer.mask = nil
        } else if visibleRect != rect {
            let local = CGRect(
                x: visibleRect.origin.x - rect.origin.x,
                y: visibleRect.origin.y - rect.origin.y,
                width: visibleRect.width,
                height: visibleRect.height
            )
            let mask = (entry.view.layer.mask as? CAShapeLayer) ?? CAShapeLayer()
            mask.path = UIBezierPath(rect: local).cgPath
            entry.view.layer.mask = mask
        } else {
            entry.view.layer.mask = nil
        }
    }

    private func makeControl(id: UInt64, kind: NativeControlKindDto) -> UIView {
        switch kind.kind {
        case "text_input", "number_input":
            let tf = UITextField(frame: .zero)
            tf.borderStyle = .none
            tf.backgroundColor = UIColor.white.withAlphaComponent(0.92)
            tf.layer.cornerRadius = 14
            tf.layer.masksToBounds = true
            tf.font = .systemFont(ofSize: 15, weight: .medium)
            tf.leftView = UIView(frame: CGRect(x: 0, y: 0, width: 12, height: 1))
            tf.leftViewMode = .always
            tf.clearButtonMode = .whileEditing
            tf.delegate = self
            tf.addTarget(self, action: #selector(handleTextFieldChanged(_:)), for: .editingChanged)
            return tf
        case "text_area":
            let tv = UITextView(frame: .zero)
            tv.font = .systemFont(ofSize: 15)
            tv.layer.borderWidth = 1
            tv.layer.borderColor = UIColor.separator.cgColor
            tv.delegate = self
            return tv
        case "date_picker":
            let dp = UIDatePicker(frame: .zero)
            dp.preferredDatePickerStyle = .compact
            dp.backgroundColor = .clear
            dp.contentHorizontalAlignment = .trailing
            dp.addTarget(self, action: #selector(handleDatePickerChanged(_:)), for: .valueChanged)
            return dp
        case "select":
            let btn = UIButton(type: .system)
            btn.configuration = .tinted()
            btn.showsMenuAsPrimaryAction = true
            btn.changesSelectionAsPrimaryAction = true
            return btn
        case "switch":
            let sw = UISwitch(frame: .zero)
            sw.addTarget(self, action: #selector(handleSwitchChanged(_:)), for: .valueChanged)
            return sw
        default:
            return UIView(frame: .zero)
        }
    }

    private func applyDescriptor(
        entry: HostedControlEntry,
        id: UInt64,
        descriptor: NativeControlDescriptorDto
    ) {
        let k = descriptor.kind
        let disabled = k.disabled ?? false
        let hasUnackedLocalEdit = entry.lastEmittedEventSequence > 0 && (
            descriptor.eventSequence < entry.lastEmittedEventSequence
                || (descriptor.eventSequence == 0 && descriptor.syncRevision <= entry.lastEmittedEventSequence)
        )
        let skipTextEcho = entry.view.isFirstResponder && hasUnackedLocalEdit
        let skipDiscreteEcho = hasUnackedLocalEdit

        if let tf = entry.view as? UITextField {
            tf.isEnabled = !disabled
            tf.layer.cornerRadius = max(12, CGFloat(descriptor.cornerRadius))
            tf.backgroundColor = descriptor.isDark
                ? UIColor(white: 0.16, alpha: 0.94)
                : UIColor.white.withAlphaComponent(0.94)
            tf.textColor = descriptor.isDark ? .white : UIColor(white: 0.08, alpha: 1.0)
            if k.kind == "number_input" {
                entry.minVal = k.min ?? 0
                entry.maxVal = k.max ?? 100
                entry.stepVal = k.step ?? 1
                entry.precision = k.precision ?? 0
                tf.keyboardType = entry.precision > 0 ? .decimalPad : .numberPad
                tf.isSecureTextEntry = false
                if !skipTextEcho, tf.markedTextRange == nil, let num = k.numValue {
                    let formatted = String(format: "%.\(entry.precision)f", num)
                    if tf.text != formatted { tf.text = formatted }
                }
            } else {
                tf.placeholder = k.placeholder ?? ""
                configureTextFieldKeyboard(tf, keyboard: k.keyboard, returnKey: k.returnKey)
                if !skipTextEcho, tf.markedTextRange == nil, let val = k.value, tf.text != val {
                    tf.text = val
                }
            }
        } else if let tv = entry.view as? UITextView {
            tv.isEditable = !disabled
            tv.layer.cornerRadius = CGFloat(descriptor.cornerRadius)
            if !skipTextEcho, tv.markedTextRange == nil, let val = k.value, tv.text != val {
                tv.text = val
            }
        } else if let dp = entry.view as? UIDatePicker {
            dp.isEnabled = !disabled
            dp.datePickerMode = k.mode == "time" ? .time : (k.mode == "date_time" ? .dateAndTime : .date)
            if !skipDiscreteEcho, let y = k.year, let m = k.month, let d = k.day {
                var comps = DateComponents()
                comps.year = Int(y)
                comps.month = Int(m)
                comps.day = Int(d)
                if let date = Calendar.current.date(from: comps), abs(dp.date.timeIntervalSince(date)) > 43_200 {
                    dp.setDate(date, animated: false)
                }
            }
        } else if let btn = entry.view as? UIButton {
            btn.isEnabled = !disabled
            let opts = k.options ?? []
            let selected = k.selectedValue ?? ""
            let mountId = entry.mountInstanceId
            let actions = opts.map { opt in
                UIAction(
                    title: opt.label,
                    state: opt.value == selected ? .on : .off
                ) { [weak self] _ in
                    self?.emitSelectionChanged(id: id, mountInstanceId: mountId, value: opt.value)
                }
            }
            btn.menu = UIMenu(children: actions)
            if !skipDiscreteEcho {
                let title = opts.first(where: { $0.value == selected })?.label ?? (k.placeholder ?? "Select")
                btn.setTitle(title, for: .normal)
            }
        } else if let sw = entry.view as? UISwitch {
            sw.isEnabled = !disabled
            sw.onTintColor = descriptor.isDark
                ? UIColor(red: 0.97, green: 0.84, blue: 0.39, alpha: 1.0)
                : UIColor(white: 0.08, alpha: 1.0)
            if !skipDiscreteEcho, let on = k.checked, sw.isOn != on {
                sw.setOn(on, animated: true)
            }
        }
    }

    private func configureTextFieldKeyboard(_ tf: UITextField, keyboard: String?, returnKey: String?) {
        switch keyboard {
        case "email": (tf.keyboardType, tf.isSecureTextEntry) = (.emailAddress, false)
        case "url": (tf.keyboardType, tf.isSecureTextEntry) = (.URL, false)
        case "number": (tf.keyboardType, tf.isSecureTextEntry) = (.numberPad, false)
        case "decimal": (tf.keyboardType, tf.isSecureTextEntry) = (.decimalPad, false)
        case "phone": (tf.keyboardType, tf.isSecureTextEntry) = (.phonePad, false)
        case "password": (tf.keyboardType, tf.isSecureTextEntry) = (.default, true)
        default: (tf.keyboardType, tf.isSecureTextEntry) = (.default, false)
        }
        switch returnKey {
        case "done": tf.returnKeyType = .done
        case "go": tf.returnKeyType = .go
        case "next": tf.returnKeyType = .next
        case "search": tf.returnKeyType = .search
        case "send": tf.returnKeyType = .send
        default: tf.returnKeyType = .default
        }
    }

    private func removeControl(id: UInt64) {
        guard let entry = entries.removeValue(forKey: id) else { return }
        retiredMountInstances[id] = max(retiredMountInstances[id] ?? 0, entry.mountInstanceId)
        viewToId.removeValue(forKey: ObjectIdentifier(entry.view))
        if entry.view.isFirstResponder {
            entry.view.resignFirstResponder()
        }
        if focusedControlId == id {
            focusedControlId = nil
            onNativeFocusChanged(false)
        }
        entry.view.removeFromSuperview()
    }

    // MARK: - Event Sequence & Dispatch

    func nextSequence(for entry: HostedControlEntry) -> UInt64 {
        entry.lastEmittedEventSequence &+= 1
        if entry.lastEmittedEventSequence == 0 { entry.lastEmittedEventSequence = 1 }
        return entry.lastEmittedEventSequence
    }

    func lastAppliedSyncRevision(for widgetId: UInt64) -> UInt64 {
        entries[widgetId]?.lastAppliedSyncRevision ?? 0
    }

    func dispatchEvent(_ payload: [String: Any]) {
        if onOutboundControlEvent?(payload) == true {
            onDidDispatchEvent()
            return
        }
        guard let handle = appHandle,
              let data = try? JSONSerialization.data(withJSONObject: payload),
              let json = String(data: data, encoding: .utf8)
        else { return }
        _ = IronsideControlPlane.dispatchNativeControlEventJson(handle, eventJson: json)
        onDidDispatchEvent()
    }
}
