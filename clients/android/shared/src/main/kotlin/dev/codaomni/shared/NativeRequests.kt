// Binder 同步调用前先登记令牌，取消可能先于实际调用或晚于打开回执到达。
package dev.codaomni.shared

internal class NativeRequests {
    private val reserved = mutableSetOf<String>()
    private val running = mutableSetOf<String>()
    private val streams = mutableMapOf<String, String>()

    @Synchronized
    fun reserve(token: String) {
        check(reserved.add(token))
    }

    @Synchronized
    fun begin(token: String): Boolean = reserved.remove(token) && running.add(token)

    @Synchronized
    fun opened(token: String, work: String) {
        check(token in running)
        streams[work] = token
    }

    @Synchronized
    fun closed(work: String) { streams.remove(work) }

    @Synchronized
    fun finish(token: String) { running.remove(token) }

    @Synchronized
    fun abort(token: String, terminate: () -> Unit) {
        reserved.remove(token)
        if (token in running || token in streams.values) terminate()
    }
}
