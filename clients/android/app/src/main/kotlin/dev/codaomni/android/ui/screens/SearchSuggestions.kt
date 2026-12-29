// 输入联想只查本地快照，切词或失焦即取消尚未发布的建议。
package dev.codaomni.android.ui.screens

import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import dev.codaomni.android.AppFeedState
import dev.codaomni.android.SUGGEST_DELAY_MS
import dev.codaomni.android.localSuggestions
import dev.codaomni.android.ui.components.HotKeywordStrip
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.shared.SongModel
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext

@Composable
internal fun SearchSuggestions(
    keyword: String,
    hot: List<String>,
    tracks: List<SongModel>,
    feed: AppFeedState,
    spec: LiquidGlassSpec,
    overArtwork: Boolean,
    select: (String) -> Unit,
) {
    var suggestions by remember(keyword, hot) { mutableStateOf(emptyList<String>()) }
    val likes = feed.library.likes
    val localLists = dev.codaomni.android.LocalActions.current?.store?.lists.orEmpty()
    val playlists = feed.library.playlists + localLists.map {
        dev.codaomni.shared.PlaylistItemModel(it.id, name = it.title, isCloud = false)
    }
    LaunchedEffect(keyword, hot, likes, playlists, tracks.size, feed.cachedSearch, feed.homeBundle) {
        if (keyword.isBlank()) return@LaunchedEffect
        delay(SUGGEST_DELAY_MS)
        val local = tracks.toList()
        val home = feed.homeBundle
        val cache = feed.cachedSearch + home.albums.map { it.name } + feed.discoverArtists.map { it.name }
        val history = feed.history
        suggestions = withContext(Dispatchers.Default) {
            localSuggestions(keyword, history, hot, local + likes + home.tracks + localLists.flatMap { it.songs }, playlists + home.playlists, cache)
        }
    }
    val visible = if (keyword.isBlank()) hot.distinct() else suggestions
    if (visible.isNotEmpty()) {
        Spacer(Modifier.height(10.dp))
        HotKeywordStrip(keywords = visible, spec = spec, overArtwork = overArtwork, onSelectKeyword = select)
    }
}
