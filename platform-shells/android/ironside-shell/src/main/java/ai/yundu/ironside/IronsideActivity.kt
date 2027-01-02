package ai.yundu.ironside

import ai.yundu.ironside.generated.IronsideControlPlaneNative
import android.app.Activity
import android.content.Intent
import android.content.res.Configuration
import android.net.Uri
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.view.Choreographer
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.Surface
import android.view.SurfaceHolder
import android.view.ViewGroup
import android.view.Window
import android.view.WindowInsets
import android.widget.FrameLayout
import org.json.JSONArray
import org.json.JSONObject

open class IronsideActivity : Activity(), SurfaceHolder.Callback, Choreographer.FrameCallback {
    private val mainHandler = Handler(Looper.getMainLooper())
    private val imeSync = IronsideImeSyncController()
    private var appHandle: Long = 0L
    private lateinit var rootContainer: FrameLayout
    private lateinit var surfaceView: IronsideSurfaceView
    lateinit var osCapabilities: IronsideOsCapabilitiesBridge
        private set
    lateinit var nativeIslandHost: IronsideNativeIslandHost
        private set
    private var surfaceActive: Boolean = false
    private var choreographerScheduled: Boolean = false
    private var lastSafeAreaLogical: FloatArray = floatArrayOf(0f, 0f, 0f, 0f)
    private var previewUriHandler: ((String) -> Unit)? = null
    private var previewDisconnectHandler: (() -> Unit)? = null
    private var previewStatusBanner: android.widget.TextView? = null

    /**
     * Optional named business app factory registered via Rust `register_mobile_app_factory`.
     * Defaults to the `EXTRA_REGISTERED_APP_NAME` intent extra; if unset or unregistered,
     * startup falls back to `register_default_mobile_app_factory` and finally demo `TodoKernel`.
     */
    protected open fun registeredAppName(): String? =
        intent?.getStringExtra(EXTRA_REGISTERED_APP_NAME)

