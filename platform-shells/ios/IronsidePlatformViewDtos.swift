import Foundation
import UIKit

struct NativeColorDto: Decodable {
    let r: UInt8
    let g: UInt8
    let b: UInt8
    let a: UInt8

    var uiColor: UIColor {
        UIColor(
            red: CGFloat(r) / 255.0,
            green: CGFloat(g) / 255.0,
            blue: CGFloat(b) / 255.0,
            alpha: CGFloat(a) / 255.0
        )
    }
}

struct NativeSelectOptionDto: Decodable, Equatable {
    let value: String
    let label: String
}

struct NativeControlKindDto: Decodable {
    let kind: String
    let value: String?
    let placeholder: String?
    let keyboard: String?
    let returnKey: String?
    let disabled: Bool?
    let numValue: Double?
    let min: Double?
    let max: Double?
    let step: Double?
    let precision: UInt8?
    let year: Int32?
    let month: UInt8?
    let day: UInt8?
    let mode: String?
    let options: [NativeSelectOptionDto]?
    let selectedValue: String?
    let checked: Bool?
    let label: String?

    enum CodingKeys: String, CodingKey {
        case kind, value, placeholder, keyboard, disabled, min, max, step, precision
        case year, month, day, mode, options, checked, label
        case returnKey = "return_key"
        case selectedValue = "selected_value"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        kind = try c.decode(String.self, forKey: .kind)
        if kind == "number_input" {
            numValue = try c.decodeIfPresent(Double.self, forKey: .value)
            value = nil
        } else {
            value = try c.decodeIfPresent(String.self, forKey: .value)
            numValue = nil
        }
        placeholder = try c.decodeIfPresent(String.self, forKey: .placeholder)
        keyboard = try c.decodeIfPresent(String.self, forKey: .keyboard)
        returnKey = try c.decodeIfPresent(String.self, forKey: .returnKey)
        disabled = try c.decodeIfPresent(Bool.self, forKey: .disabled)
        min = try c.decodeIfPresent(Double.self, forKey: .min)
        max = try c.decodeIfPresent(Double.self, forKey: .max)
        step = try c.decodeIfPresent(Double.self, forKey: .step)
        precision = try c.decodeIfPresent(UInt8.self, forKey: .precision)
        year = try c.decodeIfPresent(Int32.self, forKey: .year)
        month = try c.decodeIfPresent(UInt8.self, forKey: .month)
        day = try c.decodeIfPresent(UInt8.self, forKey: .day)
        mode = try c.decodeIfPresent(String.self, forKey: .mode)
        options = try c.decodeIfPresent([NativeSelectOptionDto].self, forKey: .options)
        selectedValue = try c.decodeIfPresent(String.self, forKey: .selectedValue)
        checked = try c.decodeIfPresent(Bool.self, forKey: .checked)
        label = try c.decodeIfPresent(String.self, forKey: .label)
    }
}

struct NativeControlDescriptorDto: Decodable {
    let kind: NativeControlKindDto
    let cornerRadius: Float
    let accentColor: NativeColorDto?
    let isDark: Bool
    let syncRevision: UInt64
    let mountInstanceId: UInt64
    let eventSequence: UInt64

    enum CodingKeys: String, CodingKey {
        case kind
        case cornerRadius = "corner_radius"
        case accentColor = "accent_color"
        case isDark = "is_dark"
        case syncRevision = "sync_revision"
        case mountInstanceId = "mount_instance_id"
        case eventSequence = "event_sequence"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        kind = try c.decode(NativeControlKindDto.self, forKey: .kind)
        cornerRadius = try c.decode(Float.self, forKey: .cornerRadius)
        accentColor = try c.decodeIfPresent(NativeColorDto.self, forKey: .accentColor)
        isDark = try c.decode(Bool.self, forKey: .isDark)
        syncRevision = try c.decode(UInt64.self, forKey: .syncRevision)
        mountInstanceId = try c.decodeIfPresent(UInt64.self, forKey: .mountInstanceId) ?? 0
        eventSequence = try c.decodeIfPresent(UInt64.self, forKey: .eventSequence) ?? 0
    }
}

