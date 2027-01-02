package ai.yundu.ironside

import android.util.Base64
import org.json.JSONArray
import org.json.JSONObject
import java.io.DataInputStream
import java.io.DataOutputStream
import java.net.InetSocketAddress
import java.net.Socket
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Debug-only generic Android Live Preview Client (ADR-0042 / Ticket 08).
 *
 * Resides exclusively under `src/debug/` so release APKs/AARs contain zero preview code
 * and zero camera/local-network permissions. Speaks the exact same versioned length-prefixed
 * wire protocol (`"IP"` + v1 + JSON) as iOS and HarmonyOS, with 128-bit Token handshake,
 * 1-slot frame coalescing, `.native()` `sync_revision` echo suppression, heartbeat keep-alive,
 * on-demand asset LRU caching, and cold state reset.
 */
class IronsidePreviewClient(
    private val onRenderSceneJson: (String) -> Unit,
    private val onUploadImageRgba: (Long, Int, Int, ByteArray) -> Unit,
    private val onRegisterVectorJson: (Long, String) -> Unit,
    private val onNativeControlsUpdated: (JSONArray) -> Unit,
    private val onRebuildingStatus: (String?) -> Unit,
) {
    private val executor = Executors.newSingleThreadExecutor()
    private val connected = AtomicBoolean(false)
    private var socket: Socket? = null
    private var output: DataOutputStream? = null
    private var lastFrameSeq: Long = 0
    private val localEditRevisions = HashMap<Long, Long>()
    private val appliedRevisions = HashMap<Long, Long>()
    private val assetCache = LinkedHashMap<String, JSONObject>(64, 0.75f, true)

    fun isConnected(): Boolean = connected.get()

    fun recordLocalNativeEdit(widgetId: Long, baseRevision: Long) {
        synchronized(localEditRevisions) {
            val prev = localEditRevisions[widgetId] ?: 0L
            if (baseRevision >= prev) localEditRevisions[widgetId] = baseRevision
        }
    }

    fun clearLocalNativeEdit(widgetId: Long) {
        synchronized(localEditRevisions) { localEditRevisions.remove(widgetId) }
    }

    fun shouldApplyNativeControl(widgetId: Long, syncRevision: Long): Boolean {
        synchronized(localEditRevisions) {
            val localRev = localEditRevisions[widgetId]
            if (localRev != null && syncRevision <= localRev) return false
            val applied = appliedRevisions[widgetId]
            if (applied != null && syncRevision < applied) return false
            appliedRevisions[widgetId] = syncRevision
            return true
        }
    }

    fun connect(uriString: String, viewportJson: JSONObject) {
        val parsed = parseUri(uriString) ?: return
        disconnect()
        executor.execute {
            try {
                val sock = Socket()
                sock.tcpNoDelay = true
                sock.connect(InetSocketAddress(parsed.first, parsed.second), 5_000)
                sock.soTimeout = 5_000
                socket = sock
                val out = DataOutputStream(sock.getOutputStream())
                val inp = DataInputStream(sock.getInputStream())
                output = out

                val capabilities = JSONObject()
                    .put("remote_scene_renderer", false)
                    .put("experimental_opt_in", false)
                val hello = JSONObject()
                    .put("kind", "hello")
                    .put("protocol_version", 1)
                    .put("supported_encodings", JSONArray().put("json"))
                    .put("token", parsed.third)
                    .put("viewport", viewportJson)
                    .put("supports_remote_scene", false)
                    .put("capabilities", capabilities)
                writeFrame(out, hello)
                connected.set(true)

                while (connected.get()) {
                    val msg = readFrame(inp) ?: continue
                    handleHostMessage(out, msg)
                }
            } catch (_: Exception) {
                disconnect()
            }
        }
    }

    fun sendResetState() {
        val out = output ?: return
        if (!connected.get()) return
        try {
            writeFrame(out, JSONObject().put("kind", "reset_state"))
        } catch (_: Exception) {
        }
    }

    fun sendInputBatch(events: JSONArray) {
        val out = output ?: return
        if (!connected.get()) return
        try {
            writeFrame(out, JSONObject().put("kind", "input_batch").put("events", events))
        } catch (_: Exception) {
        }
    }

    fun sendDebugEvents(events: JSONArray) {
        val out = output ?: return
        if (!connected.get()) return
        try {
            writeFrame(out, JSONObject().put("kind", "debug_events").put("events", events))
        } catch (_: Exception) {
        }
    }

    fun disconnect(reason: String? = null) {
        connected.set(false)
        try { socket?.close() } catch (_: Exception) {}
        socket = null
        output = null
        lastFrameSeq = 0
        onRebuildingStatus(reason)
    }

    private fun handleHostMessage(out: DataOutputStream, msg: JSONObject) {
        when (msg.optString("kind")) {
            "ping" -> {
                val nonce = msg.optLong("nonce", 0L)
                writeFrame(out, JSONObject().put("kind", "pong").put("nonce", nonce))
            }
            "rebuilding" -> onRebuildingStatus(msg.optString("reason", "Rebuilding..."))
            "error" -> {
                val code = msg.optString("code", "unknown")
                val detail = msg.optString("message", "")
                disconnect("Preview Error ($code): $detail")
            }
            "asset_data" -> {
                val key = msg.optJSONObject("key") ?: return
                val payload = msg.optJSONObject("payload") ?: return
                assetCache[key.toString()] = payload
                when (payload.optString("payload_kind")) {
                    "image_rgba" -> {
                        val id = key.optLong("id", 0L)
                        val w = payload.optInt("width", 0)
                        val h = payload.optInt("height", 0)
                        val rgba = Base64.decode(payload.optString("rgba_base64", ""), Base64.DEFAULT)
                        if (w > 0 && h > 0) onUploadImageRgba(id, w, h, rgba)
                    }
                    "vector_graphic" -> {
                        val hash = key.optLong("content_hash", 0L)
                        val data = payload.optJSONObject("data") ?: return
                        onRegisterVectorJson(hash, data.toString())
                    }
                }
            }
            "frame" -> {
                val seq = msg.optLong("frame_seq", 0L)
                if (seq <= lastFrameSeq) return
                lastFrameSeq = seq
                onRebuildingStatus(null)

                val reqAssets = msg.optJSONArray("required_assets")
                if (reqAssets != null) {
                    for (i in 0 until reqAssets.length()) {
                        val key = reqAssets.optJSONObject(i) ?: continue
                        if (!assetCache.containsKey(key.toString())) {
                            writeFrame(out, JSONObject().put("kind", "request_asset").put("key", key))
                        }
                    }
                }

                val scene = msg.optJSONObject("scene") ?: return
                val wrapped = JSONObject()
                    .put("scene", scene)
                    .put("vector_refs", msg.optJSONArray("vector_refs") ?: JSONArray())
                onRenderSceneJson(wrapped.toString())

                val rawControls = msg.optJSONArray("native_controls") ?: JSONArray()
                val filtered = JSONArray()
                for (i in 0 until rawControls.length()) {
                    val item = rawControls.optJSONObject(i) ?: continue
                    val id = item.optLong("id", 0L)
                    val rev = item.optJSONObject("descriptor")?.optLong("sync_revision", 0L) ?: 0L
                    if (shouldApplyNativeControl(id, rev)) filtered.put(item)
                }
                onNativeControlsUpdated(filtered)
            }
        }
    }

    private fun writeFrame(out: DataOutputStream, json: JSONObject) {
        val payload = json.toString().toByteArray(Charsets.UTF_8)
        synchronized(out) {
            out.writeByte('I'.code)
            out.writeByte('P'.code)
            out.writeByte(1)
            out.writeByte(1)
            out.writeInt(payload.size)
            out.write(payload)
            out.flush()
        }
    }

    private fun readFrame(inp: DataInputStream): JSONObject? {
        val m0 = inp.readByte().toInt()
        val m1 = inp.readByte().toInt()
        val ver = inp.readByte().toInt()
        val enc = inp.readByte().toInt()
        if (m0 != 'I'.code || m1 != 'P'.code || ver != 1 || enc != 1) return null
        val len = inp.readInt()
        if (len <= 0 || len > 16 * 1024 * 1024) return null
        val buf = ByteArray(len)
        inp.readFully(buf)
        return JSONObject(String(buf, Charsets.UTF_8))
    }

    private fun parseUri(raw: String): Triple<String, Int, String>? {
        val rest = raw.trim().removePrefix("ironside-dev://")
        if (rest == raw.trim()) return null
        val parts = rest.split("?", limit = 2)
        if (parts.size != 2) return null
        val hp = parts[0].split(":", limit = 2)
        if (hp.size != 2) return null
        val port = hp[1].toIntOrNull() ?: return null
        val token = parts[1].split("&")
            .mapNotNull { it.split("=", limit = 2).takeIf { kv -> kv.size == 2 } }
            .firstOrNull { it[0] == "token" }?.get(1) ?: return null
        if (token.isEmpty()) return null
        return Triple(hp[0], port, token)
    }

    companion object {
        /**
         * Reflective debug entrypoint invoked by `IronsideActivity.onCreate` only in Debug builds.
         * Connects `IronsidePreviewClient` to native controls sync, `ironside-dev://` Deep Links,
         * and local `.native()` edit echo suppression.
         */
        @JvmStatic
        fun attachDebugToActivity(activity: IronsideActivity): IronsidePreviewClient {
            lateinit var client: IronsidePreviewClient
            client = IronsidePreviewClient(
                onRenderSceneJson = { wrapped -> activity.applyPreviewSceneJson(wrapped) },
                onUploadImageRgba = { _, _, _, _ -> },
                onRegisterVectorJson = { _, _ -> },
                onNativeControlsUpdated = { controls -> activity.applyPreviewNativeControls(controls) },
                onRebuildingStatus = { status -> activity.showPreviewStatusBanner(status) },
            )
            activity.registerPreviewHooks(
                onPreviewUri = { uri -> client.connect(uri, activity.capturePreviewViewportJson()) },
                onDisconnect = { client.disconnect() },
                onControlEvent = { eventJson ->
                    if (!client.isConnected()) return@registerPreviewHooks
                    runCatching {
                        val ev = JSONObject(eventJson)
                        val wid = ev.optLong("widget_id", 0L)
                        val rev = ev.optLong("revision", 0L)
                        if (wid != 0L && rev > 0L) {
                            client.recordLocalNativeEdit(wid, rev)
                        }
                        val wrapped = JSONObject()
                            .put("type", "native_control")
                            .put("event", ev)
                        client.sendInputBatch(JSONArray().put(wrapped))
                    }
                },
            )
            val envUri = activity.intent?.getStringExtra("IRONSIDE_PREVIEW_URI")
            if (!envUri.isNullOrEmpty()) {
                client.connect(envUri, activity.capturePreviewViewportJson())
            }
            return client
        }
    }
}