    private fun createAppHandle(): Long {
        val appName = registeredAppName()
        if (!appName.isNullOrEmpty()) {
            val named = IronsideControlPlaneNative.nativeCreateRegistered(appName)
            if (named != 0L) return named
        }
        val defaultRegistered = IronsideControlPlaneNative.nativeCreateDefaultRegistered()
        if (defaultRegistered != 0L) return defaultRegistered
        return IronsideControlPlaneNative.nativeCreateTodoKernel()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        requestWindowFeature(Window.FEATURE_NO_TITLE)
        super.onCreate(savedInstanceState)
        osCapabilities = IronsideOsCapabilitiesBridge(this)
        appHandle = createAppHandle()
        if (appHandle != 0L) {
            nativeRegisterOsCapabilityHandler(appHandle, this)
            nativeRegisterRedrawCallback(appHandle, this)
            nativeRegisterHapticCallback(appHandle, this)
            syncColorScheme(resources.configuration)
        }

        rootContainer = FrameLayout(this)
        surfaceView = IronsideSurfaceView(this, this)
        surfaceView.holder.addCallback(this)
        surfaceView.setOnApplyWindowInsetsListener { view, insets ->
            applyWindowInsets(insets)
            view.onApplyWindowInsets(insets)
        }
        rootContainer.addView(
            surfaceView,
            FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT,
            ),
        )
        nativeIslandHost = IronsideNativeIslandHost(
            container = rootContainer,
            onFocusChanged = { _, _ -> },
            onDidDispatchControlEvent = { renderAndSyncA11y() },
        )
        nativeIslandHost.attachHandle(appHandle)
        setContentView(rootContainer)
        surfaceView.requestApplyInsets()
        IronsideActivityDelegates.tryAttachDebugPreviewIfAvailable(this)
        intent?.data?.let { handleIncomingUri(it) }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        intent.data?.let { handleIncomingUri(it) }
    }

    /** Deep Link / Universal Link intake hook for `onCreate` and `onNewIntent`. */
    fun handleIncomingUri(uri: Uri) {
        val raw = uri.toString()
        if (raw.startsWith("ironside-dev://")) {
            previewUriHandler?.invoke(raw)
            return
        }
        osCapabilities.enqueueIncomingUri(uri)
        if (surfaceActive) {
            renderAndSyncA11y()
        }
    }

    /** Native 8-domain OS capability executor entry invoked synchronously from JNI callback. */
    @Suppress("unused")
    fun executeNativeOsCapabilityJson(requestJson: String): String =
        osCapabilities.executeNativeRequestJson(this, requestJson)

    /** Registers debug-only preview handlers (used by `src/debug/.../IronsidePreviewClient`). */
    fun registerPreviewHooks(
        onPreviewUri: (String) -> Unit,
        onDisconnect: () -> Unit,
        onControlEvent: (String) -> Unit,
    ) {
        previewUriHandler = onPreviewUri
        previewDisconnectHandler = onDisconnect
        nativeIslandHost.onControlEventJson = onControlEvent
    }

    /** Captures viewport metrics JSON for Debug Live Preview `hello` / `viewport_changed`. */
    fun capturePreviewViewportJson(): JSONObject =
        IronsideActivityDelegates.capturePreviewViewportJson(this, rootContainer, lastSafeAreaLogical)

    /** Returns the active native `IronsideAppHandle` pointer (0 when detached). */
    fun currentAppHandle(): Long = appHandle

    /**
     * Fail-Loud guard for Android Debug Live Preview (ADR-0053): Android does not yet wire a
     * native `preview-client` remote `RenderScene` decoder, so any unexpected frame delivery
     * fails loudly, disconnects, and displays an explicit error banner instead of repainting.
     */
    fun applyPreviewSceneJson(wrappedSceneJson: String) {
        if (!IronsideActivityDelegates.isDebuggableBuild(this) || wrappedSceneJson.isEmpty()) return
        val msg = "Preview Error (renderer_capability_missing): Android Live Preview remote scene rendering is gated (ADR-0053)"
        android.util.Log.e("IronsidePreview", msg)
        mainHandler.post {
            previewDisconnectHandler?.invoke()
            showPreviewStatusBanner(msg)
        }
    }

    /** Displays or clears a visible top status/error banner for Debug Live Preview diagnostics. */
    fun showPreviewStatusBanner(message: String?) {
        if (!message.isNullOrEmpty()) {
            android.util.Log.e("IronsidePreview", message)
        }
        mainHandler.post {
            if (isDestroyed || !::rootContainer.isInitialized) return@post
            if (message.isNullOrEmpty()) {
                previewStatusBanner?.visibility = android.view.View.GONE
                return@post
            }
            val banner = previewStatusBanner ?: android.widget.TextView(this).apply {
                setTextColor(android.graphics.Color.WHITE)
                setBackgroundColor(android.graphics.Color.argb(220, 176, 28, 36))
                textSize = 12f
                val pad = (12 * resources.displayMetrics.density).toInt()
                setPadding(pad, pad / 2, pad, pad / 2)
                val lp = FrameLayout.LayoutParams(
                    FrameLayout.LayoutParams.MATCH_PARENT,
                    FrameLayout.LayoutParams.WRAP_CONTENT,
                    android.view.Gravity.TOP,
                )
                rootContainer.addView(this, lp)
                previewStatusBanner = this
            }
            banner.text = message
            banner.visibility = android.view.View.VISIBLE
            banner.bringToFront()
        }
    }

    /** Applies filtered remote `.native()` controls from Debug Live Preview on the UI thread. */
    fun applyPreviewNativeControls(controls: JSONArray) {
        mainHandler.post {
            if (!isDestroyed && ::nativeIslandHost.isInitialized) {
                nativeIslandHost.syncFromJsonArray(controls) { _, _ -> true }
            }
        }
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        syncColorScheme(newConfig)
    }

    private fun syncColorScheme(config: Configuration) {
        if (appHandle == 0L) return
        val isDark = (config.uiMode and Configuration.UI_MODE_NIGHT_MASK) ==
            Configuration.UI_MODE_NIGHT_YES
        window?.decorView?.setBackgroundColor(
            if (isDark) 0xFF12161E.toInt() else 0xFFF5F7FA.toInt()
        )
        if (IronsideControlPlaneNative.nativeSetSystemColorScheme(appHandle, isDark) == 1 && surfaceActive) {
            renderAndSyncA11y()
        }
    }

    private fun applyWindowInsets(insets: WindowInsets) {
        if (appHandle == 0L) return
        val parsed = IronsideActivityDelegates.extractWindowInsets(insets, resources.displayMetrics.density)
        lastSafeAreaLogical = parsed.safeAreaLogical
        nativeSetSafeAreaInsets(
            appHandle,
            lastSafeAreaLogical[0],
            lastSafeAreaLogical[1],
            lastSafeAreaLogical[2],
            lastSafeAreaLogical[3],
        )
        nativeSetSoftKeyboardHeight(appHandle, parsed.imeBottomLogical)
        if (surfaceActive) {
            renderAndSyncA11y()
        }
    }

    override fun surfaceCreated(holder: SurfaceHolder) {
        if (appHandle == 0L) return
        val density = resources.displayMetrics.density
        val frame = holder.surfaceFrame
        if (nativeAttachSurface(appHandle, holder.surface, frame.width(), frame.height(), density) == 0) {
            surfaceActive = true
            renderAndSyncA11y()
            scheduleFrameTickIfNeeded()
        }
    }

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
        if (appHandle == 0L) return
        val density = resources.displayMetrics.density
        nativeResize(appHandle, width, height, density)
        renderAndSyncA11y()
        scheduleFrameTickIfNeeded()
    }

    override fun surfaceDestroyed(holder: SurfaceHolder) {
        surfaceActive = false
        stopFrameTicks()
        if (::nativeIslandHost.isInitialized) {
            nativeIslandHost.suspendBackground()
        }
        if (appHandle == 0L) return
        // Clears focus, releases active EditLeases, and drops the GPU surface while keeping KernelHandle alive.
        nativeOnBackground(appHandle)
    }

    override fun onTouchEvent(event: MotionEvent): Boolean {
        if (appHandle == 0L) return false
        if (event.actionMasked == MotionEvent.ACTION_DOWN) {
            if (::nativeIslandHost.isInitialized) {
                nativeIslandHost.onGpuSurfaceTouch()
            }
            if (::surfaceView.isInitialized) {
                surfaceView.requestFocus()
            }
        }
        val dirty = IronsideActivityDelegates.dispatchMotionEvent(
            event = event,
            onSingleTouch = { action, x, y, ts -> nativeOnTouchAt(appHandle, action, x, y, ts) == 1 },
            onMultiTouch = { pid, action, x, y, ts -> nativeOnMultiTouch(appHandle, pid, action, x, y, ts) == 1 },
        )
        if (dirty && surfaceActive) {
            renderAndSyncA11y()
        }
        scheduleFrameTickIfNeeded()
        return true
    }

    override fun doFrame(frameTimeNanos: Long) {
        choreographerScheduled = false
        if (!surfaceActive || appHandle == 0L) return
        val nowMs = frameTimeNanos / 1_000_000L
        if (nativeAdvanceTime(appHandle, nowMs) == 1) {
            renderAndSyncA11y()
        }
        scheduleFrameTickIfNeeded()
    }

    private fun scheduleFrameTickIfNeeded() {
        if (!surfaceActive || appHandle == 0L || choreographerScheduled) return
        if (nativeNextDeadlineMs(appHandle) >= 0L) {
            choreographerScheduled = true
            Choreographer.getInstance().postFrameCallback(this)
        }
    }

    private fun stopFrameTicks() {
        if (choreographerScheduled) {
            Choreographer.getInstance().removeFrameCallback(this)
            choreographerScheduled = false
        }
    }

    fun renderAndSyncA11y() {
        if (appHandle == 0L) return
        if (surfaceActive) {
            nativeSyncAndRender(appHandle)
        }
        if (::nativeIslandHost.isInitialized) {
            nativeIslandHost.syncFromEngine(appHandle)
        }
        if (::surfaceView.isInitialized) {
            imeSync.syncSoftKeyboardVisibility(this, surfaceView, nativeSoftKeyboardVisible(appHandle))
            imeSync.syncSelectionAndAnchor(
                context = this,
                surfaceView = surfaceView,
                density = resources.displayMetrics.density,
                queryContext = { queryImeTextContext(0, 0) },
                queryCaretRect = { queryImeCaretRect() },
            )
            surfaceView.refreshAccessibilityTree()
        }
    }

    fun queryImeCaretRect(): FloatArray? {
        if (appHandle == 0L) return null
        return IronsideControlPlaneNative.nativeImeCaretRect(appHandle)
    }

    fun queryImeTextContext(maxBeforeChars: Int, maxAfterChars: Int): IronsideImeContext? {
        if (appHandle == 0L) return null
        val raw = IronsideControlPlaneNative.nativeImeTextContext(
            appHandle,
            maxBeforeChars.coerceAtLeast(0),
            maxAfterChars.coerceAtLeast(0),
        )
        return imeSync.parseImeTextContext(raw)
    }

    /** Called by the soft keyboard / InputConnection bridge when UTF-8 text is committed. */
    fun commitImeText(text: String) {
        if (appHandle == 0L) return
        IronsideControlPlaneNative.nativeTextInput(appHandle, text)
        renderAndSyncA11y()
    }

    /** Called by `InputConnection.setComposingText` for active CJK/Latin IME preedit spans. */
    fun updateImePreedit(text: String, cursorStart: Int = -1, cursorEnd: Int = -1) {
        if (appHandle == 0L) return
        IronsideControlPlaneNative.nativeOnImePreedit(appHandle, text, cursorStart, cursorEnd)
        renderAndSyncA11y()
    }

    fun dispatchBackspace() {
        if (appHandle == 0L) return
        IronsideControlPlaneNative.nativeBackspace(appHandle)
        renderAndSyncA11y()
    }

    fun dispatchSubmit() {
        if (appHandle == 0L) return
        IronsideControlPlaneNative.nativeSubmit(appHandle)
        renderAndSyncA11y()
    }

    fun dispatchSpecialKey(keyCode: Int) {
        if (appHandle == 0L) return
        IronsideControlPlaneNative.nativeOnKeySpecial(appHandle, keyCode)
        renderAndSyncA11y()
    }

    fun exportA11ySnapshotJson(): String? {
        if (appHandle == 0L) return null
        return IronsideControlPlaneNative.nativeExportA11ySnapshot(appHandle)
    }

    fun dispatchA11yActionJson(actionJson: String): Int {
        if (appHandle == 0L) return -1
        return IronsideControlPlaneNative.nativeDispatchA11yActionJson(appHandle, actionJson)
    }

    fun queryPendingApprovalsJson(): String? {
        if (appHandle == 0L) return null
        return IronsideControlPlaneNative.nativePendingApprovals(appHandle)
    }

    fun submitApprovalDecision(approvalId: Long, approve: Boolean, reason: String = ""): Int {
        if (appHandle == 0L) return -1
        val rc = IronsideControlPlaneNative.nativeDecideApproval(appHandle, approvalId, approve, reason)
        renderAndSyncA11y()
        return rc
    }

    /**
     * Invoked from the JNI bridge when the `ironside-agent-kernel` worker thread requests a redraw.
     * MUST stay non-blocking: posts onto Android's main Looper and never re-enters JNI synchronously.
     */
    @Suppress("unused")
    fun onKernelRedrawRequested() {
        mainHandler.post {
            if (!isDestroyed && surfaceActive && appHandle != 0L) {
                renderAndSyncA11y()
                scheduleFrameTickIfNeeded()
            }
        }
    }

    /** Invoked from JNI when Rust triggers platform haptic feedback (`0..=6`). */
    @Suppress("unused")
    fun onHapticRequested(kindCode: Int) {
        mainHandler.post {
            if (isDestroyed || !::surfaceView.isInitialized) return@post
            val feedback = when (kindCode) {
                2 -> HapticFeedbackConstants.LONG_PRESS
                3 -> HapticFeedbackConstants.CLOCK_TICK
                else -> HapticFeedbackConstants.KEYBOARD_TAP
            }
            surfaceView.performHapticFeedback(feedback)
        }
    }

    override fun onDestroy() {
        super.onDestroy()
        previewDisconnectHandler?.invoke()
        surfaceActive = false
        stopFrameTicks()
        if (::nativeIslandHost.isInitialized) {
            nativeIslandHost.unmountAll()
        }
        if (appHandle != 0L) {
            nativeClearOsCapabilityHandler(appHandle)
            nativeClearRedrawCallback(appHandle)
            nativeClearHapticCallback(appHandle)
            nativeDestroy(appHandle)
            appHandle = 0L
        }
    }

    // Layer A hot-path zero-allocation C-ABI JNI entries (`platform-shells/android/jni/ironside_jni*.c`)
    private external fun nativeRegisterOsCapabilityHandler(handle: Long, activity: IronsideActivity): Int
    private external fun nativeClearOsCapabilityHandler(handle: Long): Int
    private external fun nativeRegisterRedrawCallback(handle: Long, activity: IronsideActivity)
    private external fun nativeClearRedrawCallback(handle: Long)
    private external fun nativeRegisterHapticCallback(handle: Long, activity: IronsideActivity)
    private external fun nativeClearHapticCallback(handle: Long)
    private external fun nativeAttachSurface(handle: Long, surface: Surface, w: Int, h: Int, scale: Float): Int
    private external fun nativeResize(handle: Long, w: Int, h: Int, scale: Float)
    private external fun nativeOnTouch(handle: Long, actionMasked: Int, x: Float, y: Float): Int
    private external fun nativeOnTouchAt(handle: Long, actionMasked: Int, x: Float, y: Float, timestampMs: Long): Int
    private external fun nativeOnMultiTouch(
        handle: Long,
        pointerId: Long,
        actionMasked: Int,
        x: Float,
        y: Float,
        timestampMs: Long
    ): Int
    private external fun nativeSetSafeAreaInsets(
        handle: Long,
        top: Float,
        right: Float,
        bottom: Float,
        left: Float
    ): Int
    private external fun nativeSetSoftKeyboardHeight(handle: Long, logicalHeight: Float): Float
    private external fun nativeSoftKeyboardVisible(handle: Long): Boolean
    private external fun nativeAdvanceTime(handle: Long, nowMs: Long): Int
    private external fun nativeNextDeadlineMs(handle: Long): Long
    private external fun nativeOrientation(handle: Long): Int
    private external fun nativeOverscrollY(handle: Long): Float
    private external fun nativeSyncAndRender(handle: Long): Int
    private external fun nativeOnBackground(handle: Long)
    private external fun nativeDestroy(handle: Long)

    companion object {
        const val EXTRA_REGISTERED_APP_NAME = "ai.yundu.ironside.REGISTERED_APP_NAME"

        init {
            System.loadLibrary("ironside_ui")
            System.loadLibrary("ironside_jni")
        }
    }
}
