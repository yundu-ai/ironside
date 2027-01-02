package ai.yundu.ironside

import android.util.Base64
import ai.yundu.ironside.demo.BuildConfig
import ai.yundu.ironside.generated.IronsideControlPlaneNative
import org.json.JSONArray
import org.json.JSONObject
import java.io.DataInputStream
import java.io.DataOutputStream
import java.net.InetSocketAddress
import java.net.Socket
import java.net.SocketTimeoutException
import java.util.concurrent.Executors
import java.util.concurrent.ScheduledExecutorService
import java.util.concurrent.ScheduledFuture
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicLong
import java.util.concurrent.atomic.AtomicReference

/** Parsed `ironside-dev://<host>:<port>?token=<token>&v=1` connection URI (ADR-0042). */
data class IronsidePreviewUri(
    val host: String,
    val port: Int,
    val token: String,
    val version: Int = 1,
) {
    fun toUriString(): String = "ironside-dev://$host:$port?token=$token&v=$version"

    companion object {
        fun parse(raw: String): IronsidePreviewUri? {
            val trimmed = raw.trim()
            if (!trimmed.startsWith("ironside-dev://")) return null
            val rest = trimmed.removePrefix("ironside-dev://")
            val qIdx = rest.indexOf('?')
            if (qIdx <= 0) return null
            val auth = rest.substring(0, qIdx)
            val query = rest.substring(qIdx + 1)
            val colon = auth.lastIndexOf(':')
            if (colon <= 0) return null
            val host = auth.substring(0, colon)
            val port = auth.substring(colon + 1).toIntOrNull() ?: return null
            if (host.isEmpty() || port !in 1..65535) return null

            var token: String? = null
            var version = 1
            for (pair in query.split('&')) {
                val eq = pair.indexOf('=')
                if (eq <= 0) continue
                val key = pair.substring(0, eq)
                val value = pair.substring(eq + 1)
                when (key) {
                    "token" -> if (value.isNotEmpty()) token = value
                    "v" -> version = value.toIntOrNull() ?: return null
                }
            }
            val finalToken = token ?: return null
            return IronsidePreviewUri(host = host, port = port, token = finalToken, version = version)
        }
    }
}

/** Coalesced remote preview frame received over the `"IP"` v1 TCP stream. */
data class PreviewCoalescedFrame(
    val frameSeq: Long,
    val kernelRevision: Long,
    val wrappedSceneJson: String,
    val nativeControls: JSONArray,
)

/**
 * Debug-only Android Live Preview Host (`BuildConfig.DEBUG` gated, ADR-0041 / ADR-0042).
 *
 * Resides strictly under `app/src/debug/` so release APKs/AARs contain zero preview code,
 * zero local-network socket code, and zero camera/network debug permissions. Speaks the exact
 * same `"IP"` v1 length-prefixed JSON TCP protocol as iOS (`IronsidePreviewHost.swift`) and
 * HarmonyOS (`IronsidePreviewHost.ets`):
 * - 128-bit Token handshake (`hello` / `hello_ack`)
 * - Bidirectional heartbeat (`ping` / `pong`) with RTT measurement
 * - 1-slot frame coalescing and out-of-order frame dropping
 * - `.native()` `sync_revision` echo suppression
 * - On-demand LRU asset caching (`request_asset` / `asset_data`)
 * - Cold state reset (`reset_state`) and input batching (`input_batch`)
 */
