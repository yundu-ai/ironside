package ai.yundu.ironside

import android.content.Context
import android.graphics.Matrix
import android.view.inputmethod.CursorAnchorInfo
import android.view.inputmethod.InputMethodManager
import org.json.JSONObject

/**
 * Synchronizes Android soft-keyboard visibility, IME selection range, and `CursorAnchorInfo`
 * caret coordinates for `IronsideActivity` without polluting the main lifecycle class.
 */
internal class IronsideImeSyncController {
    private var lastSoftKeyboardVisible: Boolean = false
    private var lastImeSelectionKey: String = ""
    private var lastImeCursorAnchorKey: String = ""

    fun parseImeTextContext(rawJson: String?): IronsideImeContext? {
        if (rawJson == null) return null
        return try {
            val obj = JSONObject(rawJson)
            IronsideImeContext(
                textBefore = obj.optString("text_before", ""),
                textAfter = obj.optString("text_after", ""),
                selectedText = if (obj.isNull("selected_text")) null else obj.optString("selected_text"),
                composingText = if (obj.isNull("composing_text")) null else obj.optString("composing_text"),
                windowStartUtf16 = obj.optInt("window_start_utf16", 0),
                cursorUtf16Offset = obj.optInt("cursor_utf16_offset", 0),
                selectionUtf16Start = obj.optInt("selection_utf16_start", 0),
                selectionUtf16End = obj.optInt("selection_utf16_end", 0),
                composingUtf16Start = if (obj.isNull("composing_utf16_start")) null else obj.optInt("composing_utf16_start"),
                composingUtf16End = if (obj.isNull("composing_utf16_end")) null else obj.optInt("composing_utf16_end"),
            )
        } catch (_: Exception) {
            null
        }
    }

    fun syncSoftKeyboardVisibility(
        context: Context,
        surfaceView: IronsideSurfaceView,
        visible: Boolean,
    ) {
        if (visible == lastSoftKeyboardVisible) return
        lastSoftKeyboardVisible = visible
        lastImeSelectionKey = ""
        lastImeCursorAnchorKey = ""
        val imm = context.getSystemService(Context.INPUT_METHOD_SERVICE) as? InputMethodManager ?: return
        if (visible) {
            surfaceView.requestFocus()
            imm.showSoftInput(surfaceView, InputMethodManager.SHOW_IMPLICIT)
        } else {
            imm.hideSoftInputFromWindow(surfaceView.windowToken, 0)
        }
    }

    fun syncSelectionAndAnchor(
        context: Context,
        surfaceView: IronsideSurfaceView,
        density: Float,
        queryContext: () -> IronsideImeContext?,
        queryCaretRect: () -> FloatArray?,
    ) {
        if (!lastSoftKeyboardVisible) return
        val imm = context.getSystemService(Context.INPUT_METHOD_SERVICE) as? InputMethodManager ?: return
        val ctx = queryContext() ?: return
        val compStart = if (
            ctx.composingUtf16Start != null &&
            ctx.composingUtf16End != null &&
            ctx.composingUtf16End > ctx.composingUtf16Start
        ) {
            ctx.composingUtf16Start
        } else {
            -1
        }
        val compEnd = if (compStart >= 0) ctx.composingUtf16End!! else -1

        val selKey = "${ctx.selectionUtf16Start}:${ctx.selectionUtf16End}:$compStart:$compEnd"
        if (selKey != lastImeSelectionKey) {
            lastImeSelectionKey = selKey
            imm.updateSelection(
                surfaceView,
                ctx.selectionUtf16Start,
                ctx.selectionUtf16End,
                compStart,
                compEnd,
            )
        }

        val caretRect = queryCaretRect()
        if (caretRect != null && caretRect.size >= 4) {
            val safeDensity = density.coerceAtLeast(1.0f)
            val xPx = caretRect[0] * safeDensity
            val topPx = caretRect[1] * safeDensity
            val bottomPx = topPx + caretRect[3].coerceAtLeast(1.0f) * safeDensity
            val loc = IntArray(2)
            surfaceView.getLocationOnScreen(loc)
            val anchorKey =
                "$selKey:${loc[0]}:${loc[1]}:${xPx.toInt()}:${topPx.toInt()}:${bottomPx.toInt()}"
            if (anchorKey != lastImeCursorAnchorKey) {
                lastImeCursorAnchorKey = anchorKey
                val matrix = Matrix().apply {
                    setTranslate(loc[0].toFloat(), loc[1].toFloat())
                }
                val builder = CursorAnchorInfo.Builder()
                    .setMatrix(matrix)
                    .setSelectionRange(ctx.selectionUtf16Start, ctx.selectionUtf16End)
                    .setInsertionMarkerLocation(
                        xPx,
                        topPx,
                        bottomPx,
                        bottomPx,
                        CursorAnchorInfo.FLAG_HAS_VISIBLE_REGION,
                    )
                if (compStart >= 0 && !ctx.composingText.isNullOrEmpty()) {
                    builder.setComposingText(compStart, ctx.composingText)
                }
                imm.updateCursorAnchorInfo(surfaceView, builder.build())
            }
        }
    }
}
