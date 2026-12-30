// 媒体只读调用可随请求取消，登录和写操作保持独立。
package dev.codaomni.shared

internal fun isMediaRead(capability: String, method: String): Boolean = when (capability) {
    "search@1" -> true
    "recommendations@1", "recommend@1", "explore@1" -> method in setOf("getRecommendations", "getHome", "getRecommend", "getHotKeywords")
    "lyrics@1" -> method == "getLyrics"
    "catalog@1" -> method == "getAlbumTracksPage" || method == "getAlbumDetail"
    "album@1", "detail@1" -> method == "getAlbumDetail"
    "playback.audio@1" -> method in setOf("getTrackQualities", "getAudioSource", "resolve", "prefetchTrack", "stream_fetch_segment")
    "coda.comments@1", "comments@1" -> method == "getComments" || method == "getSongComments"
    else -> false
}
