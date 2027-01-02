import Foundation
import UIKit
#if canImport(CIronsideBridge)
import CIronsideBridge
#endif

final class IronsideTextPosition: UITextPosition {
    let offset: Int
    init(offset: Int) { self.offset = max(0, offset); super.init() }
}

final class IronsideTextRange: UITextRange {
    let startOffset: Int
    let endOffset: Int
    init(startOffset: Int, endOffset: Int) {
        self.startOffset = max(0, min(startOffset, endOffset))
        self.endOffset = max(self.startOffset, endOffset)
        super.init()
    }
    override var start: UITextPosition { IronsideTextPosition(offset: startOffset) }
    override var end: UITextPosition { IronsideTextPosition(offset: endOffset) }
    override var isEmpty: Bool { startOffset == endOffset }
}

private final class IronsideTextSelectionRect: UITextSelectionRect {
    private let rectValue: CGRect
    private let startFlag: Bool
    private let endFlag: Bool
    init(rect: CGRect, containsStart: Bool, containsEnd: Bool) {
        self.rectValue = rect; self.startFlag = containsStart; self.endFlag = containsEnd; super.init()
    }
    override var rect: CGRect { rectValue }
    override var writingDirection: NSWritingDirection { .natural }
    override var containsStart: Bool { startFlag }
    override var containsEnd: Bool { endFlag }
    override var isVertical: Bool { false }
}

/// Dedicated transparent pass-through `UIView` responder backing `UITextInput` for GPU-drawn
/// text inputs, preserving Liquid Glass globe/dictation dock visibility, CJK candidate commit,
/// dynamic keyboard/return-key types, native `UIEditMenuInteraction`, exact range replacement,
/// real glyph hit-testing, bidirectional `selectAll`, and dual-check sequence guards.
final class IronsideTextInputBridge: UIView, UITextInput {
    var appHandle: OpaquePointer?
    var onDidMutate: (() -> Void)?

    var markedTextStyle: [NSAttributedString.Key: Any]?
    weak var inputDelegate: UITextInputDelegate?
    lazy var tokenizer: UITextInputTokenizer = UITextInputStringTokenizer(textInput: self)

    var keyboardType: UIKeyboardType = .default
    var keyboardAppearance: UIKeyboardAppearance = .default
    var returnKeyType: UIReturnKeyType = .done
    var isSecureTextEntry: Bool = false
    var autocapitalizationType: UITextAutocapitalizationType = .none
    var autocorrectionType: UITextAutocorrectionType = .default
    var spellCheckingType: UITextSpellCheckingType = .default

    override var textInputContextIdentifier: String? { "ai.yundu.ironside.textinput" }
    var textInputView: UIView { self }

    private var markedTextBuffer: String = ""
    private var selectedOffsetRange: NSRange = NSRange(location: 0, length: 0)
    private var activeMountInstanceId: UInt64 = 0
    private var lastEmittedEventSequence: UInt64 = 0
    private var isApplyingInternalSelection: Bool = false
    private var editMenuStorage: AnyObject?
    private let decoder = JSONDecoder()

    override init(frame: CGRect) {
        super.init(frame: frame)
        backgroundColor = .clear
        isOpaque = false
        isUserInteractionEnabled = false
        isAccessibilityElement = false
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    func installEditMenu(on hostView: UIView) {
        if #available(iOS 16.0, *) {
            let menu = UIEditMenuInteraction(delegate: nil)
            hostView.addInteraction(menu)
            editMenuStorage = menu
            let longPress = UILongPressGestureRecognizer(
                target: self,
                action: #selector(handleLongPress(_:))
            )
            longPress.minimumPressDuration = 0.5
            longPress.cancelsTouchesInView = false
            hostView.addGestureRecognizer(longPress)
        }
    }

