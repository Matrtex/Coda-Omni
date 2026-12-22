// Android 聚合搜索页视图：按平台实时随机热搜词横向渐隐滑动条 + 本地与多平台联合搜索（全面适配深浅液态玻璃规范）。

package dev.codaomni.android.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.CodaIcon
import dev.codaomni.android.ui.components.CodaIconKind
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.PlatformLogoIcon
import dev.codaomni.android.ui.components.TrackLazyList
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.SongModel

private val SEARCH_PLATFORMS = listOf(
    "aggregate" to "综合",
    "netease" to "网易云",
    "qqmusic" to "QQ音乐",
    "kugou" to "酷狗",
    "kuwo" to "酷我",
    "qishui" to "汽水",
    "itunes" to "Apple",
    "bilibili" to "B站音乐",
)

@Composable
fun SearchScreen(
    bridge: BridgeApiClient,
    bridgeOnline: Boolean,
    keyword: String,
    onKeywordChange: (String) -> Unit,
    results: List<SongModel>,
    activeSongKey: String?,
    isPlaying: Boolean,
    isLight: Boolean,
    onSearch: () -> Unit,
    onPlayIndex: (Int) -> Unit,
    onEnqueueNext: (SongModel) -> Unit,
) {
    val spec = LiquidGlassSpec.of(isLight)
    val inputShape = IosSquircleShape(16.dp)
    var selectedSourceId by remember { mutableStateOf("aggregate") }
    var hotKeywords by remember { mutableStateOf<List<String>>(emptyList()) }
    var discoveryTopic by remember { mutableStateOf("") }
    var discoverySongs by remember { mutableStateOf<List<SongModel>>(emptyList()) }
    var discoveryNonce by remember { mutableIntStateOf(0) }

    LaunchedEffect(selectedSourceId, bridgeOnline, discoveryNonce) {
        if (!bridgeOnline) {
            hotKeywords = emptyList()
            discoverySongs = emptyList()
            discoveryTopic = ""
            return@LaunchedEffect
        }
        val fetched = bridge.fetchHotSearchKeywords(selectedSourceId)
        hotKeywords = fetched
        if (keyword.isBlank() && fetched.isNotEmpty()) {
            val pool = fetched.filter { it != discoveryTopic }.ifEmpty { fetched }
            val picked = pool.random()
            discoveryTopic = picked
            discoverySongs = bridge.aggregateSearchSongs(picked).shuffled()
        }
    }

    Column(modifier = Modifier.fillMaxSize()) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Row(
                modifier = Modifier
                    .weight(1f)
                    .height(46.dp)
                    .clip(inputShape)
                    .background(spec.inputBg)
                    .then(
                        if (!spec.isLight) Modifier.border(0.75.dp, spec.inputBorder, inputShape) else Modifier,
                    )
                    .padding(start = 14.dp, end = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                CodaIcon(kind = CodaIconKind.Search, tint = spec.mutedInk, size = 18.dp)
                Box(modifier = Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
                    if (keyword.isEmpty()) {
                        Text(
                            text = "搜索歌曲、歌手或专辑…",
                            color = spec.mutedInk,
                            fontSize = 14.sp,
                        )
                    }
                    BasicTextField(
                        value = keyword,
                        onValueChange = onKeywordChange,
                        singleLine = true,
                        textStyle = TextStyle(color = spec.foregroundInk, fontSize = 14.sp),
                        cursorBrush = SolidColor(spec.foregroundInk),
                        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                        keyboardActions = KeyboardActions(onSearch = { onSearch() }),
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
                if (keyword.isNotEmpty()) {
                    IconButton(onClick = { onKeywordChange("") }, modifier = Modifier.size(30.dp)) {
                        Icon(
                            imageVector = Icons.Rounded.Close,
                            contentDescription = "清空",
                            tint = spec.mutedInk,
                            modifier = Modifier.size(16.dp),
                        )
                    }
                }
            }

            Box(
                modifier = Modifier
                    .height(46.dp)
                    .clip(IosSquircleShape(16.dp))
                    .background(spec.primaryCtaBg)
                    .clickable(onClick = onSearch)
                    .padding(horizontal = 18.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    text = "搜索",
                    color = spec.primaryCtaFg,
                    fontSize = 14.sp,
                    fontWeight = FontWeight.SemiBold,
                )
            }
        }

        // 按平台实时随机热门搜索词横向渐隐滑动条（绝不写死固定词条）
        if (hotKeywords.isNotEmpty()) {
            Spacer(modifier = Modifier.height(10.dp))
            LazyRow(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                contentPadding = PaddingValues(end = 36.dp),
                modifier = Modifier
                    .fillMaxWidth()
                    .graphicsLayer(compositingStrategy = CompositingStrategy.Offscreen)
                    .drawWithContent {
                        drawContent()
                        drawRect(
                            brush = Brush.horizontalGradient(
                                0.0f to Color.Black,
                                0.86f to Color.Black,
                                1.0f to Color.Transparent,
                            ),
                            blendMode = BlendMode.DstIn,
                        )
                    },
            ) {
                items(hotKeywords, key = { it }) { kw ->
                    Box(
                        modifier = Modifier
                            .clip(IosSquircleShape(99.dp))
                            .background(spec.secondaryCtaBg)
                            .clickable {
                                onKeywordChange(kw)
                                onSearch()
                            }
                            .padding(horizontal = 13.dp, vertical = 7.dp),
                    ) {
                        Text(
                            text = kw,
                            color = spec.foregroundInk,
                            fontSize = 12.5.sp,
                            fontWeight = FontWeight.Medium,
                        )
                    }
                }
            }
        }

        Spacer(modifier = Modifier.height(10.dp))

        // 平台切换行：切换后即时刷新该平台的随机热搜词
        LazyRow(
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            contentPadding = PaddingValues(end = 24.dp),
            modifier = Modifier.fillMaxWidth(),
        ) {
            items(SEARCH_PLATFORMS, key = { it.first }) { (sid, label) ->
                val active = selectedSourceId == sid
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    modifier = Modifier
                        .clip(IosSquircleShape(99.dp))
                        .background(if (active) spec.primaryCtaBg else spec.surfaceCardBg)
                        .clickable { selectedSourceId = sid }
                        .padding(horizontal = 13.dp, vertical = 7.dp),
                ) {
                    if (sid != "aggregate") {
                        PlatformLogoIcon(sourceId = sid, name = label, size = 16.dp, radius = 4.5.dp)
                    }
                    Text(
                        text = label,
                        color = if (active) spec.primaryCtaFg else spec.foregroundInk,
                        fontSize = 12.sp,
                        fontWeight = if (active) FontWeight.SemiBold else FontWeight.Medium,
                    )
                }
            }
        }

        Spacer(modifier = Modifier.height(12.dp))

        val showingDiscovery = keyword.isBlank() && discoverySongs.isNotEmpty()
        val displaySongs = if (showingDiscovery) discoverySongs else results
        if (showingDiscovery && discoveryTopic.isNotEmpty()) {
            Row(
                modifier = Modifier.fillMaxWidth().padding(bottom = 8.dp, start = 2.dp, end = 2.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Text(
                    text = "随机探索 · 热门主题「$discoveryTopic」",
                    color = spec.secondaryInk,
                    fontSize = 12.5.sp,
                )
                Text(
                    text = "↻ 换一批",
                    color = spec.foregroundInk,
                    fontSize = 12.sp,
                    fontWeight = FontWeight.Medium,
                    modifier = Modifier.clickable { discoveryNonce += 1 }.padding(horizontal = 6.dp, vertical = 2.dp),
                )
            }
        }

        if (displaySongs.isEmpty()) {
            Text(
                text = if (keyword.isBlank()) "轻点上方热门搜索词，或输入关键词跨平台联合搜索" else "暂无匹配曲目，请尝试更换关键词",
                color = spec.secondaryInk,
                fontSize = 13.sp,
                modifier = Modifier.padding(top = 18.dp, start = 4.dp),
            )
        } else {
            TrackLazyList(
                songs = displaySongs,
                activeSongKey = activeSongKey,
                isPlaying = isPlaying,
                isLight = isLight,
                onPlay = { idx ->
                    if (showingDiscovery && idx in discoverySongs.indices) {
                        onEnqueueNext(discoverySongs[idx])
                    } else {
                        onPlayIndex(idx)
                    }
                },
                onEnqueueNext = onEnqueueNext,
            )
        }
    }
}
