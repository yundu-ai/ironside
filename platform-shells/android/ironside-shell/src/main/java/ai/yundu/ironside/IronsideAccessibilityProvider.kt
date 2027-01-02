package ai.yundu.ironside

import ai.yundu.ironside.accessibility.ParsedA11yNode
import ai.yundu.ironside.accessibility.buildVirtualNodeInfo
import ai.yundu.ironside.accessibility.mapRoleToClassName
import ai.yundu.ironside.accessibility.optNullableString
import ai.yundu.ironside.accessibility.parseA11yNode
import ai.yundu.ironside.accessibility.readIdKey
import android.os.Bundle
import android.view.View
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityNodeProvider
import org.json.JSONArray
import org.json.JSONObject

/**
 * Android TalkBack / Switch Access virtual accessibility tree provider backed by
 * `ironside_app_export_a11y_snapshot_json` and `ironside_app_dispatch_a11y_action_json`.
 *
 * Uses Android's built-in `org.json` parser with zero third-party dependencies.
 */
class IronsideAccessibilityProvider(
    private val hostView: View,
    private val exportSnapshotJson: () -> String?,
    private val dispatchActionJson: (String) -> Int,
    private val onDidDispatchAction: () -> Unit,
) : AccessibilityNodeProvider() {

    private var lastRevision: Long = -1L
    private var scaleFactor: Float = 1.0f
    private var rootRawId: String? = null
    private var focusRawId: String? = null
    private var nextVirtualId: Int = 1
    private var accessibilityFocusedId: Int = HOST_VIEW_ID

    private val stableKeyToVirtualId = LinkedHashMap<String, Int>()
    private val rawIdToNode = LinkedHashMap<String, ParsedA11yNode>()
    private val virtualIdToNode = LinkedHashMap<Int, ParsedA11yNode>()
    private val parentVirtualIdByChild = HashMap<Int, Int>()

    /** Refreshes the cached virtual tree from Rust and notifies TalkBack when revision changes. */
    fun refreshSnapshot(notifyChange: Boolean = true) {
        val rawJson = exportSnapshotJson() ?: return
        val previousRevision = lastRevision
        parseSnapshot(rawJson)
        if (notifyChange && previousRevision != -1L && lastRevision != previousRevision) {
            sendHostAccessibilityEvent(AccessibilityEvent.TYPE_WINDOW_CONTENT_CHANGED)
        }
    }

    /**
     * Applies an incremental `A11yTreeUpdateDto` JSON delta (ADR-0040 §4) and triggers native
     * `LiveRegion` speech announcements via `View.announceForAccessibility`.
     */
    @Suppress("DEPRECATION")
    fun applyIncrementalUpdateJson(updateJson: String) {
        val rootObj = try {
            JSONObject(updateJson)
        } catch (_: Exception) {
            return
        }
        val isFull = rootObj.optBoolean("is_full_tree", false)
        if (isFull) {
            rawIdToNode.clear()
            virtualIdToNode.clear()
            parentVirtualIdByChild.clear()
        }
        lastRevision = rootObj.optLong("revision", lastRevision)
        scaleFactor = rootObj.optDouble("scale_factor", scaleFactor.toDouble()).toFloat()
        rootRawId = rootObj.opt("root_id")?.takeIf { it != JSONObject.NULL }?.toString()
        focusRawId = rootObj.opt("focus_id")?.takeIf { it != JSONObject.NULL }?.toString()

        val removed = rootObj.optJSONArray("removed_nodes")
        if (removed != null) {
            for (i in 0 until removed.length()) {
                val idKey = removed.opt(i)?.toString() ?: continue
                rawIdToNode.remove(idKey)?.let { old -> virtualIdToNode.remove(old.virtualId) }
            }
        }
        val updated = rootObj.optJSONArray("updated_nodes")
        if (updated != null && updated.length() > 0) {
            parseSnapshot(
                JSONObject()
                    .put("revision", lastRevision)
                    .put("scale_factor", scaleFactor)
                    .put("root_id", rootRawId)
                    .put("focus_id", focusRawId)
                    .put("nodes", updated)
                    .toString(),
            )
        }

        val announcements = rootObj.optJSONArray("live_announcements")
        if (announcements != null) {
            for (i in 0 until announcements.length()) {
                val ann = announcements.optJSONObject(i) ?: continue
                val msg = ann.optString("message", "")
                if (msg.isNotEmpty()) {
                    hostView.announceForAccessibility(msg)
                }
            }
        }
        sendHostAccessibilityEvent(AccessibilityEvent.TYPE_WINDOW_CONTENT_CHANGED)
    }

    override fun createAccessibilityNodeInfo(virtualViewId: Int): AccessibilityNodeInfo? {
        if (rawIdToNode.isEmpty()) {
            refreshSnapshot(notifyChange = false)
        }
        if (virtualViewId == HOST_VIEW_ID) {
            val info = AccessibilityNodeInfo.obtain(hostView)
            hostView.onInitializeAccessibilityNodeInfo(info)
            info.packageName = hostView.context.packageName
            info.className = hostView.javaClass.name
            info.isVisibleToUser = true
            val rootNode = rootRawId?.let { rawIdToNode[it] }
            if (rootNode != null) {
                info.addChild(hostView, rootNode.virtualId)
            } else {
                for (node in virtualIdToNode.values) {
                    if (!parentVirtualIdByChild.containsKey(node.virtualId)) {
                        info.addChild(hostView, node.virtualId)
                    }
                }
            }
            return info
        }

        val node = virtualIdToNode[virtualViewId] ?: return null
        val parentId = parentVirtualIdByChild[node.virtualId] ?: HOST_VIEW_ID
        return buildVirtualNodeInfo(
            hostView = hostView,
            node = node,
            parentId = parentId,
            scaleFactor = scaleFactor,
            accessibilityFocusedId = accessibilityFocusedId,
            rawIdToNode = rawIdToNode,
        )
    }

    override fun findFocus(focus: Int): AccessibilityNodeInfo? {
        return when (focus) {
            AccessibilityNodeInfo.FOCUS_ACCESSIBILITY -> {
                if (accessibilityFocusedId != HOST_VIEW_ID) {
                    createAccessibilityNodeInfo(accessibilityFocusedId)
                } else {
                    null
                }
            }
            AccessibilityNodeInfo.FOCUS_INPUT -> {
                val focusedNode = focusRawId?.let { rawIdToNode[it] }
                focusedNode?.let { createAccessibilityNodeInfo(it.virtualId) }
            }
            else -> null
        }
    }

    override fun performAction(virtualViewId: Int, action: Int, arguments: Bundle?): Boolean {
        if (virtualViewId == HOST_VIEW_ID) {
            return hostView.performAccessibilityAction(action, arguments)
        }
        val node = virtualIdToNode[virtualViewId] ?: return false
        return when (action) {
            AccessibilityNodeInfo.ACTION_CLICK -> {
                val ok = dispatchAction(node, "click", null)
                if (ok) {
                    sendVirtualEvent(virtualViewId, AccessibilityEvent.TYPE_VIEW_CLICKED)
                }
                ok
            }
            AccessibilityNodeInfo.ACTION_ACCESSIBILITY_FOCUS -> {
                accessibilityFocusedId = virtualViewId
                dispatchAction(node, "focus", null)
                sendVirtualEvent(virtualViewId, AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUSED)
                true
            }
            AccessibilityNodeInfo.ACTION_CLEAR_ACCESSIBILITY_FOCUS -> {
                if (accessibilityFocusedId == virtualViewId) {
                    accessibilityFocusedId = HOST_VIEW_ID
                }
                dispatchAction(node, "blur", null)
                sendVirtualEvent(
                    virtualViewId,
                    AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUS_CLEARED,
                )
                true
            }
            AccessibilityNodeInfo.ACTION_FOCUS -> dispatchAction(node, "focus", null)
            AccessibilityNodeInfo.ACTION_CLEAR_FOCUS -> dispatchAction(node, "blur", null)
            AccessibilityNodeInfo.ACTION_SET_TEXT -> {
                val text = arguments
                    ?.getCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE)
                    ?.toString()
                    ?: ""
                val payload = JSONObject()
                    .put("kind", "text")
                    .put("value", text)
                val ok = dispatchAction(node, "set_value", payload)
                if (ok) {
                    sendVirtualEvent(virtualViewId, AccessibilityEvent.TYPE_VIEW_TEXT_CHANGED)
                }
                ok
            }
            AccessibilityNodeInfo.ACTION_EXPAND -> dispatchAction(node, "expand", null)
            AccessibilityNodeInfo.ACTION_COLLAPSE -> dispatchAction(node, "collapse", null)
            else -> false
        }
    }

    private fun dispatchAction(
        node: ParsedA11yNode,
        actionName: String,
        payload: JSONObject?,
    ): Boolean {
        val req = JSONObject()
        if (!node.semanticKey.isNullOrEmpty()) {
            req.put("target_key", node.semanticKey)
        } else if (node.numericId != null) {
            req.put("target_id", node.numericId)
        } else {
            return false
        }
        req.put("action", actionName)
        if (payload != null) {
            req.put("payload", payload)
        }
        val rc = dispatchActionJson(req.toString())
        if (rc == 0) {
            onDidDispatchAction()
            return true
        }
        return false
    }

    private fun parseSnapshot(rawJson: String) {
        val rootObj = try {
            JSONObject(rawJson)
        } catch (_: Exception) {
            return
        }
        lastRevision = rootObj.optLong("revision", lastRevision)
        scaleFactor = rootObj.optDouble("scale_factor", 1.0).toFloat()
        rootRawId = readIdKey(rootObj, "root_id")
        focusRawId = readIdKey(rootObj, "focus_id")

        rawIdToNode.clear()
        virtualIdToNode.clear()
        parentVirtualIdByChild.clear()

        val nodesArr = rootObj.optJSONArray("nodes") ?: JSONArray()
        for (i in 0 until nodesArr.length()) {
            val obj = nodesArr.optJSONObject(i) ?: continue
            val rawIdKey = readIdKey(obj, "id") ?: continue
            val semanticKey = optNullableString(obj, "semantic_key")
            val stableKey = semanticKey ?: rawIdKey
            val virtualId = stableKeyToVirtualId.getOrPut(stableKey) { nextVirtualId++ }
            val parsed = parseA11yNode(obj, rawIdKey, semanticKey, virtualId)
            rawIdToNode[rawIdKey] = parsed
            virtualIdToNode[virtualId] = parsed
        }

        for (node in rawIdToNode.values) {
            for (childRawId in node.childRawIds) {
                val child = rawIdToNode[childRawId] ?: continue
                parentVirtualIdByChild[child.virtualId] = node.virtualId
            }
        }
    }

    @Suppress("DEPRECATION")
    private fun sendHostAccessibilityEvent(eventType: Int) {
        val parent = hostView.parent ?: return
        val event = AccessibilityEvent.obtain(eventType)
        event.packageName = hostView.context.packageName
        event.className = hostView.javaClass.name
        event.setSource(hostView)
        parent.requestSendAccessibilityEvent(hostView, event)
    }

    @Suppress("DEPRECATION")
    private fun sendVirtualEvent(virtualViewId: Int, eventType: Int) {
        val parent = hostView.parent ?: return
        val event = AccessibilityEvent.obtain(eventType)
        event.packageName = hostView.context.packageName
        event.className = virtualIdToNode[virtualViewId]?.let { mapRoleToClassName(it.role) }
            ?: "android.view.View"
        event.setSource(hostView, virtualViewId)
        parent.requestSendAccessibilityEvent(hostView, event)
    }
}