    func configureKeyboard(kind: IronsideKeyboardKind, returnKey: IronsideReturnKeyKind) {
        let nextKb: UIKeyboardType
        let nextSecure: Bool
        switch kind {
        case .email: (nextKb, nextSecure) = (.emailAddress, false)
        case .url: (nextKb, nextSecure) = (.URL, false)
        case .number: (nextKb, nextSecure) = (.numberPad, false)
        case .decimal: (nextKb, nextSecure) = (.decimalPad, false)
        case .phone: (nextKb, nextSecure) = (.phonePad, false)
        case .password: (nextKb, nextSecure) = (.default, true)
        case .standard: (nextKb, nextSecure) = (.default, false)
        }
        let nextRet: UIReturnKeyType
        switch returnKey {
        case .done: nextRet = .done
        case .go: nextRet = .go
        case .next: nextRet = .next
        case .search: nextRet = .search
        case .send: nextRet = .send
        case .standard: nextRet = .default
        }
        let changed = keyboardType != nextKb || isSecureTextEntry != nextSecure || returnKeyType != nextRet
        keyboardType = nextKb
        isSecureTextEntry = nextSecure
        returnKeyType = nextRet
        if changed && isFirstResponder {
            reloadInputViews()
        }
    }

    func syncFirstResponder(nativeControlFocused: Bool) {
        if nativeControlFocused {
            if isFirstResponder { _ = resignFirstResponder() }
            return
        }
        guard let handle = appHandle else { return }
        if ironside_app_soft_keyboard_visible(handle) == 1 {
            keyboardAppearance = traitCollection.userInterfaceStyle == .dark ? .dark : .light
            if !isFirstResponder {
                _ = becomeFirstResponder()
            }
        } else if isFirstResponder {
            _ = resignFirstResponder()
        }
    }

    override var canBecomeFirstResponder: Bool {
        guard let handle = appHandle else { return false }
        return ironside_app_soft_keyboard_visible(handle) == 1
    }

    override func traitCollectionDidChange(_ previousTraitCollection: UITraitCollection?) {
        super.traitCollectionDidChange(previousTraitCollection)
        guard traitCollection.hasDifferentColorAppearance(comparedTo: previousTraitCollection) else {
            return
        }
        keyboardAppearance = traitCollection.userInterfaceStyle == .dark ? .dark : .light
        if isFirstResponder {
            reloadInputViews()
        }
    }

    @objc private func handleLongPress(_ recognizer: UILongPressGestureRecognizer) {
        guard recognizer.state == .began,
              let handle = appHandle,
              ironside_app_soft_keyboard_visible(handle) == 1
        else { return }
        UISelectionFeedbackGenerator().selectionChanged()
        if #available(iOS 16.0, *), let menu = editMenuStorage as? UIEditMenuInteraction,
           let hostView = superview
        {
            let pt = recognizer.location(in: hostView)
            menu.presentEditMenu(with: UIEditMenuConfiguration(identifier: nil, sourcePoint: pt))
        }
    }

    // MARK: - Guarded Context & Control-Plane Dispatch

    private func queryExtendedContext(before: Int = 256, after: Int = 256) -> ExtendedImeContextDto? {
        guard let handle = appHandle,
              let owned = IronsideOwnedCString(raw: ironside_app_ime_text_context_json(handle, max(0, before), max(0, after))),
              let data = owned.utf8Data,
              let ctx = try? decoder.decode(ExtendedImeContextDto.self, from: data)
        else { return nil }
        if ctx.mountInstanceId > 0, ctx.mountInstanceId != activeMountInstanceId {
            activeMountInstanceId = ctx.mountInstanceId
            lastEmittedEventSequence = ctx.eventSequence
            markedTextBuffer = ""
        }
        return ctx
    }

    @discardableResult
    private func dispatchImeCommand(_ payload: [String: Any]) -> Int32 {
        guard let handle = appHandle else { return -1 }
        if activeMountInstanceId == 0 {
            _ = queryExtendedContext(before: 1, after: 1)
        }
        lastEmittedEventSequence &+= 1
        if lastEmittedEventSequence == 0 { lastEmittedEventSequence = 1 }
        var enriched = payload
        enriched["mount_instance_id"] = activeMountInstanceId
        enriched["event_sequence"] = lastEmittedEventSequence
        guard let data = try? JSONSerialization.data(withJSONObject: enriched),
              let json = String(data: data, encoding: .utf8)
        else { return -1 }
        return IronsideControlPlane.dispatchNativeControlEventJson(handle, eventJson: json)
    }

    private func fullText() -> String {
        queryExtendedContext()?.fullText ?? markedTextBuffer
    }

