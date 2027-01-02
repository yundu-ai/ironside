package ai.yundu.ironside

import android.Manifest
import android.app.Activity
import android.app.NotificationManager
import android.content.Context
import android.content.pm.PackageManager
import android.hardware.biometrics.BiometricManager
import android.hardware.biometrics.BiometricPrompt
import android.os.Build
import android.os.CancellationSignal
import android.os.Looper
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import org.json.JSONObject
import java.security.KeyStore
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Android OS capability handlers for security-sensitive domains:
 * 1. SecureStorage (AndroidKeyStore AES-256-GCM + private SharedPreferences)
 * 2. Permissions (PackageManager / Activity runtime checks)
 * 3. Biometrics (BiometricManager / BiometricPrompt)
 */
internal object IronsideOsSecurityHandlers {
    private const val ANDROID_KEYSTORE = "AndroidKeyStore"
    private const val KEYSTORE_ALIAS = "ai.yundu.ironside.os.secure_storage.aes256"
    private const val PREFS_SECURE_STORAGE = "ai.yundu.ironside.secure_storage"
    private const val GCM_IV_LEN = 12

    fun handleSecureStorage(ctx: Context, op: String, params: JSONObject): String {
        val service = params.optString("service", "")
        val account = params.optString("account", "")
        if (!IronsideOsCapabilitiesBridge.isValidIdentifier(service) ||
            !IronsideOsCapabilitiesBridge.isValidIdentifier(account)
        ) {
            return IronsideOsCapabilitiesBridge.encodeError(
                IronsideOsErrorCode.INVALID_INPUT,
                "invalid secure storage key",
            )
        }
        val prefs = ctx.getSharedPreferences(PREFS_SECURE_STORAGE, Context.MODE_PRIVATE)
        val storageKey = "$service\u001F$account"
        return try {
            when (op) {
                "get" -> {
                    val encoded = prefs.getString(storageKey, null)
                        ?: return IronsideOsCapabilitiesBridge.encodeOk(JSONObject().put("found", false))
                    val raw = Base64.decode(encoded, Base64.NO_WRAP)
                    if (raw.size <= GCM_IV_LEN) {
                        return IronsideOsCapabilitiesBridge.encodeError(
                            IronsideOsErrorCode.INTERNAL,
                            "corrupted keystore entry",
                        )
                    }
                    val iv = raw.copyOfRange(0, GCM_IV_LEN)
                    val ciphertext = raw.copyOfRange(GCM_IV_LEN, raw.size)
                    val cipher = Cipher.getInstance("AES/GCM/NoPadding")
                    cipher.init(Cipher.DECRYPT_MODE, getOrCreateAesKey(), GCMParameterSpec(128, iv))
                    val plaintext = cipher.doFinal(ciphertext)
                    IronsideOsCapabilitiesBridge.encodeOk(
                        JSONObject()
                            .put("found", true)
                            .put("secret_base64", Base64.encodeToString(plaintext, Base64.NO_WRAP))
                    )
                }
                "set" -> {
                    val secretBytes = when {
                        params.has("secret_base64") ->
                            Base64.decode(params.optString("secret_base64", ""), Base64.DEFAULT)
                        params.has("secret") ->
                            params.optString("secret", "").toByteArray(Charsets.UTF_8)
                        else -> return IronsideOsCapabilitiesBridge.encodeError(
                            IronsideOsErrorCode.INVALID_INPUT,
                            "missing secret_base64",
                        )
                    }
                    val cipher = Cipher.getInstance("AES/GCM/NoPadding")
                    cipher.init(Cipher.ENCRYPT_MODE, getOrCreateAesKey())
                    val iv = cipher.iv
                    val encrypted = cipher.doFinal(secretBytes)
                    val combined = ByteArray(iv.size + encrypted.size)
                    System.arraycopy(iv, 0, combined, 0, iv.size)
                    System.arraycopy(encrypted, 0, combined, iv.size, encrypted.size)
                    prefs.edit()
                        .putString(storageKey, Base64.encodeToString(combined, Base64.NO_WRAP))
                        .apply()
                    IronsideOsCapabilitiesBridge.encodeOk(JSONObject())
                }
                "delete" -> {
                    val existed = prefs.contains(storageKey)
                    if (existed) prefs.edit().remove(storageKey).apply()
                    IronsideOsCapabilitiesBridge.encodeOk(JSONObject().put("deleted", existed))
                }
                else -> IronsideOsCapabilitiesBridge.encodeError(
                    IronsideOsErrorCode.UNSUPPORTED,
                    "unknown secure_storage op: $op",
                )
            }
        } catch (e: SecurityException) {
            IronsideOsCapabilitiesBridge.encodeError(
                IronsideOsErrorCode.DENIED,
                "keystore access denied: ${e.message}",
            )
        } catch (e: Exception) {
            IronsideOsCapabilitiesBridge.encodeError(
                IronsideOsErrorCode.INTERNAL,
                "keystore operation failed: ${e.message}",
            )
        }
    }