class IronsidePreviewHost(
    private val onFrameReady: (PreviewCoalescedFrame) -> Unit,
    private val onUploadImageRgba: (Long, Int, Int, ByteArray) -> Unit = { _, _, _, _ -> },
    private val onRegisterVectorJson: (Long, String) -> Unit = { _, _ -> },
    private val onRebuildingStatus: (String?) -> Unit = {},
    private val onConnectionStateChanged: (Boolean, String?) -> Unit = { _, _ -> },
) {
    private val ioExecutor = Executors.newSingleThreadExecutor()
    private val heartbeatExecutor: ScheduledExecutorService = Executors.newSingleThreadScheduledExecutor()
    private val connected = AtomicBoolean(false)
    private val pendingFrameSlot = AtomicReference<PreviewCoalescedFrame?>(null)
    private val pingNonce = AtomicLong(0L)
    private val lastRttUs = AtomicLong(0L)
    private val droppedFrames = AtomicLong(0L)

    @Volatile
    private var socket: Socket? = null

    @Volatile
    private var output: DataOutputStream? = null

    @Volatile
    private var sessionId: Long? = null

    private var heartbeatTask: ScheduledFuture<*>? = null
    private var lastAppliedFrameSeq: Long = 0L
    private val localEditRevisions = HashMap<Long, Long>()
    private val appliedRevisions = HashMap<Long, Long>()
    private val pendingPingSentAtUs = HashMap<Long, Long>()
    private val assetCache = LinkedHashMap<String, JSONObject>(MAX_CACHED_ASSETS, 0.75f, true)
    private val inflightAssets = HashSet<String>()

    fun isConnected(): Boolean = BuildConfig.DEBUG && connected.get()

    fun currentSessionId(): Long? = sessionId

    fun lastRttMicros(): Long = lastRttUs.get()

    fun droppedFrameCount(): Long = droppedFrames.get()

    fun recordLocalNativeEdit(widgetId: Long, baseRevision: Long) {
        if (!BuildConfig.DEBUG) return
        synchronized(localEditRevisions) {
            val prev = localEditRevisions[widgetId] ?: 0L
            if (baseRevision >= prev) localEditRevisions[widgetId] = baseRevision
        }
    }

    fun clearLocalNativeEdit(widgetId: Long) {
        if (!BuildConfig.DEBUG) return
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
        if (!BuildConfig.DEBUG) return
        val parsed = IronsidePreviewUri.parse(uriString)
        if (parsed == null) {
            onConnectionStateChanged(false, "无效的 ironside-dev:// URI")
            return
        }
        disconnect()
        ioExecutor.execute { runSessionLoop(parsed, viewportJson) }
    }

    fun sendViewportChanged(viewportJson: JSONObject) {
        if (!isConnected()) return
        sendJsonSafe(JSONObject().put("kind", "viewport_changed").put("viewport", viewportJson))
    }

    fun sendResetState() {
        if (!isConnected()) return
        sendJsonSafe(JSONObject().put("kind", "reset_state"))
    }

    fun sendInputBatch(events: JSONArray) {
        if (!isConnected() || events.length() == 0) return
        sendJsonSafe(JSONObject().put("kind", "input_batch").put("events", events))
    }

    fun sendPing() {
        if (!isConnected()) return
        val nonce = pingNonce.incrementAndGet()
        synchronized(pendingPingSentAtUs) {
            pendingPingSentAtUs[nonce] = nowMicros()
        }
        sendJsonSafe(JSONObject().put("kind", "ping").put("nonce", nonce))
    }

    fun disconnect(reason: String? = null) {
        val wasConnected = connected.getAndSet(false)
        heartbeatTask?.cancel(false)
        heartbeatTask = null
        try {
            socket?.close()
        } catch (_: Exception) {
        }
        socket = null
        output = null
        sessionId = null
        lastAppliedFrameSeq = 0L
        pendingFrameSlot.set(null)
        synchronized(inflightAssets) { inflightAssets.clear() }
        synchronized(pendingPingSentAtUs) { pendingPingSentAtUs.clear() }
        onRebuildingStatus(reason)
        if (wasConnected || reason != null) {
            onConnectionStateChanged(false, reason)
        }
    }

    private fun runSessionLoop(uri: IronsidePreviewUri, viewportJson: JSONObject) {
        try {
            val sock = Socket()
            sock.tcpNoDelay = true
            sock.connect(InetSocketAddress(uri.host, uri.port), CONNECT_TIMEOUT_MS)
            sock.soTimeout = READ_TIMEOUT_MS
            socket = sock
            val out = DataOutputStream(sock.getOutputStream())
            val inp = DataInputStream(sock.getInputStream())
            output = out

            val capabilities = JSONObject()
                .put("remote_scene_renderer", false)
                .put("experimental_opt_in", false)
            val hello = JSONObject()
                .put("kind", "hello")
                .put("protocol_version", PROTOCOL_VERSION)
                .put("supported_encodings", JSONArray().put("json"))
                .put("token", uri.token)
                .put("viewport", viewportJson)
                .put("supports_remote_scene", false)
                .put("capabilities", capabilities)
            writeFrame(out, hello)
            connected.set(true)
            startHeartbeat()

            while (connected.get()) {
                val msg = try {
                    readFrame(inp)
                } catch (_: SocketTimeoutException) {
                    continue
                }
                if (msg == null) {
                    disconnect("连接已关闭")
                    break
                }
                handleHostMessage(out, msg)
            }
        } catch (e: Exception) {
            disconnect("预览连接中断: ${e.message ?: e.javaClass.simpleName}")
        }
    }

    private fun startHeartbeat() {
        heartbeatTask?.cancel(false)
        heartbeatTask = heartbeatExecutor.scheduleAtFixedRate(
            { if (isConnected()) sendPing() },
            HEARTBEAT_INTERVAL_SEC,
            HEARTBEAT_INTERVAL_SEC,
            TimeUnit.SECONDS,
        )
    }

    private fun handleHostMessage(out: DataOutputStream, msg: JSONObject) {
        when (msg.optString("kind")) {
            "hello_ack" -> {
                sessionId = if (msg.has("session_id")) msg.optLong("session_id") else null
                onRebuildingStatus(null)
                onConnectionStateChanged(true, null)
            }
            "ping" -> {
                val nonce = msg.optLong("nonce", 0L)
                writeFrame(out, JSONObject().put("kind", "pong").put("nonce", nonce))
            }
            "pong" -> {
                val nonce = msg.optLong("nonce", 0L)
                val sent = synchronized(pendingPingSentAtUs) { pendingPingSentAtUs.remove(nonce) }
                if (sent != null) {
                    lastRttUs.set((nowMicros() - sent).coerceAtLeast(0L))
                }
            }
            "rebuilding" -> onRebuildingStatus(msg.optString("reason", "Rebuilding..."))
            "error" -> {
                val code = msg.optString("code", "unknown")
                val detail = msg.optString("message", "")
                disconnect("Preview Error ($code): $detail")
            }
            "asset_data" -> handleAssetData(msg)
            "frame" -> handleFrameMessage(out, msg)
        }
    }

    private fun handleAssetData(msg: JSONObject) {
        val key = msg.optJSONObject("key") ?: return
        val payload = msg.optJSONObject("payload") ?: return
        val cacheKey = key.toString()
        synchronized(inflightAssets) { inflightAssets.remove(cacheKey) }
        synchronized(assetCache) {
            assetCache[cacheKey] = payload
            while (assetCache.size > MAX_CACHED_ASSETS) {
                val eldest = assetCache.entries.iterator().next().key
                assetCache.remove(eldest)
            }
        }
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

    private fun handleFrameMessage(out: DataOutputStream, msg: JSONObject) {
        val seq = msg.optLong("frame_seq", 0L)
        if (seq <= lastAppliedFrameSeq) {
            droppedFrames.incrementAndGet()
            return
        }
        val scene = msg.optJSONObject("scene") ?: return

        val reqAssets = msg.optJSONArray("required_assets")
        if (reqAssets != null) {
            for (i in 0 until reqAssets.length()) {
                val key = reqAssets.optJSONObject(i) ?: continue
                val cacheKey = key.toString()
                val missing = synchronized(assetCache) { !assetCache.containsKey(cacheKey) }
                if (missing && synchronized(inflightAssets) { inflightAssets.add(cacheKey) }) {
                    writeFrame(out, JSONObject().put("kind", "request_asset").put("key", key))
                }
            }
        }

        val rawControls = msg.optJSONArray("native_controls") ?: JSONArray()
        val filteredControls = JSONArray()
        for (i in 0 until rawControls.length()) {
            val item = rawControls.optJSONObject(i) ?: continue
            val id = item.optLong("id", 0L)
            val rev = item.optJSONObject("descriptor")?.optLong("sync_revision", 0L) ?: 0L
            if (shouldApplyNativeControl(id, rev)) {
                filteredControls.put(item)
            }
        }

        val wrappedScene = JSONObject()
            .put("scene", scene)
            .put("vector_refs", msg.optJSONArray("vector_refs") ?: JSONArray())
            .toString()

        val frame = PreviewCoalescedFrame(
            frameSeq = seq,
            kernelRevision = msg.optLong("kernel_revision", 0L),
            wrappedSceneJson = wrappedScene,
            nativeControls = filteredControls,
        )
        pendingFrameSlot.set(frame)
        drainPendingFrame()
    }

    private fun drainPendingFrame() {
        val frame = pendingFrameSlot.getAndSet(null) ?: return
        if (frame.frameSeq <= lastAppliedFrameSeq) {
            droppedFrames.incrementAndGet()
            return
        }
        lastAppliedFrameSeq = frame.frameSeq
        onRebuildingStatus(null)
        onFrameReady(frame)
    }

    private fun sendJsonSafe(json: JSONObject) {
        val out = output ?: return
        try {
            writeFrame(out, json)
        } catch (_: Exception) {
        }
    }

    private fun writeFrame(out: DataOutputStream, json: JSONObject) {
        val payload = json.toString().toByteArray(Charsets.UTF_8)
        if (payload.size > MAX_PAYLOAD_BYTES) return
        synchronized(out) {
            out.writeByte(MAGIC_0)
            out.writeByte(MAGIC_1)
            out.writeByte(PROTOCOL_VERSION)
            out.writeByte(ENCODING_JSON)
            out.writeInt(payload.size)
            out.write(payload)
            out.flush()
        }
    }

    private fun readFrame(inp: DataInputStream): JSONObject? {
        val m0 = inp.readUnsignedByte()
        val m1 = inp.readUnsignedByte()
        val ver = inp.readUnsignedByte()
        val enc = inp.readUnsignedByte()
        if (m0 != MAGIC_0 || m1 != MAGIC_1 || ver != PROTOCOL_VERSION || enc != ENCODING_JSON) {
            return null
        }
        val len = inp.readInt()
        if (len <= 0 || len > MAX_PAYLOAD_BYTES) return null
        val buf = ByteArray(len)
        inp.readFully(buf)
        return JSONObject(String(buf, Charsets.UTF_8))
    }

    companion object {
        private const val MAGIC_0 = 'I'.code
        private const val MAGIC_1 = 'P'.code
        private const val PROTOCOL_VERSION = 1
        private const val ENCODING_JSON = 1
        private const val MAX_PAYLOAD_BYTES = 16 * 1024 * 1024
        private const val MAX_CACHED_ASSETS = 128
        private const val CONNECT_TIMEOUT_MS = 5_000
        private const val READ_TIMEOUT_MS = 5_000
        private const val HEARTBEAT_INTERVAL_SEC = 5L

        private fun nowMicros(): Long = System.nanoTime() / 1_000L

        /**
         * Debug-only entrypoint invoked reflectively by `IronsideActivity.onCreate`.
         * Strictly returns `null` when `BuildConfig.DEBUG` is false.
         */
        @JvmStatic
        fun attachDebugToActivity(activity: IronsideActivity): IronsidePreviewHost? {
            if (!BuildConfig.DEBUG) return null
            lateinit var host: IronsidePreviewHost
            host = IronsidePreviewHost(
                onFrameReady = { frame ->
                    activity.applyPreviewSceneJson(frame.wrappedSceneJson)
                    activity.applyPreviewNativeControls(frame.nativeControls)
                    // Touch control-plane binding to keep preview session synchronized with native bridge.
                    val handle = activity.currentAppHandle()
                    if (handle != 0L) {
                        IronsideControlPlaneNative.nativeExportNativeControlsJson(handle)
                    }
                },
                onRebuildingStatus = { status ->
                    activity.showPreviewStatusBanner(status)
                },
                onConnectionStateChanged = { connected, reason ->
                    if (connected) {
                        activity.showPreviewStatusBanner(null)
                    } else if (!reason.isNullOrEmpty()) {
                        activity.showPreviewStatusBanner(reason)
                    }
                },
            )
            activity.registerPreviewHooks(
                onPreviewUri = { uri -> host.connect(uri, activity.capturePreviewViewportJson()) },
                onDisconnect = { host.disconnect() },
                onControlEvent = { eventJson ->
                    if (!host.isConnected()) return@registerPreviewHooks
                    runCatching {
                        val ev = JSONObject(eventJson)
                        val wid = ev.optLong("widget_id", 0L)
                        val rev = ev.optLong("revision", 0L)
                        if (wid != 0L && rev > 0L) {
                            host.recordLocalNativeEdit(wid, rev)
                        }
                        val wrapped = JSONObject()
                            .put("type", "native_control")
                            .put("event", ev)
                        host.sendInputBatch(JSONArray().put(wrapped))
                    }
                },
            )
            val envUri = activity.intent?.getStringExtra("IRONSIDE_PREVIEW_URI")
            if (!envUri.isNullOrEmpty()) {
                host.connect(envUri, activity.capturePreviewViewportJson())
            }
            return host
        }
    }
}