    // MARK: - UITextInput Core

    var hasText: Bool {
        if let ctx = queryExtendedContext(before: 1, after: 1) {
            return !ctx.textBefore.isEmpty || !ctx.textAfter.isEmpty
                || !(ctx.composingText?.isEmpty ?? true)
        }
        return !markedTextBuffer.isEmpty
    }

    func insertText(_ text: String) {
        guard let handle = appHandle, !text.isEmpty else { return }
        inputDelegate?.textWillChange(self)
        if !markedTextBuffer.isEmpty {
            markedTextBuffer = ""
            _ = IronsideControlPlane.onImePreedit(handle, text: "", cursorStart: 0, cursorEnd: 0)
        }
        if text == "\n" || text == "\r" {
            _ = IronsideControlPlane.submit(handle)
        } else {
            _ = IronsideControlPlane.textInput(handle, text: text)
        }
        inputDelegate?.textDidChange(self)
        onDidMutate?()
    }

    func deleteBackward() {
        guard let handle = appHandle else { return }
        inputDelegate?.textWillChange(self)
        if !markedTextBuffer.isEmpty {
            markedTextBuffer.removeLast()
            let byteEnd = Int32(markedTextBuffer.utf8.count)
            _ = IronsideControlPlane.onImePreedit(handle, text: markedTextBuffer, cursorStart: byteEnd, cursorEnd: byteEnd)
        } else {
            _ = IronsideControlPlane.backspace(handle)
        }
        inputDelegate?.textDidChange(self)
        onDidMutate?()
    }

    var markedTextRange: UITextRange? {
        guard !markedTextBuffer.isEmpty else { return nil }
        let start = selectedOffsetRange.location
        return IronsideTextRange(startOffset: start, endOffset: start + markedTextBuffer.utf16.count)
    }

    var selectedTextRange: UITextRange? {
        get {
            if let ctx = queryExtendedContext() {
                let s = ctx.clampToWindow(ctx.selectionUtf16Start)
                let e = max(s, ctx.clampToWindow(ctx.selectionUtf16End))
                selectedOffsetRange = NSRange(location: s, length: e - s)
                return IronsideTextRange(startOffset: s, endOffset: e)
            }
            return IronsideTextRange(
                startOffset: selectedOffsetRange.location,
                endOffset: selectedOffsetRange.location + selectedOffsetRange.length
            )
        }
        set {
            guard let r = newValue as? IronsideTextRange else { return }
            let nextRange = NSRange(location: r.startOffset, length: r.endOffset - r.startOffset)
            let changed = nextRange != selectedOffsetRange
            selectedOffsetRange = nextRange
            guard changed, !isApplyingInternalSelection, appHandle != nil else { return }
            let winStart = queryExtendedContext()?.windowStartUtf16 ?? 0
            _ = dispatchImeCommand([
                "event": "ime_set_selection",
                "start_utf16": winStart + r.startOffset,
                "end_utf16": winStart + r.endOffset,
            ])
            onDidMutate?()
        }
    }

    func setMarkedText(_ markedText: String?, selectedRange: NSRange) {
        guard let handle = appHandle else { return }
        inputDelegate?.textWillChange(self)
        let text = markedText ?? ""
        markedTextBuffer = text
        let cursorStart = Int32(IronsideTextBridgeLogic.utf16ToUtf8Offset(in: text, utf16Offset: selectedRange.location))
        let cursorEnd = Int32(IronsideTextBridgeLogic.utf16ToUtf8Offset(in: text, utf16Offset: selectedRange.location + selectedRange.length))
        _ = IronsideControlPlane.onImePreedit(handle, text: text, cursorStart: cursorStart, cursorEnd: cursorEnd)
        inputDelegate?.textDidChange(self)
        onDidMutate?()
    }

    func cancelMarkedTextForBackground() {
        activeMountInstanceId = 0
        lastEmittedEventSequence = 0
        guard let handle = appHandle, !markedTextBuffer.isEmpty else { return }
        markedTextBuffer = ""
        _ = IronsideControlPlane.onImePreedit(handle, text: "", cursorStart: 0, cursorEnd: 0)
    }

