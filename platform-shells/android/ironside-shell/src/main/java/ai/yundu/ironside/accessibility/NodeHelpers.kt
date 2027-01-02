package ai.yundu.ironside.accessibility

import android.graphics.Rect
import android.os.Build
import android.view.View
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityNodeProvider
import org.json.JSONObject

internal data class ParsedA11yNode(
    val virtualId: Int,
    val rawIdKey: String,
    val numericId: Long?,
    val semanticKey: String?,
    val role: String,
    val label: String?,
    val value: String?,
    val description: String?,
    val selected: Boolean,
    val pressed: Boolean,
    val checked: Boolean?,
    val disabled: Boolean,
    val expanded: Boolean?,
    val focused: Boolean,
    val modal: Boolean,
    val readonly: Boolean,
    val x: Float,
    val y: Float,
    val width: Float,
    val height: Float,
    val childRawIds: List<String>,
    val supportedActions: Set<String>,
)

internal fun readIdKey(obj: JSONObject, field: String): String? {
    if (!obj.has(field) || obj.isNull(field)) return null
    return obj.opt(field)?.toString()
}

internal fun optNullableString(obj: JSONObject, field: String): String? {
    if (!obj.has(field) || obj.isNull(field)) return null
    return obj.optString(field, "")
}

internal fun parseA11yNode(
    obj: JSONObject,
    rawIdKey: String,
    semanticKey: String?,
    virtualId: Int,
): ParsedA11yNode {
    val numericId = when (val raw = obj.opt("id")) {
        is Number -> raw.toLong()
        else -> rawIdKey.toLongOrNull()
    }

    val stateObj = obj.optJSONObject("state") ?: JSONObject()
    val boundsObj = obj.optJSONObject("bounds") ?: JSONObject()

    val children = mutableListOf<String>()
    val childrenArr = obj.optJSONArray("children")
    if (childrenArr != null) {
        for (c in 0 until childrenArr.length()) {
            val childKey = childrenArr.opt(c)?.toString()
            if (!childKey.isNullOrEmpty() && childKey != "null") {
                children.add(childKey)
            }
        }
    }

    val actions = HashSet<String>()
    val actionsArr = obj.optJSONArray("supported_actions")
    if (actionsArr != null) {
        for (a in 0 until actionsArr.length()) {
            val name = actionsArr.optString(a, "")
            if (name.isNotEmpty()) {
                actions.add(name)
            }
        }
    }

    return ParsedA11yNode(
        virtualId = virtualId,
        rawIdKey = rawIdKey,
        numericId = numericId,
        semanticKey = semanticKey,
        role = obj.optString("role", "unknown"),
        label = optNullableString(obj, "label"),
        value = optNullableString(obj, "value"),
        description = optNullableString(obj, "description"),
        selected = stateObj.optBoolean("selected", false),
        pressed = stateObj.optBoolean("pressed", false),
        checked = if (stateObj.has("checked") && !stateObj.isNull("checked")) {
            stateObj.optBoolean("checked")
        } else {
            null
        },
        disabled = stateObj.optBoolean("disabled", false),
        expanded = if (stateObj.has("expanded") && !stateObj.isNull("expanded")) {
            stateObj.optBoolean("expanded")
        } else {
            null
        },
        focused = stateObj.optBoolean("focused", false),
        modal = stateObj.optBoolean("modal", false),
        readonly = stateObj.optBoolean("readonly", false),
        x = boundsObj.optDouble("x", 0.0).toFloat(),
        y = boundsObj.optDouble("y", 0.0).toFloat(),
        width = boundsObj.optDouble("width", 0.0).toFloat(),
        height = boundsObj.optDouble("height", 0.0).toFloat(),
        childRawIds = children,
        supportedActions = actions,
    )
}

internal fun mapRoleToClassName(role: String): String {
    return when (role.lowercase()) {
        "button", "menu_item", "disclosure", "tab" -> "android.widget.Button"
        "check_box", "checkbox" -> "android.widget.CheckBox"
        "switch" -> "android.widget.Switch"
        "radio" -> "android.widget.RadioButton"
        "text_input", "text_field", "combobox" -> "android.widget.EditText"
        "slider", "spin_button" -> "android.widget.SeekBar"
        "progress_bar", "meter", "spinner" -> "android.widget.ProgressBar"
        "image", "graphics_object", "canvas" -> "android.widget.ImageView"
        "list" -> "android.widget.ListView"
        "dialog", "alert_dialog" -> "android.app.Dialog"
        "text", "label", "heading", "paragraph", "code", "blockquote", "link", "status", "alert" ->
            "android.widget.TextView"
        else -> "android.view.View"
    }
}

