import Foundation
import UIKit

extension IronsidePlatformViewHost: UITextFieldDelegate, UITextViewDelegate {
    // MARK: - Control Event Bridges

    @objc func handleTextFieldChanged(_ sender: UITextField) {
        guard sender.markedTextRange == nil,
              let id = viewToId[ObjectIdentifier(sender)],
              let entry = entries[id],
              entry.view === sender
        else { return }
        let seq = nextSequence(for: entry)
        let text = sender.text ?? ""
        if entry.kindTag == "number_input" {
            if let parsed = Double(text) {
                let clamped = max(entry.minVal, min(entry.maxVal, parsed))
                dispatchEvent([
                    "event": "number_changed",
                    "widget_id": id,
                    "value": clamped,
                    "revision": seq,
                    "mount_instance_id": entry.mountInstanceId,
                    "event_sequence": seq,
                ])
            }
        } else {
            dispatchEvent([
                "event": "text_changed",
                "widget_id": id,
                "value": text,
                "revision": seq,
                "mount_instance_id": entry.mountInstanceId,
                "event_sequence": seq,
            ])
        }
    }

    @objc func handleDatePickerChanged(_ sender: UIDatePicker) {
        guard let id = viewToId[ObjectIdentifier(sender)],
              let entry = entries[id],
              entry.view === sender
        else { return }
        let seq = nextSequence(for: entry)
        let comps = Calendar.current.dateComponents([.year, .month, .day], from: sender.date)
        dispatchEvent([
            "event": "date_changed",
            "widget_id": id,
            "year": comps.year ?? 2026,
            "month": comps.month ?? 1,
            "day": comps.day ?? 1,
            "revision": seq,
            "mount_instance_id": entry.mountInstanceId,
            "event_sequence": seq,
        ])
    }

    @objc func handleSwitchChanged(_ sender: UISwitch) {
        guard let id = viewToId[ObjectIdentifier(sender)],
              let entry = entries[id],
              entry.view === sender
        else { return }
        let seq = nextSequence(for: entry)
        dispatchEvent([
            "event": "switch_toggled",
            "widget_id": id,
            "checked": sender.isOn,
            "revision": seq,
            "mount_instance_id": entry.mountInstanceId,
            "event_sequence": seq,
        ])
    }

    func emitSelectionChanged(id: UInt64, mountInstanceId: UInt64, value: String) {
        guard let entry = entries[id], entry.mountInstanceId == mountInstanceId else { return }
        let seq = nextSequence(for: entry)
        dispatchEvent([
            "event": "selection_changed",
            "widget_id": id,
            "value": value,
            "revision": seq,
            "mount_instance_id": entry.mountInstanceId,
            "event_sequence": seq,
        ])
    }

    func textFieldDidBeginEditing(_ textField: UITextField) { notifyFocus(view: textField, focused: true) }
    func textFieldDidEndEditing(_ textField: UITextField) { notifyFocus(view: textField, focused: false) }
    func textFieldShouldReturn(_ textField: UITextField) -> Bool {
        if let id = viewToId[ObjectIdentifier(textField)],
           let entry = entries[id],
           entry.view === textField
        {
            let seq = nextSequence(for: entry)
            dispatchEvent([
                "event": "submitted",
                "widget_id": id,
                "value": textField.text ?? "",
                "mount_instance_id": entry.mountInstanceId,
                "event_sequence": seq,
            ])
        }
        textField.resignFirstResponder()
        return true
    }

    func textViewDidBeginEditing(_ textView: UITextView) { notifyFocus(view: textView, focused: true) }
    func textViewDidEndEditing(_ textView: UITextView) { notifyFocus(view: textView, focused: false) }
    func textViewDidChange(_ textView: UITextView) {
        guard textView.markedTextRange == nil,
              let id = viewToId[ObjectIdentifier(textView)],
              let entry = entries[id],
              entry.view === textView
        else { return }
        let seq = nextSequence(for: entry)
        dispatchEvent([
            "event": "text_changed",
            "widget_id": id,
            "value": textView.text ?? "",
            "revision": seq,
            "mount_instance_id": entry.mountInstanceId,
            "event_sequence": seq,
        ])
    }

    func notifyFocus(view: UIView, focused: Bool) {
        guard let id = viewToId[ObjectIdentifier(view)],
              let entry = entries[id],
              entry.view === view
        else { return }
        let seq = nextSequence(for: entry)
        if focused {
            focusedControlId = id
            onNativeFocusChanged(true)
            dispatchEvent([
                "event": "focused",
                "widget_id": id,
                "mount_instance_id": entry.mountInstanceId,
                "event_sequence": seq,
            ])
        } else {
            if focusedControlId == id {
                focusedControlId = nil
                onNativeFocusChanged(false)
            }
            dispatchEvent([
                "event": "blurred",
                "widget_id": id,
                "mount_instance_id": entry.mountInstanceId,
                "event_sequence": seq,
            ])
        }
    }
}