struct NativeControlSnapshotDto: Decodable {
    let id: UInt64
    let x: Float
    let y: Float
    let width: Float
    let height: Float
    let clipX: Float?
    let clipY: Float?
    let clipWidth: Float?
    let clipHeight: Float?
    let visible: Bool
    let descriptor: NativeControlDescriptorDto

    var mountInstanceId: UInt64 { descriptor.mountInstanceId }
    var eventSequence: UInt64 { descriptor.eventSequence }

    enum CodingKeys: String, CodingKey {
        case id, x, y, width, height, visible, descriptor
        case clipX = "clip_x"
        case clipY = "clip_y"
        case clipWidth = "clip_width"
        case clipHeight = "clip_height"
    }
}

// MARK: - Extended IME Geometry Context & Pure Text-Bridge Logic (ADR-0050 / ADR-0054)

struct ImeGlyphRectDto: Decodable, Equatable {
    let utf16Start: Int
    let utf16End: Int
    let x: Float
    let y: Float
    let width: Float
    let height: Float

    var cgRect: CGRect {
        CGRect(x: CGFloat(x), y: CGFloat(y), width: max(1, CGFloat(width)), height: max(1, CGFloat(height)))
    }

    enum CodingKeys: String, CodingKey {
        case utf16Start = "utf16_start"
        case utf16End = "utf16_end"
        case x, y, width, height
    }
}

struct ExtendedImeContextDto: Decodable, Equatable {
    let caretRect: ImeRectDto
    let controlRect: ImeRectDto
    let selectionRects: [ImeRectDto]
    let textBefore: String
    let textAfter: String
    let selectedText: String?
    let composingText: String?
    let windowStartUtf16: Int
    let cursorUtf16Offset: Int
    let selectionUtf16Start: Int
    let selectionUtf16End: Int
    let mountInstanceId: UInt64
    let eventSequence: UInt64
    let glyphRects: [ImeGlyphRectDto]

    var fullText: String { textBefore + textAfter }
    var windowUtf16Length: Int { fullText.utf16.count }
    var localCursorUtf16Offset: Int { clampToWindow(cursorUtf16Offset) }

    func clampToWindow(_ docOffset: Int) -> Int {
        max(0, min(docOffset - windowStartUtf16, windowUtf16Length))
    }

    enum CodingKeys: String, CodingKey {
        case caretRect = "caret_rect"
        case controlRect = "control_rect"
        case selectionRects = "selection_rects"
        case textBefore = "text_before"
        case textAfter = "text_after"
        case selectedText = "selected_text"
        case composingText = "composing_text"
        case windowStartUtf16 = "window_start_utf16"
        case cursorUtf16Offset = "cursor_utf16_offset"
        case selectionUtf16Start = "selection_utf16_start"
        case selectionUtf16End = "selection_utf16_end"
        case mountInstanceId = "mount_instance_id"
        case eventSequence = "event_sequence"
        case glyphRects = "glyph_rects"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        caretRect = try c.decode(ImeRectDto.self, forKey: .caretRect)
        controlRect = try c.decode(ImeRectDto.self, forKey: .controlRect)
        selectionRects = try c.decodeIfPresent([ImeRectDto].self, forKey: .selectionRects) ?? []
        textBefore = try c.decode(String.self, forKey: .textBefore)
        textAfter = try c.decode(String.self, forKey: .textAfter)
        selectedText = try c.decodeIfPresent(String.self, forKey: .selectedText)
        composingText = try c.decodeIfPresent(String.self, forKey: .composingText)
        windowStartUtf16 = try c.decode(Int.self, forKey: .windowStartUtf16)
        cursorUtf16Offset = try c.decode(Int.self, forKey: .cursorUtf16Offset)
        selectionUtf16Start = try c.decode(Int.self, forKey: .selectionUtf16Start)
        selectionUtf16End = try c.decode(Int.self, forKey: .selectionUtf16End)
        mountInstanceId = try c.decodeIfPresent(UInt64.self, forKey: .mountInstanceId) ?? 0
        eventSequence = try c.decodeIfPresent(UInt64.self, forKey: .eventSequence) ?? 0
        glyphRects = try c.decodeIfPresent([ImeGlyphRectDto].self, forKey: .glyphRects) ?? []
    }
}

