package ai.yundu.ironside

import android.app.Activity
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.view.MotionEvent
import android.view.Surface
import android.view.SurfaceHolder
import android.view.SurfaceView

class IronsideActivity : Activity(), SurfaceHolder.Callback {
    private val mainHandler = Handler(Looper.getMainLooper())
    private var appHandle: Long = 0L

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        appHandle = nativeCreateTodoKernel()
        if (appHandle != 0L) {
            nativeRegisterRedrawCallback(appHandle, this)
        }

        val surfaceView = SurfaceView(this)
        surfaceView.holder.addCallback(this)
        setContentView(surfaceView)
    }

    override fun surfaceCreated(holder: SurfaceHolder) {
        if (appHandle == 0L) return
        val density = resources.displayMetrics.density
        val frame = holder.surfaceFrame
        nativeAttachSurface(appHandle, holder.surface, frame.width(), frame.height(), density)
        nativeSyncAndRender(appHandle)
    }

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
        if (appHandle == 0L) return
        val density = resources.displayMetrics.density
        nativeResize(appHandle, width, height, density)
        nativeSyncAndRender(appHandle)
    }

    override fun surfaceDestroyed(holder: SurfaceHolder) {
        if (appHandle == 0L) return
        // Clears focus, releases active EditLeases, and drops the GPU surface while keeping KernelHandle alive.
        nativeOnBackground(appHandle)
    }

    override fun onTouchEvent(event: MotionEvent): Boolean {
        if (appHandle == 0L) return false
        nativeOnTouch(appHandle, event.actionMasked, event.x, event.y)
        nativeSyncAndRender(appHandle)
        return true
    }

    /** Called by the soft keyboard / InputConnection bridge when UTF-8 text is committed. */
    fun commitImeText(text: String) {
        if (appHandle == 0L) return
        nativeOnTextInput(appHandle, text)
        nativeSyncAndRender(appHandle)
    }

    fun dispatchBackspace() {
        if (appHandle == 0L) return
        nativeOnBackspace(appHandle)
        nativeSyncAndRender(appHandle)
    }

    fun dispatchSubmit() {
        if (appHandle == 0L) return
        nativeOnSubmit(appHandle)
        nativeSyncAndRender(appHandle)
    }

    fun queryPendingApprovalsJson(): String? {
        if (appHandle == 0L) return null
        return nativePendingApprovalsJson(appHandle)
    }

    fun submitApprovalDecision(approvalId: Long, approve: Boolean, reason: String = ""): Int {
        if (appHandle == 0L) return -1
        val rc = nativeDecideApproval(appHandle, approvalId, approve, reason)
        nativeSyncAndRender(appHandle)
        return rc
    }

    /**
     * Invoked from the JNI bridge when the `ironside-agent-kernel` worker thread requests a redraw.
     * MUST stay non-blocking: posts onto Android's main Looper and never re-enters JNI synchronously.
     */
    @Suppress("unused")
    fun onKernelRedrawRequested() {
        mainHandler.post {
            if (!isDestroyed && appHandle != 0L) {
                nativeSyncAndRender(appHandle)
            }
        }
    }

    override fun onDestroy() {
        super.onDestroy()
        if (appHandle != 0L) {
            nativeClearRedrawCallback(appHandle)
            nativeDestroy(appHandle)
            appHandle = 0L
        }
    }

    private external fun nativeCreateTodoKernel(): Long
    private external fun nativeRegisterRedrawCallback(handle: Long, activity: IronsideActivity)
    private external fun nativeClearRedrawCallback(handle: Long)
    private external fun nativeAttachSurface(handle: Long, surface: Surface, w: Int, h: Int, scale: Float)
    private external fun nativeResize(handle: Long, w: Int, h: Int, scale: Float)
    private external fun nativeOnTouch(handle: Long, actionMasked: Int, x: Float, y: Float)
    private external fun nativeOnTextInput(handle: Long, text: String): Int
    private external fun nativeOnBackspace(handle: Long): Int
    private external fun nativeOnSubmit(handle: Long): Int
    private external fun nativeOnKeySpecial(handle: Long, keyCode: Int): Int
    private external fun nativeSyncAndRender(handle: Long): Int
    private external fun nativeRevision(handle: Long): Long
    private external fun nativePendingApprovalsJson(handle: Long): String?
    private external fun nativeDecideApproval(handle: Long, approvalId: Long, approve: Boolean, reason: String): Int
    private external fun nativeOnBackground(handle: Long)
    private external fun nativeDestroy(handle: Long)

    companion object {
        init {
            System.loadLibrary("ironside_ui")
        }
    }
}