    private fun getOrCreateAesKey(): SecretKey {
        val ks = KeyStore.getInstance(ANDROID_KEYSTORE).apply { load(null) }
        val existing = ks.getKey(KEYSTORE_ALIAS, null) as? SecretKey
        if (existing != null) return existing
        val gen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, ANDROID_KEYSTORE)
        val spec = KeyGenParameterSpec.Builder(
            KEYSTORE_ALIAS,
            KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
        )
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .build()
        gen.init(spec)
        return gen.generateKey()
    }

    fun handlePermissions(ctx: Context, op: String, params: JSONObject): String {
        val perm = params.optString("permission", "")
        if (perm.isEmpty()) {
            return IronsideOsCapabilitiesBridge.encodeError(
                IronsideOsErrorCode.INVALID_INPUT,
                "missing permission",
            )
        }
        return when (op) {
            "check" -> IronsideOsCapabilitiesBridge.encodeOk(
                JSONObject().put("status", checkPermissionStatus(ctx, perm))
            )
            "request" -> {
                val current = checkPermissionStatus(ctx, perm)
                if (current == "granted" || current == "unsupported") {
                    return IronsideOsCapabilitiesBridge.encodeOk(JSONObject().put("status", current))
                }
                val androidPerm = mapToAndroidPermission(perm)
                    ?: return IronsideOsCapabilitiesBridge.encodeOk(JSONObject().put("status", current))
                if (ctx is Activity) {
                    ctx.requestPermissions(
                        arrayOf(androidPerm),
                        IronsideOsCapabilitiesBridge.REQUEST_CODE_OS_PERMISSION,
                    )
                    val status = if (ctx.shouldShowRequestPermissionRationale(androidPerm)) {
                        "denied"
                    } else {
                        "not_determined"
                    }
                    IronsideOsCapabilitiesBridge.encodeOk(JSONObject().put("status", status))
                } else {
                    IronsideOsCapabilitiesBridge.encodeError(
                        IronsideOsErrorCode.UNAVAILABLE,
                        "Activity context required to prompt runtime permission",
                    )
                }
            }
            else -> IronsideOsCapabilitiesBridge.encodeError(
                IronsideOsErrorCode.UNSUPPORTED,
                "unknown permissions op: $op",
            )
        }
    }

    fun checkPermissionStatus(ctx: Context, perm: String): String {
        if (perm == "files") return "granted"
        if (perm == "biometrics") {
            val avail = probeBiometricAvailability(ctx)
            return if (avail.optBoolean("available", false)) "granted" else "denied"
        }
        if (perm == "notifications" && Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) {
            val nm = ctx.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
            return if (nm?.areNotificationsEnabled() != false) "granted" else "denied"
        }
        val androidPerm = mapToAndroidPermission(perm) ?: return "unsupported"
        return if (ctx.checkSelfPermission(androidPerm) == PackageManager.PERMISSION_GRANTED) {
            "granted"
        } else {
            "denied"
        }
    }

    private fun mapToAndroidPermission(perm: String): String? = when (perm) {
        "camera" -> Manifest.permission.CAMERA
        "microphone" -> Manifest.permission.RECORD_AUDIO
        "notifications" ->
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) Manifest.permission.POST_NOTIFICATIONS else null
        "photos" ->
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) Manifest.permission.READ_MEDIA_IMAGES else Manifest.permission.READ_EXTERNAL_STORAGE
        "location_when_in_use" -> Manifest.permission.ACCESS_FINE_LOCATION
        "location_always" ->
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) Manifest.permission.ACCESS_BACKGROUND_LOCATION else Manifest.permission.ACCESS_FINE_LOCATION
        "contacts" -> Manifest.permission.READ_CONTACTS
        "bluetooth" ->
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) Manifest.permission.BLUETOOTH_CONNECT else Manifest.permission.BLUETOOTH
        else -> null
    }

    fun handleBiometrics(ctx: Context, op: String, params: JSONObject): String = when (op) {
        "availability" -> IronsideOsCapabilitiesBridge.encodeOk(probeBiometricAvailability(ctx))
        "authenticate" -> authenticateBiometrics(ctx, params)
        else -> IronsideOsCapabilitiesBridge.encodeError(
            IronsideOsErrorCode.UNSUPPORTED,
            "unknown biometrics op: $op",
        )
    }

    fun normalizeBiometricErrorCode(errorCode: Int): IronsideOsErrorCode = when (errorCode) {
        10, 13 -> IronsideOsErrorCode.CANCELLED
        7, 9 -> IronsideOsErrorCode.RESTRICTED
        1, 11, 12, 14 -> IronsideOsErrorCode.UNAVAILABLE
        else -> IronsideOsErrorCode.DENIED
    }

    private fun probeBiometricAvailability(ctx: Context): JSONObject {
        val pm = ctx.packageManager
        val hasFinger = pm.hasSystemFeature(PackageManager.FEATURE_FINGERPRINT)
        val hasFace = Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q && pm.hasSystemFeature(PackageManager.FEATURE_FACE)
        val hasIris = Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q && pm.hasSystemFeature(PackageManager.FEATURE_IRIS)
        val kind = when {
            listOf(hasFinger, hasFace, hasIris).count { it } > 1 -> "multiple"
            hasFace -> "face"
            hasFinger -> "fingerprint"
            hasIris -> "iris"
            else -> "none"
        }
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
            return JSONObject()
                .put("available", hasFinger)
                .put("enrolled", hasFinger)
                .put("kind", kind)
                .put("fallback_available", true)
        }
        val bm = ctx.getSystemService(BiometricManager::class.java)
            ?: return JSONObject()
                .put("available", false)
                .put("enrolled", false)
                .put("kind", "none")
                .put("fallback_available", false)
                .put("reason", "BiometricManager unavailable")
        val status = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            bm.canAuthenticate(BiometricManager.Authenticators.BIOMETRIC_STRONG or BiometricManager.Authenticators.BIOMETRIC_WEAK)
        } else {
            @Suppress("DEPRECATION")
            bm.canAuthenticate()
        }
        val fallbackStatus = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            bm.canAuthenticate(BiometricManager.Authenticators.DEVICE_CREDENTIAL)
        } else {
            BiometricManager.BIOMETRIC_SUCCESS
        }
        val available = status == BiometricManager.BIOMETRIC_SUCCESS
        val enrolled = status != BiometricManager.BIOMETRIC_ERROR_NONE_ENROLLED && available
        val out = JSONObject()
            .put("available", available)
            .put("enrolled", enrolled)
            .put("kind", if (available) kind else "none")
            .put("fallback_available", fallbackStatus == BiometricManager.BIOMETRIC_SUCCESS)
        if (!available) {
            out.put("reason", "BiometricManager status=$status")
        }
        return out
    }

    private fun authenticateBiometrics(ctx: Context, params: JSONObject): String {
        val reason = params.optString("reason", "").trim()
        if (reason.isEmpty()) {
            return IronsideOsCapabilitiesBridge.encodeError(
                IronsideOsErrorCode.INVALID_INPUT,
                "biometric reason must not be empty",
            )
        }
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.P) {
            return IronsideOsCapabilitiesBridge.encodeError(
                IronsideOsErrorCode.UNSUPPORTED,
                "BiometricPrompt requires API 28+",
            )
        }
        if (Looper.myLooper() == Looper.getMainLooper()) {
            return IronsideOsCapabilitiesBridge.encodeError(
                IronsideOsErrorCode.UNAVAILABLE,
                "synchronous BiometricPrompt must be called off the UI thread",
            )
        }
        val allowFallback = params.optBoolean("allow_device_credential_fallback", false)
        val cancelLabel = params.optString("cancel_label", "Cancel").ifEmpty { "Cancel" }
        val builder = BiometricPrompt.Builder(ctx).setTitle(reason)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R && allowFallback) {
            builder.setAllowedAuthenticators(
                BiometricManager.Authenticators.BIOMETRIC_STRONG or
                    BiometricManager.Authenticators.BIOMETRIC_WEAK or
                    BiometricManager.Authenticators.DEVICE_CREDENTIAL
            )
        } else {
            builder.setNegativeButton(cancelLabel, ctx.mainExecutor) { _, _ -> }
        }
        val latch = CountDownLatch(1)
        var outcomeJson: String? = null
        val cancelSignal = CancellationSignal()
        val kind = probeBiometricAvailability(ctx).optString("kind", "multiple")
        builder.build().authenticate(
            cancelSignal,
            ctx.mainExecutor,
            object : BiometricPrompt.AuthenticationCallback() {
                override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) {
                    outcomeJson = IronsideOsCapabilitiesBridge.encodeOk(
                        JSONObject()
                            .put("authenticated", true)
                            .put("used_kind", if (kind == "none" && allowFallback) "device_credential" else kind)
                    )
                    latch.countDown()
                }

                override fun onAuthenticationError(errorCode: Int, errString: CharSequence) {
                    outcomeJson = IronsideOsCapabilitiesBridge.encodeError(
                        normalizeBiometricErrorCode(errorCode),
                        errString.toString(),
                    )
                    latch.countDown()
                }

                override fun onAuthenticationFailed() {
                    // System keeps prompt open for retry until error/cancel/success.
                }
            },
        )
        if (!latch.await(60, TimeUnit.SECONDS)) {
            cancelSignal.cancel()
            return IronsideOsCapabilitiesBridge.encodeError(
                IronsideOsErrorCode.CANCELLED,
                "biometric prompt timed out",
            )
        }
        return outcomeJson ?: IronsideOsCapabilitiesBridge.encodeError(
            IronsideOsErrorCode.DENIED,
            "biometric authentication failed",
        )
    }
}
