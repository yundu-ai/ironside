package ai.yundu.ironside

import ai.yundu.ironside.generated.IronsideControlPlane
import android.content.Context
import android.graphics.Outline
import android.view.View
import android.view.ViewOutlineProvider
import android.widget.FrameLayout
import org.json.JSONArray
import org.json.JSONObject
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

/**
 * Dual-mode Android Native View Island host & 6-control `.native()` binding coordinator
 * (ADR-0011 / ADR-0035 §3 / ADR-0041 / ADR-0050 / ADR-0054).
 *
 * Manages native overlay lifecycle, clip/occlusion geometry, focus arbitration, dual-check
 * (`mount_instance_id` + monotonic `event_sequence`/`sync_revision`) write-back guard, and
 * control-plane sync; view instantiation & descriptor binding live in `IronsideNativeControlBinder`.
 */
enum class IslandCompositionMode(val wireName: String) {
    OVERLAY_HOST("overlay_host"),
    TEXTURE_BACKED("texture_backed"),
}

fun interface NativeIslandFactory {
    fun createView(context: Context, id: Long, kind: String, mode: IslandCompositionMode): View
}

class IronsideNativeIslandHost(
    private val container: FrameLayout,
    private val onFocusChanged: (Long, Boolean) -> Unit = { _, _ -> },
    private val onDidDispatchControlEvent: () -> Unit = {},
) {
    private val factories = mutableMapOf<String, NativeIslandFactory>()
    private val liveViews = mutableMapOf<Long, View>()
    private val externalTextures = mutableMapOf<Long, Long>()
    private val occludedIds = mutableSetOf<Long>()
    private val hostedControls = mutableMapOf<Long, HostedNativeControl>()
    private val retiredMountInstances = mutableMapOf<Long, Long>()
    private var localMountCounter: Long = 0L
    private var focusedId: Long? = null
    private var appHandle: Long = 0L

    /** Optional hook invoked when a native control emits a JSON event (also used by Debug Preview). */
    var onControlEventJson: ((String) -> Unit)? = null

    fun attachHandle(handle: Long) {
        appHandle = handle
        retiredMountInstances.clear()
    }

    fun hasFocusedControl(): Boolean = focusedId != null

    fun hasVisibleControls(): Boolean = hostedControls.values.any { it.view.visibility == View.VISIBLE }

    fun attachExternalTexture(id: Long, textureHandleId: Long) {
        externalTextures[id] = textureHandleId
    }

    fun registerFactory(kind: String, factory: NativeIslandFactory): Boolean {
        val lower = kind.trim().lowercase()
        if (lower.isEmpty() || lower.contains("webview") || lower.contains("web_view")) {
            return false
        }
        factories[kind] = factory
        return true
    }

    fun mount(
        id: Long,
        kind: String,
        mode: IslandCompositionMode,
        xPx: Float,
        yPx: Float,
        widthPx: Float,
        heightPx: Float,
        cornerRadiusPx: Float,
    ): Boolean {
        val factory = factories[kind] ?: return false
        unmount(id)
        val view = factory.createView(container.context, id, kind, mode)
        applyGeometry(view, xPx, yPx, widthPx, heightPx, cornerRadiusPx)
        view.visibility = if (mode == IslandCompositionMode.TEXTURE_BACKED || occludedIds.contains(id)) {
            View.GONE
        } else {
            View.VISIBLE
        }
        container.addView(view)
        liveViews[id] = view
        return true
    }

    /** Reconciles all 6 `.native()` controls exported by the Rust engine for `handle`. */
    fun syncFromEngine(handle: Long = appHandle) {
        if (handle == 0L) return
        appHandle = handle
        val raw = IronsideControlPlane.exportNativeControlsJson(handle) ?: return
        val arr = try {
            JSONArray(raw)
        } catch (_: Exception) {
            return
        }
        syncFromJsonArray(arr) { _, _ -> true }
    }

    /** Reconciles native controls from a parsed JSON array (used by both engine and Debug Preview). */
    fun syncFromJsonArray(
        snapshots: JSONArray,
        shouldApply: (widgetId: Long, syncRevision: Long) -> Boolean,
    ) {
        val liveIds = HashSet<Long>(snapshots.length())
        for (i in 0 until snapshots.length()) {
            val snap = snapshots.optJSONObject(i) ?: continue
            val id = snap.optLong("id", 0L)
            liveIds.add(id)
            val descriptor = snap.optJSONObject("descriptor") ?: continue
            val rev = descriptor.optLong("sync_revision", 0L)
            if (shouldApply(id, rev)) {
                reconcileControlSnapshot(id, snap, descriptor)
            }
        }
        for (existingId in hostedControls.keys.toList()) {
            if (!liveIds.contains(existingId)) {
                removeControl(existingId)
            }
        }
    }

    private fun allocLocalMountId(floor: Long): Long {
        localMountCounter = max(localMountCounter, floor) + 1L
        if (localMountCounter <= 0L) localMountCounter = 1L
        return localMountCounter
    }

    private fun reconcileControlSnapshot(id: Long, snap: JSONObject, descriptor: JSONObject) {
        val kindObj = descriptor.optJSONObject("kind") ?: return
        val kindTag = kindObj.optString("kind", "")
        if (kindTag.isEmpty()) return

        val incomingMount = descriptor.optLong("mount_instance_id", 0L)
        val syncRev = descriptor.optLong("sync_revision", 0L)
        val existing = hostedControls[id]
        if (existing != null) {
            if (incomingMount > 0L && incomingMount < existing.mountInstanceId) {
                return
            }
            if (existing.kindTag != kindTag || (incomingMount > 0L && incomingMount > existing.mountInstanceId)) {
                removeControl(id)
            }
        } else if (incomingMount > 0L && incomingMount <= (retiredMountInstances[id] ?: 0L)) {
            return
        }

        val entry = hostedControls[id]?.also { live ->
            if (syncRev > 0L && syncRev < live.lastAppliedSyncRevision) {
                return
            }
        } ?: run {
            val resolvedMount = if (incomingMount > 0L) {
                localMountCounter = max(localMountCounter, incomingMount)
                incomingMount
            } else {
                allocLocalMountId(retiredMountInstances[id] ?: 0L)
            }
            IronsideNativeControlBinder.createControlEntry(
                context = container.context,
                id = id,
                kindTag = kindTag,
                mountInstanceId = resolvedMount,
                onFocusStateChanged = { ctrlEntry, hasFocus -> handleControlFocusChange(ctrlEntry, hasFocus) },
                onDispatchEvent = { payload -> dispatchControlEvent(payload) },
            ).also { created ->
                container.addView(created.view)
                hostedControls[id] = created
                liveViews[id] = created.view
            }
        }
        entry.lastAppliedSyncRevision = max(entry.lastAppliedSyncRevision, syncRev)

        val density = container.resources.displayMetrics.density.coerceAtLeast(1.0f)
        val x = snap.optDouble("x", 0.0).toFloat()
        val y = snap.optDouble("y", 0.0).toFloat()
        val w = snap.optDouble("width", 1.0).toFloat().coerceAtLeast(1.0f)
        val h = snap.optDouble("height", 1.0).toFloat().coerceAtLeast(1.0f)
        val cornerRadius = descriptor.optDouble("corner_radius", 8.0).toFloat().coerceAtLeast(0.0f)
        applyGeometry(entry.view, x * density, y * density, w * density, h * density, cornerRadius * density)

        var visible = snap.optBoolean("visible", true) && !occludedIds.contains(id)
        if (visible && !snap.isNull("clip_x") && !snap.isNull("clip_y") &&
            !snap.isNull("clip_width") && !snap.isNull("clip_height")
        ) {
            val cx = snap.optDouble("clip_x", 0.0).toFloat()
            val cy = snap.optDouble("clip_y", 0.0).toFloat()
            val cw = snap.optDouble("clip_width", 0.0).toFloat()
            val ch = snap.optDouble("clip_height", 0.0).toFloat()
            val ix0 = max(x, cx)
            val iy0 = max(y, cy)
            val ix1 = min(x + w, cx + cw)
            val iy1 = min(y + h, cy + ch)
            if (ix1 - ix0 < 1.0f || iy1 - iy0 < 1.0f) {
                visible = false
            }
        }

        if (!visible && entry.view.hasFocus()) {
            blur(id)
        }
        entry.view.visibility = if (visible) View.VISIBLE else View.GONE
        IronsideNativeControlBinder.applyControlDescriptor(container.context, entry, descriptor, kindObj, density)
    }

    private fun handleControlFocusChange(entry: HostedNativeControl, hasFocus: Boolean) {
        if (!entry.active || hostedControls[entry.id] !== entry) return
        val id = entry.id
        val seq = entry.nextEventSequence()
        if (hasFocus) {
            focusedId = id
            onFocusChanged(id, true)
            dispatchControlEvent(
                JSONObject()
                    .put("event", "focused")
                    .put("widget_id", id)
                    .put("mount_instance_id", entry.mountInstanceId)
                    .put("event_sequence", seq)
            )
        } else {
            if (focusedId == id) {
                focusedId = null
                onFocusChanged(id, false)
            }
            dispatchControlEvent(
                JSONObject()
                    .put("event", "blurred")
                    .put("widget_id", id)
                    .put("mount_instance_id", entry.mountInstanceId)
                    .put("event_sequence", seq)
            )
        }
    }

    private fun dispatchControlEvent(payload: JSONObject) {
        val json = payload.toString()
        onControlEventJson?.invoke(json)
        if (appHandle != 0L) {
            IronsideControlPlane.dispatchNativeControlEventJson(appHandle, json)
            onDidDispatchControlEvent()
        }
    }

    private fun removeControl(id: Long) {
        hostedControls.remove(id)?.let { old ->
            old.active = false
            retiredMountInstances[id] = max(retiredMountInstances[id] ?: 0L, old.mountInstanceId)
        }
        unmount(id)
    }

    fun updateGeometry(
        id: Long,
        xPx: Float,
        yPx: Float,
        widthPx: Float,
        heightPx: Float,
        cornerRadiusPx: Float,
    ) {
        val view = liveViews[id] ?: return
        applyGeometry(view, xPx, yPx, widthPx, heightPx, cornerRadiusPx)
    }

    fun setOccluded(id: Long, occluded: Boolean) {
        if (occluded) {
            occludedIds.add(id)
            if (focusedId == id) blur(id)
        } else {
            occludedIds.remove(id)
        }
        liveViews[id]?.visibility = if (occluded) View.GONE else View.VISIBLE
    }

    fun focus(id: Long) {
        val prev = focusedId
        if (prev != null && prev != id) blur(prev)
        val view = liveViews[id] ?: return
        if (view.visibility != View.VISIBLE) return
        focusedId = id
        view.requestFocus()
        onFocusChanged(id, true)
    }

    fun blur(id: Long) {
        val view = liveViews[id] ?: return
        view.clearFocus()
        if (focusedId == id) focusedId = null
        onFocusChanged(id, false)
    }

    fun onGpuSurfaceTouch() {
        focusedId?.let { blur(it) }
    }

    fun suspendBackground() {
        onGpuSurfaceTouch()
        for (view in liveViews.values) {
            view.visibility = View.GONE
        }
    }

    fun unmount(id: Long) {
        if (focusedId == id) blur(id)
        occludedIds.remove(id)
        externalTextures.remove(id)
        hostedControls.remove(id)?.let { old ->
            old.active = false
            retiredMountInstances[id] = max(retiredMountInstances[id] ?: 0L, old.mountInstanceId)
        }
        liveViews.remove(id)?.let { container.removeView(it) }
    }

    fun unmountAll() {
        for (id in liveViews.keys.toList()) {
            unmount(id)
        }
        hostedControls.clear()
    }

    private fun applyGeometry(
        view: View,
        xPx: Float,
        yPx: Float,
        widthPx: Float,
        heightPx: Float,
        cornerRadiusPx: Float,
    ) {
        val params = FrameLayout.LayoutParams(
            widthPx.roundToInt().coerceAtLeast(1),
            heightPx.roundToInt().coerceAtLeast(1),
        )
        params.leftMargin = xPx.roundToInt()
        params.topMargin = yPx.roundToInt()
        view.layoutParams = params
        if (cornerRadiusPx > 0f) {
            view.clipToOutline = true
            view.outlineProvider = object : ViewOutlineProvider() {
                override fun getOutline(v: View, outline: Outline) {
                    outline.setRoundRect(0, 0, v.width, v.height, cornerRadiusPx)
                }
            }
        } else {
            view.clipToOutline = false
        }
    }
}