@Suppress("DEPRECATION")
internal fun buildVirtualNodeInfo(
    hostView: View,
    node: ParsedA11yNode,
    parentId: Int,
    scaleFactor: Float,
    accessibilityFocusedId: Int,
    rawIdToNode: Map<String, ParsedA11yNode>,
): AccessibilityNodeInfo {
    val info = AccessibilityNodeInfo.obtain(hostView, node.virtualId)
    info.packageName = hostView.context.packageName
    info.className = mapRoleToClassName(node.role)
    info.setSource(hostView, node.virtualId)
    if (node.semanticKey != null) {
        info.viewIdResourceName = "${hostView.context.packageName}:id/${node.semanticKey}"
    }

    if (parentId == AccessibilityNodeProvider.HOST_VIEW_ID) {
        info.setParent(hostView)
    } else {
        info.setParent(hostView, parentId)
    }

    val role = node.role.lowercase()
    val isEditableField = role == "text_input" || role == "text_field" || role == "combobox"
    if (isEditableField) {
        info.text = node.value ?: ""
        info.contentDescription = node.label ?: node.description
        info.isEditable = !node.readonly && !node.disabled
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && node.label != null) {
            info.hintText = node.label
        }
    } else {
        info.text = node.label ?: node.value
        if (node.description != null && node.description != node.label) {
            info.contentDescription = node.description
        } else if (info.text == null && node.label != null) {
            info.contentDescription = node.label
        }
    }

    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
        info.isHeading = (role == "heading")
    }

    info.isEnabled = !node.disabled
    info.isSelected = node.selected
    info.isFocused = node.focused
    info.isAccessibilityFocused = (node.virtualId == accessibilityFocusedId)
    info.isVisibleToUser = true

    val checkable = node.checked != null ||
        role == "check_box" ||
        role == "checkbox" ||
        role == "switch" ||
        role == "radio"
    info.isCheckable = checkable
    if (checkable) {
        info.isChecked = (node.checked == true)
    }

    val clickable = "click" in node.supportedActions ||
        role == "button" ||
        role == "check_box" ||
        role == "checkbox" ||
        role == "switch" ||
        role == "radio" ||
        role == "link" ||
        role == "tab" ||
        role == "menu_item"
    info.isClickable = clickable
    info.isFocusable = "focus" in node.supportedActions || clickable || isEditableField

    val scale = if (scaleFactor > 0.01f) {
        scaleFactor
    } else {
        hostView.resources.displayMetrics.density.coerceAtLeast(1.0f)
    }
    val left = (node.x * scale).toInt()
    val top = (node.y * scale).toInt()
    val right = ((node.x + node.width.coerceAtLeast(0f)) * scale).toInt()
    val bottom = ((node.y + node.height.coerceAtLeast(0f)) * scale).toInt()
    info.setBoundsInParent(Rect(left, top, right, bottom))

    val loc = IntArray(2)
    hostView.getLocationOnScreen(loc)
    info.setBoundsInScreen(Rect(left + loc[0], top + loc[1], right + loc[0], bottom + loc[1]))

    if (node.virtualId == accessibilityFocusedId) {
        info.addAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_CLEAR_ACCESSIBILITY_FOCUS)
    } else {
        info.addAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_ACCESSIBILITY_FOCUS)
    }
    if (clickable) {
        info.addAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_CLICK)
    }
    if (info.isFocusable) {
        info.addAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_FOCUS)
    }
    if (isEditableField || "set_value" in node.supportedActions) {
        info.addAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_SET_TEXT)
    }
    if ("expand" in node.supportedActions) {
        info.addAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_EXPAND)
    }
    if ("collapse" in node.supportedActions) {
        info.addAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_COLLAPSE)
    }

    for (childRawId in node.childRawIds) {
        val childNode = rawIdToNode[childRawId] ?: continue
        info.addChild(hostView, childNode.virtualId)
    }
    return info
}