    func unmarkText() {
        guard let handle = appHandle, !markedTextBuffer.isEmpty else { return }
        let committed = markedTextBuffer
        markedTextBuffer = ""
        inputDelegate?.textWillChange(self)
        _ = IronsideControlPlane.textInput(handle, text: committed)
        inputDelegate?.textDidChange(self)
        onDidMutate?()
    }

    func text(in range: UITextRange) -> String? {
        guard let r = range as? IronsideTextRange else { return nil }
        let utf16 = Array(fullText().utf16)
        let s = min(r.startOffset, utf16.count)
        let e = min(max(s, r.endOffset), utf16.count)
        return String(utf16CodeUnits: Array(utf16[s..<e]), count: e - s)
    }

    func replace(_ range: UITextRange, withText text: String) {
        guard let r = range as? IronsideTextRange, let handle = appHandle else { return }
        inputDelegate?.textWillChange(self)
        if !markedTextBuffer.isEmpty {
            markedTextBuffer = ""
            _ = IronsideControlPlane.onImePreedit(handle, text: "", cursorStart: 0, cursorEnd: 0)
        }
        let winStart = queryExtendedContext()?.windowStartUtf16 ?? 0
        _ = dispatchImeCommand([
            "event": "ime_replace_range",
            "start_utf16": winStart + r.startOffset,
            "end_utf16": winStart + r.endOffset,
            "text": text,
        ])
        isApplyingInternalSelection = true
        selectedOffsetRange = NSRange(location: max(0, r.startOffset + text.utf16.count), length: 0)
        isApplyingInternalSelection = false
        inputDelegate?.textDidChange(self)
        onDidMutate?()
    }

    var beginningOfDocument: UITextPosition { IronsideTextPosition(offset: 0) }
    var endOfDocument: UITextPosition { IronsideTextPosition(offset: fullText().utf16.count) }

    func textRange(from fromPosition: UITextPosition, to toPosition: UITextPosition) -> UITextRange? {
        guard let a = fromPosition as? IronsideTextPosition, let b = toPosition as? IronsideTextPosition else { return nil }
        return IronsideTextRange(startOffset: a.offset, endOffset: b.offset)
    }

    func position(from position: UITextPosition, offset: Int) -> UITextPosition? {
        guard let p = position as? IronsideTextPosition else { return nil }
        let next = p.offset + offset
        guard next >= 0 && next <= fullText().utf16.count else { return nil }
        return IronsideTextPosition(offset: next)
    }

    func position(from position: UITextPosition, in direction: UITextLayoutDirection, offset: Int) -> UITextPosition? {
        let delta = (direction == .left || direction == .up) ? -offset : offset
        return self.position(from: position, offset: delta)
    }

    func compare(_ position: UITextPosition, to other: UITextPosition) -> ComparisonResult {
        guard let a = position as? IronsideTextPosition, let b = other as? IronsideTextPosition else { return .orderedSame }
        if a.offset < b.offset { return .orderedAscending }
        if a.offset > b.offset { return .orderedDescending }
        return .orderedSame
    }

    func offset(from: UITextPosition, to toPosition: UITextPosition) -> Int {
        guard let a = from as? IronsideTextPosition, let b = toPosition as? IronsideTextPosition else { return 0 }
        return b.offset - a.offset
    }

    func position(within range: UITextRange, farthestIn direction: UITextLayoutDirection) -> UITextPosition? {
        (direction == .left || direction == .up) ? range.start : range.end
    }

    func characterRange(byExtending position: UITextPosition, in direction: UITextLayoutDirection) -> UITextRange? {
        guard let p = position as? IronsideTextPosition else { return nil }
        let len = fullText().utf16.count
        if direction == .left || direction == .up {
            return IronsideTextRange(startOffset: 0, endOffset: min(p.offset, len))
        }
        return IronsideTextRange(startOffset: min(p.offset, len), endOffset: len)
    }

    func baseWritingDirection(for position: UITextPosition, in direction: UITextStorageDirection) -> NSWritingDirection { .natural }
    func setBaseWritingDirection(_ writingDirection: NSWritingDirection, for range: UITextRange) {}