/// Pure, UIKit-independent text range & glyph-geometry helpers backing `IronsideTextInputBridge`.
enum IronsideTextBridgeLogic {
    /// Replaces UTF-16 range `[startUtf16, endUtf16)` in `text` with `replacement`, preserving
    /// surrounding characters on both sides regardless of prior caret position.
    static func replaceUtf16Range(
        in text: String,
        startUtf16: Int,
        endUtf16: Int,
        with replacement: String
    ) -> (text: String, caretUtf16: Int) {
        let units = Array(text.utf16)
        let s = max(0, min(min(startUtf16, endUtf16), units.count))
        let e = max(s, min(max(startUtf16, endUtf16), units.count))
        let prefix = String(utf16CodeUnits: Array(units[..<s]), count: s)
        let suffix = String(utf16CodeUnits: Array(units[e...]), count: units.count - e)
        return (prefix + replacement + suffix, s + replacement.utf16.count)
    }

    /// Converts a UTF-16 offset into a UTF-8 byte offset safely without splitting surrogate pairs.
    static func utf16ToUtf8Offset(in text: String, utf16Offset: Int) -> Int {
        let clamped = max(0, min(utf16Offset, text.utf16.count))
        var u16 = 0
        var u8 = 0
        for scalar in text.unicodeScalars {
            let s16 = scalar.utf16.count
            if u16 + s16 > clamped { return u8 }
            u16 += s16
            u8 += scalar.utf8.count
            if u16 == clamped { return u8 }
        }
        return text.utf8.count
    }

    private static func lineGlyphs(for y: CGFloat, in glyphRects: [ImeGlyphRectDto]) -> [ImeGlyphRectDto] {
        guard !glyphRects.isEmpty else { return [] }
        var lines: [[ImeGlyphRectDto]] = []
        for g in glyphRects {
            let gy = CGFloat(g.y)
            if var last = lines.last, let first = last.first,
               abs(CGFloat(first.y) - gy) <= max(2.0, CGFloat(first.height) * 0.45)
            {
                last.append(g)
                lines[lines.count - 1] = last
            } else {
                lines.append([g])
            }
        }
        var bestLine = lines[0]
        var bestDist = CGFloat.greatestFiniteMagnitude
        for line in lines {
            let top = line.map { CGFloat($0.y) }.min() ?? 0
            let bottom = line.map { CGFloat($0.y + $0.height) }.max() ?? top
            if y >= top && y <= bottom { return line }
            let dist = y < top ? (top - y) : (y - bottom)
            if dist < bestDist {
                bestDist = dist
                bestLine = line
            }
        }
        return bestLine
    }

    /// Maps a viewport point to the nearest UTF-16 character boundary using real glyph geometry.
    static func closestUtf16Offset(
        to point: CGPoint,
        glyphRects: [ImeGlyphRectDto],
        textUtf16Length: Int
    ) -> Int {
        guard !glyphRects.isEmpty else { return 0 }
        let line = lineGlyphs(for: point.y, in: glyphRects).sorted { $0.x < $1.x }
        guard let first = line.first, let last = line.last else { return 0 }
        if point.x <= CGFloat(first.x) { return max(0, min(first.utf16Start, textUtf16Length)) }
        if point.x >= CGFloat(last.x + last.width) { return max(0, min(last.utf16End, textUtf16Length)) }
        var chosen = first
        var bestDist = CGFloat.greatestFiniteMagnitude
        for g in line {
            let left = CGFloat(g.x), right = CGFloat(g.x + g.width)
            if point.x >= left && point.x <= right { chosen = g; break }
            let d = point.x < left ? (left - point.x) : (point.x - right)
            if d < bestDist { bestDist = d; chosen = g }
        }
        let midX = CGFloat(chosen.x) + CGFloat(chosen.width) * 0.5
        return max(0, min(point.x < midX ? chosen.utf16Start : chosen.utf16End, textUtf16Length))
    }

