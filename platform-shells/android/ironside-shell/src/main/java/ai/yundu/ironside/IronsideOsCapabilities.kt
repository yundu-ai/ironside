package ai.yundu.ironside

import ai.yundu.ironside.generated.IronsideControlPlane
import android.content.Context
import android.net.Uri
import org.json.JSONArray
import org.json.JSONObject

/**
 * Real 8-domain native Android OS capabilities executor and governed bridge (ADR-0035).
 *
 * Delegates security domains (Keystore AES-256-GCM, Permissions, Biometrics) to
 * `IronsideOsSecurityHandlers` and platform domains (Notifications, Share/Picker, Deep Links,
 * Clipboard, DeviceState) to `IronsideOsPlatformHandlers`.
 */
enum class IronsideOsErrorCode(val wireName: String) {
    DENIED("denied"),
    RESTRICTED("restricted"),
    PERMANENTLY_DENIED("permanently_denied"),
    CANCELLED("cancelled"),
    UNAVAILABLE("unavailable"),
    UNSUPPORTED("unsupported"),
    INVALID_INPUT("invalid_input"),
    INTERNAL("internal"),
}

data class IronsideOsDispatchResult(
    val rc: Int,
    val json: JSONObject?,
)

class IronsideOsCapabilitiesBridge(private val context: Context) {
    private val deepLinkLock = Any()
    private val pendingDeepLinks = ArrayList<JSONObject>()
    private var fcmPushToken: String? = null

    /** Optional Activity-bound picker launcher hook for SAF document / media pickers. */
    var onLaunchPicker: ((op: String, params: JSONObject) -> JSONObject?)? = null

    /** Registers a push notification token (e.g. FCM) for `request_push_token`. */
    fun setPushToken(token: String?) {
        synchronized(deepLinkLock) {
            fcmPushToken = token?.trim()?.takeIf { it.isNotEmpty() }
        }
    }

    internal fun currentPushToken(): String? = synchronized(deepLinkLock) { fcmPushToken }

    /** Enqueues an inbound Activity `Intent.data` URI for `deep_links.consume_pending`. */
    fun enqueueIncomingUri(uri: Uri) {
        val scheme = (uri.scheme ?: "").lowercase()
        val record = JSONObject()
            .put("url", uri.toString())
            .put("scheme", scheme)
            .put("is_universal", scheme == "https" || scheme == "http")
        synchronized(deepLinkLock) {
            pendingDeepLinks.add(record)
        }
    }

    internal fun drainPendingDeepLinks(): JSONArray {
        val arr = JSONArray()
        synchronized(deepLinkLock) {
            for (item in pendingDeepLinks) arr.put(item)
            pendingDeepLinks.clear()
        }
        return arr
    }

    fun dispatchGovernedAction(
        handle: Long,
        action: String,
        actor: String = "human",
        params: JSONObject = JSONObject(),
    ): IronsideOsDispatchResult {
        val envelope = JSONObject()
            .put("action", action)
            .put("actor", actor)
            .put("params", params)
        val rc = IronsideControlPlane.dispatchOsCapabilityJson(handle, envelope.toString())
        val raw = IronsideControlPlane.takeOsCapabilityResultJson(handle)
        val parsed = raw?.let { runCatching { JSONObject(it) }.getOrNull() }
        return IronsideOsDispatchResult(rc, parsed)
    }

    /** Executes a canonical `CallbackOsCapabilityHost` JSON envelope using this bridge's Context. */
    fun executeNativeRequestJson(requestJson: String): String =
        executeNativeRequestJson(context, requestJson)

    /**
     * Executes a canonical `CallbackOsCapabilityHost` JSON envelope
     * `{"domain":"...","op":"...","params":{...}}` against real Android OS APIs.
     */
    fun executeNativeRequestJson(ctx: Context, requestJson: String): String {
        val root = try {
            JSONObject(requestJson)
        } catch (e: Exception) {
            return encodeError(IronsideOsErrorCode.INVALID_INPUT, "malformed JSON: ${e.message}")
        }
        val domain = root.optString("domain", "")
        val op = root.optString("op", "")
        val params = root.optJSONObject("params") ?: JSONObject()
        return when (domain) {
            "secure_storage" -> IronsideOsSecurityHandlers.handleSecureStorage(ctx, op, params)
            "permissions" -> IronsideOsSecurityHandlers.handlePermissions(ctx, op, params)
            "biometrics" -> IronsideOsSecurityHandlers.handleBiometrics(ctx, op, params)
            "notifications" -> IronsideOsPlatformHandlers.handleNotifications(this, ctx, op, params)
            "share_picker" -> IronsideOsPlatformHandlers.handleSharePicker(this, ctx, op, params)
            "deep_links" -> IronsideOsPlatformHandlers.handleDeepLinks(this, ctx, op, params)
            "clipboard" -> IronsideOsPlatformHandlers.handleClipboard(ctx, op, params)
            "device_state" -> IronsideOsPlatformHandlers.handleDeviceState(ctx, op)
            else -> encodeError(IronsideOsErrorCode.UNSUPPORTED, "unknown domain: $domain")
        }
    }

    /**
     * Normalizes Android permission / BiometricPrompt / SAF cancellation states across API 29-36
     * (including Android 13+ granular media permissions) into structured cross-platform codes.
     */
    fun normalizePermissionOutcome(granted: Boolean, shouldShowRationale: Boolean): IronsideOsErrorCode {
        return when {
            granted -> IronsideOsErrorCode.INTERNAL
            shouldShowRationale -> IronsideOsErrorCode.DENIED
            else -> IronsideOsErrorCode.PERMANENTLY_DENIED
        }
    }

    fun normalizeBiometricErrorCode(errorCode: Int): IronsideOsErrorCode =
        IronsideOsSecurityHandlers.normalizeBiometricErrorCode(errorCode)

    fun readPlainClipboardText(): String? = IronsideOsPlatformHandlers.readPlainClipboardText(context)

    fun sampleDeviceState(): JSONObject = IronsideOsPlatformHandlers.sampleDeviceState(context)

    fun sampleDeviceState(ctx: Context): JSONObject = IronsideOsPlatformHandlers.sampleDeviceState(ctx)

    companion object {
        const val REQUEST_CODE_OS_PERMISSION = 0x4953

        internal fun isValidIdentifier(value: String): Boolean =
            value.isNotEmpty() && value.none { it.isISOControl() }

        internal fun encodeOk(data: JSONObject): String =
            JSONObject().put("ok", true).put("data", data).toString()

        internal fun encodeError(code: IronsideOsErrorCode, detail: String): String =
            JSONObject().put("ok", false).put("code", code.wireName).put("error", detail).toString()
    }
}