    func firstRect(for range: UITextRange) -> CGRect {
        guard let r = range as? IronsideTextRange, let ctx = queryExtendedContext() else { return .zero }
        return IronsideTextBridgeLogic.firstRect(forStart: r.startOffset, end: r.endOffset, in: ctx)
    }

    func caretRect(for position: UITextPosition) -> CGRect {
        guard let p = position as? IronsideTextPosition else { return .zero }
        if let ctx = queryExtendedContext() {
            return IronsideTextBridgeLogic.caretRect(for: p.offset, in: ctx)
        }
        guard let handle = appHandle, let rect = IronsideControlPlane.imeCaretRect(handle) else {
            return .zero
        }
        return CGRect(x: CGFloat(rect.x), y: CGFloat(rect.y), width: max(2, CGFloat(rect.width)), height: max(14, CGFloat(rect.height)))
    }

    func selectionRects(for range: UITextRange) -> [UITextSelectionRect] {
        guard let ctx = queryExtendedContext() else { return [] }
        if let r = range as? IronsideTextRange {
            let start = r.startOffset
            let end = r.endOffset
            if start >= end { return [] }
            let matching = ctx.glyphRects.filter { $0.utf16End > start && $0.utf16Start < end }
            if !matching.isEmpty {
                var out: [UITextSelectionRect] = []
                out.reserveCapacity(matching.count)
                for (idx, g) in matching.enumerated() {
                    let frame = CGRect(
                        x: CGFloat(g.x),
                        y: CGFloat(g.y),
                        width: CGFloat(g.width),
                        height: CGFloat(g.height)
                    )
                    out.append(IronsideTextSelectionRect(
                        rect: frame,
                        containsStart: idx == 0,
                        containsEnd: idx == matching.count - 1
                    ))
                }
                return out
            }
        }
        guard !ctx.selectionRects.isEmpty else { return [] }
        return ctx.selectionRects.enumerated().map { idx, r in
            IronsideTextSelectionRect(
                rect: CGRect(x: CGFloat(r.x), y: CGFloat(r.y), width: CGFloat(r.width), height: CGFloat(r.height)),
                containsStart: idx == 0,
                containsEnd: idx == ctx.selectionRects.count - 1
            )
        }
    }

    func closestPosition(to point: CGPoint) -> UITextPosition? {
        guard let ctx = queryExtendedContext() else { return nil }
        let offset = IronsideTextBridgeLogic.closestUtf16Offset(
            to: point,
            glyphRects: ctx.glyphRects,
            textUtf16Length: ctx.windowUtf16Length
        )
        return IronsideTextPosition(offset: offset)
    }

    func closestPosition(to point: CGPoint, within range: UITextRange) -> UITextPosition? {
        guard let r = range as? IronsideTextRange else { return nil }
        guard let nearest = closestPosition(to: point) as? IronsideTextPosition else {
            return IronsideTextPosition(offset: r.startOffset)
        }
        return IronsideTextPosition(offset: max(r.startOffset, min(nearest.offset, r.endOffset)))
    }

    func characterRange(at point: CGPoint) -> UITextRange? {
        guard let ctx = queryExtendedContext(),
              let hit = IronsideTextBridgeLogic.characterUtf16Range(at: point, glyphRects: ctx.glyphRects)
        else { return nil }
        return IronsideTextRange(startOffset: hit.start, endOffset: hit.end)
    }

    override func copy(_ sender: Any?) {
        if let text = queryExtendedContext()?.selectedText, !text.isEmpty {
            UIPasteboard.general.string = text
        }
    }

    override func cut(_ sender: Any?) {
        guard let text = queryExtendedContext()?.selectedText, !text.isEmpty else { return }
        UIPasteboard.general.string = text
        deleteBackward()
    }

    override func paste(_ sender: Any?) {
        if let pasted = UIPasteboard.general.string, !pasted.isEmpty {
            insertText(pasted)
        }
    }

    override func selectAll(_ sender: Any?) {
        let len = fullText().utf16.count
        inputDelegate?.selectionWillChange(self)
        _ = dispatchImeCommand(["event": "ime_select_all"])
        isApplyingInternalSelection = true
        selectedOffsetRange = NSRange(location: 0, length: len)
        isApplyingInternalSelection = false
        inputDelegate?.selectionDidChange(self)
        onDidMutate?()
    }
}
