package ai.yundu.ironside

import android.content.pm.ApplicationInfo
import android.content.res.Configuration
import android.os.Build
import android.view.MotionEvent
import android.view.View
import android.view.WindowInsets
import org.json.JSONArray
import org.json.JSONObject

/**
 * Pure helper delegates for `IronsideActivity`: window insets extraction, multi-touch routing,
 * debug-only live preview discovery, and viewport telemetry JSON capture.
 */
internal object IronsideActivityDelegates {
    data class ParsedWindowInsets(
        val safeAreaLogical: FloatArray,
        val imeBottomLogical: Float,
    )

    @Suppress("DEPRECATION")
    fun extractWindowInsets(insets: WindowInsets, density: Float): ParsedWindowInsets {
        val safeDensity = density.coerceAtLeast(1.0f)
        val topPx: Int
        val rightPx: Int
        val bottomPx: Int
        val leftPx: Int
        val imeBottomPx: Int

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            val safe = insets.getInsets(
                WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout()
            )
            topPx = safe.top
            rightPx = safe.right
            bottomPx = safe.bottom
            leftPx = safe.left
            imeBottomPx = insets.getInsets(WindowInsets.Type.ime()).bottom
        } else {
            topPx = insets.systemWindowInsetTop
            rightPx = insets.systemWindowInsetRight
            bottomPx = insets.systemWindowInsetBottom
            leftPx = insets.systemWindowInsetLeft
            imeBottomPx = 0
        }

        return ParsedWindowInsets(
            safeAreaLogical = floatArrayOf(
                topPx / safeDensity,
                rightPx / safeDensity,
                bottomPx / safeDensity,
                leftPx / safeDensity,
            ),
            imeBottomLogical = imeBottomPx / safeDensity,
        )
    }

    fun dispatchMotionEvent(
        event: MotionEvent,
        onSingleTouch: (action: Int, x: Float, y: Float, tsMs: Long) -> Boolean,
        onMultiTouch: (pointerId: Long, action: Int, x: Float, y: Float, tsMs: Long) -> Boolean,
    ): Boolean {
        val action = event.actionMasked
        val timestampMs = event.eventTime
        var dirty = false
        when (action) {
            MotionEvent.ACTION_POINTER_DOWN, MotionEvent.ACTION_POINTER_UP -> {
                val idx = event.actionIndex
                dirty = onMultiTouch(
                    event.getPointerId(idx).toLong(),
                    action,
                    event.getX(idx),
                    event.getY(idx),
                    timestampMs,
                )
            }
            MotionEvent.ACTION_MOVE -> {
                if (event.pointerCount <= 1) {
                    dirty = onSingleTouch(action, event.x, event.y, timestampMs)
                } else {
                    for (idx in 0 until event.pointerCount) {
                        if (onMultiTouch(
                                event.getPointerId(idx).toLong(),
                                action,
                                event.getX(idx),
                                event.getY(idx),
                                timestampMs,
                            )
                        ) {
                            dirty = true
                        }
                    }
                }
            }
            else -> {
                if (event.pointerCount <= 1) {
                    dirty = onSingleTouch(action, event.x, event.y, timestampMs)
                } else {
                    val idx = event.actionIndex
                    dirty = onMultiTouch(
                        event.getPointerId(idx).toLong(),
                        action,
                        event.getX(idx),
                        event.getY(idx),
                        timestampMs,
                    )
                }
            }
        }
        return dirty
    }

    fun isDebuggableBuild(activity: IronsideActivity): Boolean {
        if ((activity.applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE) != 0) {
            return true
        }
        return try {
            val buildConfig = Class.forName("ai.yundu.ironside.demo.BuildConfig")
            buildConfig.getField("DEBUG").getBoolean(null)
        } catch (_: Throwable) {
            false
        }
    }

    fun tryAttachDebugPreviewIfAvailable(activity: IronsideActivity) {
        if (!isDebuggableBuild(activity)) return
        for (className in arrayOf(
            "ai.yundu.ironside.IronsidePreviewHost",
            "ai.yundu.ironside.IronsidePreviewClient",
        )) {
            try {
                val cls = Class.forName(className)
                val attachMethod = cls.getMethod("attachDebugToActivity", IronsideActivity::class.java)
                attachMethod.invoke(null, activity)
                return
            } catch (_: Throwable) {
                // Skip cleanly when debug preview classes are absent in Release builds (ADR-0042).
            }
        }
    }

    fun capturePreviewViewportJson(
        activity: IronsideActivity,
        rootContainer: View,
        lastSafeAreaLogical: FloatArray,
    ): JSONObject {
        val density = activity.resources.displayMetrics.density.coerceAtLeast(1.0f)
        val widthLogical = (rootContainer.width.takeIf { it > 0 } ?: activity.resources.displayMetrics.widthPixels) / density
        val heightLogical = (rootContainer.height.takeIf { it > 0 } ?: activity.resources.displayMetrics.heightPixels) / density
        val isDark = (activity.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) ==
            Configuration.UI_MODE_NIGHT_YES
        val safeArr = JSONArray()
        for (v in lastSafeAreaLogical) safeArr.put(v.toDouble())
        return JSONObject()
            .put("logical_width", widthLogical.toDouble())
            .put("logical_height", heightLogical.toDouble())
            .put("scale_factor", density.toDouble())
            .put("safe_area", safeArr)
            .put("platform", "android")
            .put("dark_mode", isDark)
            .put("font_scale", activity.resources.configuration.fontScale.toDouble())
            .put("reduce_motion", false)
    }
}
