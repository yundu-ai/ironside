package ai.yundu.ironside

import android.content.Context
import android.text.InputType
import android.view.KeyEvent
import android.view.SurfaceView
import android.view.accessibility.AccessibilityNodeProvider
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.ExtractedText
import android.view.inputmethod.ExtractedTextRequest
import android.view.inputmethod.InputConnection

data class IronsideImeContext(
    val textBefore: String,
    val textAfter: String,
    val selectedText: String?,
    val composingText: String?,
    val windowStartUtf16: Int,
    val cursorUtf16Offset: Int,
    val selectionUtf16Start: Int,
    val selectionUtf16End: Int,
    val composingUtf16Start: Int?,
    val composingUtf16End: Int?,
) {
    val fullText: String get() = textBefore + textAfter

    fun clampToWindowOffset(documentUtf16Offset: Int): Int {
        val maxLen = fullText.length
        return (documentUtf16Offset - windowStartUtf16).coerceIn(0, maxLen)
    }
}

/**
 * Custom `SurfaceView` hosting the GPU surface while bridging Android's IME `InputConnection`
 * (`setComposingText` / `commitText` / `finishComposingText`) and TalkBack `AccessibilityNodeProvider`.
 */
class IronsideSurfaceView(
    context: Context,
    private val activity: IronsideActivity,
) : SurfaceView(context) {

    private val a11yProvider = IronsideAccessibilityProvider(
        hostView = this,
        exportSnapshotJson = { activity.exportA11ySnapshotJson() },
        dispatchActionJson = { json -> activity.dispatchA11yActionJson(json) },
        onDidDispatchAction = { activity.renderAndSyncA11y() },
    )

    init {
        isFocusable = true
        isFocusableInTouchMode = true
        importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_YES
    }

    fun refreshAccessibilityTree() {
        a11yProvider.refreshSnapshot(notifyChange = true)
    }

    override fun getAccessibilityNodeProvider(): AccessibilityNodeProvider = a11yProvider

    override fun onCheckIsTextEditor(): Boolean = true

    override fun onCreateInputConnection(outAttrs: EditorInfo): InputConnection {
        outAttrs.inputType = InputType.TYPE_CLASS_TEXT
        outAttrs.imeOptions = EditorInfo.IME_FLAG_NO_EXTRACT_UI or EditorInfo.IME_ACTION_DONE
        return IronsideInputConnection(this, activity)
    }

    private class IronsideInputConnection(
        targetView: IronsideSurfaceView,
        private val activity: IronsideActivity,
    ) : BaseInputConnection(targetView, false) {

        override fun getTextBeforeCursor(n: Int, flags: Int): CharSequence? {
            if (n <= 0) return ""
            return activity.queryImeTextContext(n, 0)?.textBefore ?: ""
        }

        override fun getTextAfterCursor(n: Int, flags: Int): CharSequence? {
            if (n <= 0) return ""
            return activity.queryImeTextContext(0, n)?.textAfter ?: ""
        }

        override fun getSelectedText(flags: Int): CharSequence? {
            return activity.queryImeTextContext(0, 0)
                ?.selectedText
                ?.takeIf { it.isNotEmpty() }
        }

        override fun getExtractedText(request: ExtractedTextRequest?, flags: Int): ExtractedText? {
            val maxChars = request?.hintMaxChars?.takeIf { it > 0 } ?: 1024
            val ctx = activity.queryImeTextContext(maxChars, maxChars) ?: return null
            val fullText = ctx.fullText
            val localSelStart = ctx.clampToWindowOffset(ctx.selectionUtf16Start)
            val localSelEnd = ctx.clampToWindowOffset(ctx.selectionUtf16End)
                .coerceAtLeast(localSelStart)
            return ExtractedText().apply {
                text = fullText
                startOffset = ctx.windowStartUtf16
                partialStartOffset = -1
                partialEndOffset = -1
                selectionStart = localSelStart
                selectionEnd = localSelEnd
                this.flags = if (fullText.contains('\n')) 0 else ExtractedText.FLAG_SINGLE_LINE
            }
        }

        override fun setComposingText(text: CharSequence?, newCursorPosition: Int): Boolean {
            val preedit = text?.toString() ?: ""
            val byteLen = preedit.toByteArray(Charsets.UTF_8).size
            val cursor = if (newCursorPosition > 0) byteLen else 0
            activity.updateImePreedit(preedit, cursor, cursor)
            return true
        }

        override fun commitText(text: CharSequence?, newCursorPosition: Int): Boolean {
            val committed = text?.toString() ?: ""
            activity.updateImePreedit("", -1, -1)
            if (committed == "\n" || committed == "\r") {
                activity.dispatchSubmit()
            } else if (committed.isNotEmpty()) {
                activity.commitImeText(committed)
            }
            return true
        }

        override fun finishComposingText(): Boolean {
            activity.updateImePreedit("", -1, -1)
            return true
        }

        override fun deleteSurroundingText(beforeLength: Int, afterLength: Int): Boolean {
            if (beforeLength <= 0) {
                return afterLength <= 0
            }
            repeat(beforeLength) {
                activity.dispatchBackspace()
            }
            return true
        }

        override fun performEditorAction(editorAction: Int): Boolean {
            activity.dispatchSubmit()
            return true
        }

        override fun sendKeyEvent(event: KeyEvent): Boolean {
            if (event.action == KeyEvent.ACTION_DOWN) {
                when (event.keyCode) {
                    KeyEvent.KEYCODE_DEL -> {
                        activity.dispatchBackspace()
                        return true
                    }
                    KeyEvent.KEYCODE_ENTER, KeyEvent.KEYCODE_NUMPAD_ENTER -> {
                        activity.dispatchSubmit()
                        return true
                    }
                    KeyEvent.KEYCODE_TAB -> {
                        activity.dispatchSpecialKey(3)
                        return true
                    }
                    KeyEvent.KEYCODE_ESCAPE -> {
                        activity.dispatchSpecialKey(4)
                        return true
                    }
                    else -> {
                        val unicode = event.unicodeChar
                        if (unicode > 0) {
                            activity.commitImeText(String(Character.toChars(unicode)))
                            return true
                        }
                    }
                }
            }
            return super.sendKeyEvent(event)
        }
    }
}
