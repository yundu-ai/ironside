package ai.yundu.ironside

import android.app.Activity
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.net.Uri
import android.os.BatteryManager
import android.os.Build
import android.os.PowerManager
import org.json.JSONObject
import java.util.UUID

/**
 * Android OS capability handlers for platform interaction & telemetry domains:
 * 4. Notifications (NotificationManager)
 * 5. Share & Picker (ACTION_SEND / SAF delegate)
 * 6. DeepLink (ACTION_VIEW + pending queue)
 * 7. Clipboard (ClipboardManager)
 * 8. DeviceState (BatteryManager / PowerManager / ConnectivityManager)
 */
internal object IronsideOsPlatformHandlers {
    private const val NOTIFICATION_CHANNEL_ID = "ironside_default"

    fun handleNotifications(
        bridge: IronsideOsCapabilitiesBridge,
        ctx: Context,
        op: String,
        params: JSONObject,
    ): String {
        val nm = ctx.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
            ?: return IronsideOsCapabilitiesBridge.encodeError(
                IronsideOsErrorCode.UNAVAILABLE,
                "NotificationManager unavailable",
            )
        return when (op) {
            "authorize" -> {
                val status = IronsideOsSecurityHandlers.checkPermissionStatus(ctx, "notifications")
                IronsideOsCapabilitiesBridge.encodeOk(
                    JSONObject().put("granted", status == "granted").put("status", status)
                )
            }
            "post" -> {
                val title = params.optString("title", "")
                val body = params.optString("body", "")
                if (title.isBlank() && body.isBlank()) {
                    return IronsideOsCapabilitiesBridge.encodeError(
                        IronsideOsErrorCode.INVALID_INPUT,
                        "empty notification payload",
                    )
                }
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
                    IronsideOsSecurityHandlers.checkPermissionStatus(ctx, "notifications") != "granted"
                ) {
                    return IronsideOsCapabilitiesBridge.encodeError(
                        IronsideOsErrorCode.DENIED,
                        "POST_NOTIFICATIONS permission denied",
                    )
                }
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O &&
                    nm.getNotificationChannel(NOTIFICATION_CHANNEL_ID) == null
                ) {
                    nm.createNotificationChannel(
                        NotificationChannel(
                            NOTIFICATION_CHANNEL_ID,
                            "Ironside Notifications",
                            NotificationManager.IMPORTANCE_DEFAULT,
                        )
                    )
                }
                val id = params.optString("id", "").ifEmpty { "ironside-${UUID.randomUUID()}" }
                val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                    Notification.Builder(ctx, NOTIFICATION_CHANNEL_ID)
                } else {
                    @Suppress("DEPRECATION")
                    Notification.Builder(ctx)
                }
                builder.setContentTitle(title)
                    .setContentText(body)
                    .setAutoCancel(true)
                val subtitle = params.optString("subtitle", "")
                if (subtitle.isNotEmpty()) builder.setSubText(subtitle)
                val icon = ctx.applicationInfo.icon
                if (icon != 0) builder.setSmallIcon(icon)
                try {
                    nm.notify(id, id.hashCode(), builder.build())
                    IronsideOsCapabilitiesBridge.encodeOk(JSONObject().put("id", id).put("delivered", true))
                } catch (e: SecurityException) {
                    IronsideOsCapabilitiesBridge.encodeError(
                        IronsideOsErrorCode.DENIED,
                        "notification post denied: ${e.message}",
                    )
                }
            }
            "cancel" -> {
                val id = params.optString("id", "").trim()
                if (id.isEmpty()) {
                    return IronsideOsCapabilitiesBridge.encodeError(
                        IronsideOsErrorCode.INVALID_INPUT,
                        "missing notification id",
                    )
                }
                nm.cancel(id, id.hashCode())
                IronsideOsCapabilitiesBridge.encodeOk(JSONObject().put("cancelled", true))
            }
            "request_push_token" -> {
                val tok = bridge.currentPushToken()
                if (tok != null) {
                    IronsideOsCapabilitiesBridge.encodeOk(JSONObject().put("token", tok).put("provider", "fcm"))
                } else {
                    IronsideOsCapabilitiesBridge.encodeError(
                        IronsideOsErrorCode.UNAVAILABLE,
                        "FCM push token not registered",
                    )
                }
            }
            else -> IronsideOsCapabilitiesBridge.encodeError(
                IronsideOsErrorCode.UNSUPPORTED,
                "unknown notifications op: $op",
            )
        }
    }

    fun handleSharePicker(
        bridge: IronsideOsCapabilitiesBridge,
        ctx: Context,
        op: String,
        params: JSONObject,
    ): String {
        return when (op) {
        "share", "share_text", "share_url" -> {
            val title = params.optString("title", "")
            val text = params.optString("text", "")
            val url = params.optString("url", "")
            val combined = listOf(text, url).filter { it.isNotEmpty() }.joinToString("\n")
            if (combined.isEmpty()) {
                return IronsideOsCapabilitiesBridge.encodeError(
                    IronsideOsErrorCode.INVALID_INPUT,
                    "empty share payload",
                )
            }
            val sendIntent = Intent(Intent.ACTION_SEND).apply {
                type = "text/plain"
                putExtra(Intent.EXTRA_TEXT, combined)
                if (title.isNotEmpty()) putExtra(Intent.EXTRA_SUBJECT, title)
            }
            val chooser = Intent.createChooser(sendIntent, title.ifEmpty { "Share" })
            if (ctx !is Activity) {
                chooser.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            try {
                ctx.startActivity(chooser)
                IronsideOsCapabilitiesBridge.encodeOk(JSONObject().put("completed", true))
            } catch (e: SecurityException) {
                IronsideOsCapabilitiesBridge.encodeError(
                    IronsideOsErrorCode.DENIED,
                    "share sheet denied: ${e.message}",
                )
            } catch (e: Exception) {
                IronsideOsCapabilitiesBridge.encodeError(
                    IronsideOsErrorCode.UNAVAILABLE,
                    "share sheet launch failed: ${e.message}",
                )
            }
        }
        "pick_files", "pick_media", "save_file" -> {
            val handler = bridge.onLaunchPicker
            if (handler != null) {
                val data = handler(op, params)
                if (data != null) IronsideOsCapabilitiesBridge.encodeOk(data)
                else IronsideOsCapabilitiesBridge.encodeError(IronsideOsErrorCode.CANCELLED, "picker cancelled")
            } else {
                IronsideOsCapabilitiesBridge.encodeError(
                    IronsideOsErrorCode.UNAVAILABLE,
                    "Activity SAF picker delegate not attached",
                )
            }
        }
        else -> IronsideOsCapabilitiesBridge.encodeError(
            IronsideOsErrorCode.UNSUPPORTED,
            "unknown share_picker op: $op",
        )
        }
    }

    fun handleDeepLinks(
        bridge: IronsideOsCapabilitiesBridge,
        ctx: Context,
        op: String,
        params: JSONObject,
    ): String {
        return when (op) {
        "consume_pending" -> IronsideOsCapabilitiesBridge.encodeOk(
            JSONObject().put("links", bridge.drainPendingDeepLinks())
        )
        "open_url" -> {
            val raw = params.optString("url", "").trim()
            if (raw.isEmpty() || !raw.contains(":")) {
                return IronsideOsCapabilitiesBridge.encodeError(IronsideOsErrorCode.INVALID_INPUT, "invalid url")
            }
            val uri = Uri.parse(raw)
            val scheme = (uri.scheme ?: "").lowercase()
            if (scheme in setOf("javascript", "file", "data", "vbscript")) {
                return IronsideOsCapabilitiesBridge.encodeError(
                    IronsideOsErrorCode.DENIED,
                    "blocked unsafe scheme: $scheme",
                )
            }
            val intent = Intent(Intent.ACTION_VIEW, uri)
            if (ctx !is Activity) intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            try {
                ctx.startActivity(intent)
                IronsideOsCapabilitiesBridge.encodeOk(JSONObject().put("opened", true))
            } catch (e: SecurityException) {
                IronsideOsCapabilitiesBridge.encodeError(
                    IronsideOsErrorCode.DENIED,
                    "open_url denied: ${e.message}",
                )
            } catch (e: Exception) {
                IronsideOsCapabilitiesBridge.encodeError(
                    IronsideOsErrorCode.UNAVAILABLE,
                    "no handler for url: ${e.message}",
                )
            }
        }
        "register_scheme" -> {
            val scheme = params.optString("scheme", "").trim()
            if (scheme.isEmpty()) {
                return IronsideOsCapabilitiesBridge.encodeError(IronsideOsErrorCode.INVALID_INPUT, "missing scheme")
            }
            val probe = Intent(Intent.ACTION_VIEW, Uri.parse("$scheme://"))
            val resolved = ctx.packageManager.queryIntentActivities(probe, 0)
            if (resolved.isNotEmpty()) {
                IronsideOsCapabilitiesBridge.encodeOk(JSONObject().put("registered", true))
            } else {
                IronsideOsCapabilitiesBridge.encodeError(
                    IronsideOsErrorCode.UNSUPPORTED,
                    "scheme '$scheme' not declared in AndroidManifest.xml",
                )
            }
        }
        else -> IronsideOsCapabilitiesBridge.encodeError(
            IronsideOsErrorCode.UNSUPPORTED,
            "unknown deep_links op: $op",
        )
        }
    }

    fun handleClipboard(ctx: Context, op: String, params: JSONObject): String {
        val mgr = ctx.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
            ?: return IronsideOsCapabilitiesBridge.encodeError(
                IronsideOsErrorCode.UNAVAILABLE,
                "ClipboardManager unavailable",
            )
        return try {
            handleClipboardOp(ctx, mgr, op, params)
        } catch (e: SecurityException) {
            IronsideOsCapabilitiesBridge.encodeError(
                IronsideOsErrorCode.DENIED,
                "clipboard access denied: ${e.message}",
            )
        }
    }

    private fun handleClipboardOp(ctx: Context, mgr: ClipboardManager, op: String, params: JSONObject): String {
        return when (op) {
            "read_text" -> {
                val text = readPlainClipboardText(ctx)
                if (text != null) IronsideOsCapabilitiesBridge.encodeOk(JSONObject().put("found", true).put("text", text))
                else IronsideOsCapabilitiesBridge.encodeOk(JSONObject().put("found", false))
            }
            "write_text" -> {
                val text = params.optString("text", "")
                mgr.setPrimaryClip(ClipData.newPlainText("ironside", text))
                IronsideOsCapabilitiesBridge.encodeOk(JSONObject())
            }
            "clear" -> {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                    mgr.clearPrimaryClip()
                } else {
                    mgr.setPrimaryClip(ClipData.newPlainText("", ""))
                }
                IronsideOsCapabilitiesBridge.encodeOk(JSONObject().put("cleared", true))
            }
            "has_image" -> {
                val hasImg = mgr.primaryClipDescription?.hasMimeType("image/*") == true
                IronsideOsCapabilitiesBridge.encodeOk(JSONObject().put("has_image", hasImg))
            }
            "read" -> when (params.optString("format", "text")) {
                "text" -> {
                    val text = readPlainClipboardText(ctx)
                    if (text != null) IronsideOsCapabilitiesBridge.encodeOk(JSONObject().put("found", true).put("text", text))
                    else IronsideOsCapabilitiesBridge.encodeOk(JSONObject().put("found", false))
                }
                "html" -> {
                    val item = mgr.primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)
                    val html = item?.htmlText
                    if (html != null) {
                        val out = JSONObject().put("found", true).put("html", html)
                        item.text?.toString()?.let { out.put("alt_text", it) }
                        IronsideOsCapabilitiesBridge.encodeOk(out)
                    } else {
                        IronsideOsCapabilitiesBridge.encodeOk(JSONObject().put("found", false))
                    }
                }
                else -> IronsideOsCapabilitiesBridge.encodeError(
                    IronsideOsErrorCode.UNSUPPORTED,
                    "clipboard format unsupported",
                )
            }
            "write" -> when (params.optString("format", "text")) {
                "text" -> {
                    mgr.setPrimaryClip(ClipData.newPlainText("ironside", params.optString("text", "")))
                    IronsideOsCapabilitiesBridge.encodeOk(JSONObject())
                }
                "html" -> {
                    val html = params.optString("html", "")
                    val alt = params.optString("alt_text", html)
                    mgr.setPrimaryClip(ClipData.newHtmlText("ironside", alt, html))
                    IronsideOsCapabilitiesBridge.encodeOk(JSONObject())
                }
                else -> IronsideOsCapabilitiesBridge.encodeError(
                    IronsideOsErrorCode.UNSUPPORTED,
                    "clipboard write format unsupported",
                )
            }
            else -> IronsideOsCapabilitiesBridge.encodeError(
                IronsideOsErrorCode.UNSUPPORTED,
                "unknown clipboard op: $op",
            )
        }
    }

    fun readPlainClipboardText(ctx: Context): String? {
        val mgr = ctx.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager ?: return null
        val clip: ClipData = mgr.primaryClip ?: return null
        if (clip.itemCount <= 0) return null
        return clip.getItemAt(0).coerceToText(ctx)?.toString()
    }

    fun handleDeviceState(ctx: Context, op: String): String {
        if (op != "sample") {
            return IronsideOsCapabilitiesBridge.encodeError(
                IronsideOsErrorCode.UNSUPPORTED,
                "unknown device_state op: $op",
            )
        }
        return IronsideOsCapabilitiesBridge.encodeOk(sampleDeviceState(ctx))
    }

    fun sampleDeviceState(ctx: Context): JSONObject {
        val bm = ctx.getSystemService(Context.BATTERY_SERVICE) as? BatteryManager
        val pm = ctx.getSystemService(Context.POWER_SERVICE) as? PowerManager
        val cm = ctx.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
        val pct = bm?.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY) ?: -1
        val batteryIntent = runCatching {
            ctx.registerReceiver(null, IntentFilter(Intent.ACTION_BATTERY_CHANGED))
        }.getOrNull()
        val plugged = batteryIntent?.getIntExtra(BatteryManager.EXTRA_PLUGGED, 0) ?: 0
        val charging = bm?.isCharging == true || plugged != 0
        val powerSource = when {
            (plugged and BatteryManager.BATTERY_PLUGGED_AC) != 0 -> "ac"
            (plugged and BatteryManager.BATTERY_PLUGGED_USB) != 0 -> "usb"
            charging -> "ac"
            else -> "battery"
        }
        val thermal = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q && pm != null) {
            when (pm.currentThermalStatus) {
                PowerManager.THERMAL_STATUS_NONE -> "nominal"
                PowerManager.THERMAL_STATUS_LIGHT, PowerManager.THERMAL_STATUS_MODERATE -> "fair"
                PowerManager.THERMAL_STATUS_SEVERE -> "serious"
                else -> "critical"
            }
        } else {
            "nominal"
        }
        val (network, metered) = probeNetwork(cm)
        val out = JSONObject()
            .put("network", network)
            .put("network_metered", metered)
            .put("charging", charging)
            .put("power_source", powerSource)
            .put("low_power_mode", pm?.isPowerSaveMode == true)
            .put("thermal_state", thermal)
            .put("battery_level", if (pct in 0..100) pct / 100.0 else -1.0)
            .put("os_version", Build.VERSION.RELEASE ?: Build.VERSION.SDK_INT.toString())
        if (pct in 0..100) {
            out.put("battery_level_percent", pct)
        }
        return out
    }

    private fun probeNetwork(cm: ConnectivityManager?): Pair<String, Boolean> {
        if (cm == null) return "unknown" to false
        return try {
            val active = cm.activeNetwork ?: return "offline" to false
            val caps = cm.getNetworkCapabilities(active) ?: return "unknown" to false
            val kind = when {
                caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) -> "wifi"
                caps.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) -> "cellular"
                caps.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET) -> "ethernet"
                else -> "unknown"
            }
            kind to cm.isActiveNetworkMetered
        } catch (_: SecurityException) {
            "unknown" to false
        }
    }
}
