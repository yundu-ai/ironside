package ai.yundu.ironside

import android.app.Activity
import android.os.Bundle
import android.view.MotionEvent
import android.view.Surface
import android.view.SurfaceHolder
import android.view.SurfaceView

/**
 * Ironside Android 最小薄壳模板：仅向 Rust AppController（经 JNI）转发生命周期、ANativeWindow 与单指触摸。
 */
class IronsideActivity : Activity(), SurfaceHolder.Callback {
    private var appHandle: Long = 0L

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        appHandle = nativeCreateTodo()

        val surfaceView = SurfaceView(this)
        surfaceView.holder.addCallback(this)
        setContentView(surfaceView)
    }

    override fun surfaceCreated(holder: SurfaceHolder) {
        val density = resources.displayMetrics.density
        val frame = holder.surfaceFrame
        nativeAttachSurface(appHandle, holder.surface, frame.width(), frame.height(), density)
        nativeRenderFrame(appHandle)
    }

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
        val density = resources.displayMetrics.density
        nativeResize(appHandle, width, height, density)
        nativeRenderFrame(appHandle)
    }

    override fun surfaceDestroyed(holder: SurfaceHolder) {
        nativeDetachSurface(appHandle)
    }

    override fun onTouchEvent(event: MotionEvent): Boolean {
        nativeOnTouch(appHandle, event.actionMasked, event.x, event.y)
        nativeRenderFrame(appHandle)
        return true
    }

    override fun onDestroy() {
        super.onDestroy()
        if (appHandle != 0L) {
            nativeDestroy(appHandle)
            appHandle = 0L
        }
    }

    private external fun nativeCreateTodo(): Long
    private external fun nativeAttachSurface(handle: Long, surface: Surface, w: Int, h: Int, scale: Float)
    private external fun nativeResize(handle: Long, w: Int, h: Int, scale: Float)
    private external fun nativeOnTouch(handle: Long, actionMasked: Int, x: Float, y: Float)
    private external fun nativeRenderFrame(handle: Long)
    private external fun nativeDetachSurface(handle: Long)
    private external fun nativeDestroy(handle: Long)

    companion object {
        init {
            System.loadLibrary("ironside_ui")
        }
    }
}
