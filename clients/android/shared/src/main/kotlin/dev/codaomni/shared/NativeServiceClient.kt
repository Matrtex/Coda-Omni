// 一个沙盒复用同一服务连接，取消阻塞调用时按请求标识通知独立进程。
package dev.codaomni.shared

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.ServiceConnection
import android.os.Build
import android.os.IBinder
import android.os.Parcel
import android.os.Process
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.suspendCancellableCoroutine
import org.json.JSONObject
import java.util.UUID
import kotlin.coroutines.EmptyCoroutineContext

internal class NativeServiceClient(private val context: Context) : NativeTransport {
    override val targets: List<String>
        get() {
            val abis = if (Process.is64Bit()) Build.SUPPORTED_64_BIT_ABIS else Build.SUPPORTED_32_BIT_ABIS
            return when (abis.firstOrNull()) {
                "arm64-v8a" -> listOf("aarch64-linux-android", "android-arm64-v8a")
                "armeabi-v7a" -> listOf("armv7-linux-androideabi", "android-armeabi-v7a")
                "x86_64" -> listOf("x86_64-linux-android", "android-x86_64")
                "x86" -> listOf("i686-linux-android", "android-x86")
                else -> emptyList()
            }
        }

    private class Connection : ServiceConnection {
        val ready = CompletableDeferred<IBinder>()
        override fun onServiceConnected(name: ComponentName, service: IBinder) { ready.complete(service) }
        override fun onServiceDisconnected(name: ComponentName) { ready.cancel() }
        override fun onBindingDied(name: ComponentName) { ready.cancel() }
    }

    private var connection: Connection? = null
    private fun disconnect() {
        connection?.let { runCatching { context.unbindService(it) } }
        connection = null
    }

    override suspend fun send(module: NativeModule, method: String, params: JSONObject): JSONObject {
        val payload = params.toString().encodeToByteArray(throwOnInvalidSequence = true)
        require(payload.size <= MAX_RPC)
        val conn = connection ?: Connection().also {
            check(context.bindService(Intent(context, NativeAddonService::class.java), it, Context.BIND_AUTO_CREATE))
            connection = it
        }
        try {
            val service = conn.ready.await()
            check(service.isBinderAlive)
            // 服务仍在写文件时保留工作区，直到事务返回或进程退出。
            NativeWorkspace.retain(module.work)
            return suspendCancellableCoroutine { continuation ->
                val token = UUID.randomUUID().toString()
                continuation.invokeOnCancellation {
                    Dispatchers.IO.dispatch(EmptyCoroutineContext) {
                        val data = Parcel.obtain()
                        try {
                            data.writeString(token)
                            runCatching { service.transact(ABORT, data, null, IBinder.FLAG_ONEWAY) }
                        } finally {
                            data.recycle()
                        }
                    }
                }
                Dispatchers.IO.dispatch(EmptyCoroutineContext) {
                    if (!continuation.isActive) {
                        NativeWorkspace.finish(module.work)
                        return@dispatch
                    }
                    val data = Parcel.obtain()
                    val reply = Parcel.obtain()
                    try {
                        continuation.resumeWith(runCatching {
                            data.writeString(token)
                            data.writeString(module.library.absolutePath)
                            data.writeString(module.sha)
                            data.writeString(module.work.absolutePath)
                            data.writeString(method)
                            data.writeByteArray(payload)
                            check(service.transact(CALL, data, reply, 0))
                            JSONObject(requireNotNull(reply.createByteArray()).rpcText())
                        })
                    } finally {
                        NativeWorkspace.finish(module.work)
                        reply.recycle()
                        data.recycle()
                    }
                }
            }
        } catch (e: Exception) {
            if (e !is kotlinx.coroutines.CancellationException) disconnect()
            throw e
        }
    }

    override fun close() = disconnect()
}