    /// Returns the grapheme UTF-16 range enclosing (or closest on the same line to) `point`.
    static func characterUtf16Range(
        at point: CGPoint,
        glyphRects: [ImeGlyphRectDto]
    ) -> (start: Int, end: Int)? {
        guard !glyphRects.isEmpty else { return nil }
        let line = lineGlyphs(for: point.y, in: glyphRects).sorted { $0.x < $1.x }
        guard let first = line.first else { return nil }
        var chosen = first
        var bestDist = CGFloat.greatestFiniteMagnitude
        for g in line {
            let r = g.cgRect
            if point.x >= r.minX && point.x <= r.maxX { chosen = g; break }
            let d = point.x < r.minX ? (r.minX - point.x) : (point.x - r.maxX)
            if d < bestDist { bestDist = d; chosen = g }
        }
        return (chosen.utf16Start, chosen.utf16End)
    }

    /// Computes an accurate caret rectangle for `localOffset` from Rust's shaped IME context.
    static func caretRect(for localOffset: Int, in ctx: ExtendedImeContextDto) -> CGRect {
        let clamped = max(0, min(localOffset, ctx.windowUtf16Length))
        let base = ctx.caretRect.cgRect
        let caretW = max(2.0, base.width)
        let caretH = max(14.0, base.height)
        if clamped == ctx.localCursorUtf16Offset {
            return CGRect(x: base.minX, y: base.minY, width: caretW, height: caretH)
        }
        if let exactStart = ctx.glyphRects.first(where: { $0.utf16Start == clamped }) {
            return CGRect(x: CGFloat(exactStart.x), y: CGFloat(exactStart.y), width: caretW, height: max(14.0, CGFloat(exactStart.height)))
        }
        if let exactEnd = ctx.glyphRects.last(where: { $0.utf16End == clamped }) {
            return CGRect(x: CGFloat(exactEnd.x + exactEnd.width), y: CGFloat(exactEnd.y), width: caretW, height: max(14.0, CGFloat(exactEnd.height)))
        }
        if let span = ctx.glyphRects.first(where: { clamped > $0.utf16Start && clamped < $0.utf16End }) {
            let frac = CGFloat(clamped - span.utf16Start) / CGFloat(max(1, span.utf16End - span.utf16Start))
            return CGRect(x: CGFloat(span.x) + CGFloat(span.width) * frac, y: CGFloat(span.y), width: caretW, height: max(14.0, CGFloat(span.height)))
        }
        return CGRect(x: base.minX, y: base.minY, width: caretW, height: caretH)
    }

    /// Computes the first-line bounding rectangle covering `[startOffset, endOffset)`.
    static func firstRect(forStart startOffset: Int, end endOffset: Int, in ctx: ExtendedImeContextDto) -> CGRect {
        let s = max(0, min(min(startOffset, endOffset), ctx.windowUtf16Length))
        let e = max(s, min(max(startOffset, endOffset), ctx.windowUtf16Length))
        if s == e { return caretRect(for: s, in: ctx) }
        let selS = ctx.clampToWindow(ctx.selectionUtf16Start)
        let selE = max(selS, ctx.clampToWindow(ctx.selectionUtf16End))
        if s == selS && e == selE, let firstSel = ctx.selectionRects.first { return firstSel.cgRect }
        let covered = ctx.glyphRects.filter { $0.utf16End > s && $0.utf16Start < e }
        if let first = covered.first {
            let lineY = CGFloat(first.y), tol = max(2.0, CGFloat(first.height) * 0.45)
            return covered.filter { abs(CGFloat($0.y) - lineY) <= tol }
                .reduce(first.cgRect) { $0.union($1.cgRect) }
        }
        let r0 = caretRect(for: s, in: ctx), r1 = caretRect(for: e, in: ctx)
        if abs(r0.minY - r1.minY) <= max(2.0, r0.height * 0.5) {
            return CGRect(x: min(r0.minX, r1.minX), y: r0.minY, width: max(2.0, abs(r1.minX - r0.minX)), height: r0.height)
        }
        return r0
    }
}
