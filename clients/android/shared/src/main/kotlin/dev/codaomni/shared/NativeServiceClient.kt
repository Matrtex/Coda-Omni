// 控制调用和各分段流分进程绑定。事务退出后才归还服务槽，取消只命中对应令牌。
package dev.codaomni.shared

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.ServiceConnection
import android.os.IBinder
import android.os.Parcel
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.suspendCancellableCoroutine
import org.json.JSONObject
import java.util.UUID
import kotlin.coroutines.EmptyCoroutineContext

internal class NativeServiceClient(
    private val context: Context,
    private val serviceType: Class<out NativeAddonService> = NativeAddonService::class.java,
) : NativeTransport {
    private companion object {
        val available = mutableSetOf<Class<out NativeAddonService>>(
            StreamServiceA::class.java, StreamServiceB::class.java, StreamServiceC::class.java,
        )
    }

    override fun forStream(): NativeTransport = synchronized(available) {
        val type = available.firstOrNull() ?: throw PluginNativeException("native-busy", "分段进程已满，请稍后重试")
        available.remove(type)
        NativeServiceClient(context, type)
    }

    override val targets = androidTargets(processAbi())

    private class Connection : ServiceConnection {
        val ready = CompletableDeferred<IBinder>()
        override fun onServiceConnected(name: ComponentName, service: IBinder) { ready.complete(service) }
        override fun onServiceDisconnected(name: ComponentName) { ready.cancel() }
        override fun onBindingDied(name: ComponentName) { ready.cancel() }
    }

    private var connection: Connection? = null
    private var opening: Pair<IBinder, String>? = null
    private var inFlight = 0
    private var retired = false

    @Synchronized
    private fun finish() {
        inFlight--
        if (retired && inFlight == 0) {
            disconnect()
            if (serviceType != NativeAddonService::class.java) synchronized(available) { available.add(serviceType) }
        }
    }

    @Synchronized
    override fun close() {
        if (retired) return
        retired = true
        inFlight++
        val pending = opening
        if (pending == null) finish() else Dispatchers.IO.dispatch(EmptyCoroutineContext) {
            try { abort(pending.first, pending.second) } finally { finish() }
        }
    }

    private fun control(service: IBinder, token: String, code: Int) {
        val data = Parcel.obtain()
        val reply = Parcel.obtain()
        try {
            data.writeString(token)
            check(service.transact(code, data, reply, 0))
        } finally {
            reply.recycle()
            data.recycle()
        }
    }

    private fun abort(service: IBinder, token: String) {
        runCatching { control(service, token, ABORT) }
    }

    private fun disconnect() {
        connection?.let { runCatching { context.unbindService(it) } }
        connection = null
    }

    override suspend fun send(module: NativeModule, method: String, params: JSONObject): JSONObject {
        val payload = params.toString().encodeToByteArray(throwOnInvalidSequence = true)
        require(payload.size <= MAX_RPC)
        val conn = connection ?: Connection().also {
            check(context.bindService(Intent(context, serviceType), it, Context.BIND_AUTO_CREATE))
            connection = it
        }
        try {
            val service = conn.ready.await()
            check(service.isBinderAlive)
            // 服务仍在写文件时保留工作区，直到事务返回或进程退出。
            val token = UUID.randomUUID().toString()
            synchronized(this) {
                check(!retired)
                NativeWorkspace.retain(module.work)
                inFlight++
                if (method == "stream_open") opening = service to token
            }
            return suspendCancellableCoroutine { continuation ->
                Dispatchers.IO.dispatch(EmptyCoroutineContext) {
                    val data = Parcel.obtain()
                    val reply = Parcel.obtain()
                    try {
                        continuation.resumeWith(runCatching {
                            control(service, token, RESERVE)
                            continuation.invokeOnCancellation {
                                Dispatchers.IO.dispatch(EmptyCoroutineContext) { abort(service, token) }
                            }
                            if (!continuation.isActive) {
                                abort(service, token)
                                throw kotlinx.coroutines.CancellationException()
                            }
                            data.writeString(token)
                            data.writeString(module.library.absolutePath)
                            data.writeString(module.sha)
                            data.writeString(module.work.absolutePath)
                            data.writeString(method)
                            data.writeByteArray(payload)
                            check(service.transact(CALL, data, reply, 0))
                            val result = JSONObject(requireNotNull(reply.createByteArray()).rpcText())
                            if (method == "stream_close" && result.opt("ok") == true) synchronized(this) {
                                opening = null
                            }
                            result
                        })
                    } finally {
                        NativeWorkspace.finish(module.work)
                        reply.recycle()
                        data.recycle()
                        finish()
                    }
                }
            }
        } catch (e: Exception) {
            if (e !is kotlinx.coroutines.CancellationException && serviceType == NativeAddonService::class.java) disconnect()
            throw e
        }
    }
}
