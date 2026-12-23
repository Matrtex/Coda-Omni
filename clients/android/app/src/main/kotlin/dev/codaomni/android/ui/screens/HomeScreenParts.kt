// Android 主页动态平台切换轨道与纯净空态引导卡片组件。

package dev.codaomni.android.ui.screens

import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.spring
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.CodaIcon
import dev.codaomni.android.ui.components.CodaIconKind
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.PlatformLogoIcon
import dev.codaomni.android.ui.components.iosLiquidGlass

internal data class PlatformRailSpec(
    val id: String,
    val label: String,
    val iconUrl: String? = null,
    val brandColor: String? = null,
    val glyph: String? = null,
)

@Composable
internal fun HomePlatformRail(
    railState: LazyListState,
    railSpecs: List<PlatformRailSpec>,
    selectedSourceId: String,
    spec: LiquidGlassSpec,
    onSelect: (Int, String) -> Unit,
) {
    LazyRow(
        state = railState,
        contentPadding = PaddingValues(horizontal = 4.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        modifier = Modifier
            .fillMaxWidth()
            .graphicsLayer(compositingStrategy = CompositingStrategy.Offscreen)
            .drawWithContent {
                drawContent()
                drawRect(
                    brush = Brush.horizontalGradient(
                        0.0f to Color.Transparent,
                        0.04f to Color.Black,
                        0.91f to Color.Black,
                        1.0f to Color.Transparent,
                    ),
                    blendMode = BlendMode.DstIn,
                )
            },
    ) {
        itemsIndexed(railSpecs) { idx, railItem ->
            val active = selectedSourceId == railItem.id
            val chipShape = IosSquircleShape(13.dp)
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                modifier = Modifier
                    .height(36.dp)
                    .clip(chipShape)
                    .background(if (active) spec.activePillBg else spec.surfaceCardBg)
                    .clickable { onSelect(idx, railItem.id) }
                    .animateContentSize(
                        animationSpec = spring(
                            dampingRatio = Spring.DampingRatioLowBouncy,
                            stiffness = Spring.StiffnessMediumLow,
                        ),
                    )
                    .padding(horizontal = if (active) 12.dp else 10.dp),
            ) {
                if (railItem.id == "aggregate") {
                    CodaIcon(
                        kind = CodaIconKind.AllPlatforms,
                        tint = if (active) spec.foregroundInk else spec.secondaryInk,
                        size = 17.dp,
                        active = active,
                    )
                } else {
                    PlatformLogoIcon(
                        sourceId = railItem.id,
                        name = railItem.label,
                        size = 18.dp,
                        radius = 5.dp,
                        iconUrl = railItem.iconUrl,
                        brandColorHex = railItem.brandColor,
                        glyph = railItem.glyph,
                    )
                }
                if (active) {
                    Text(
                        text = railItem.label,
                        color = spec.foregroundInk,
                        fontSize = 12.5.sp,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 1,
                        softWrap = false,
                    )
                }
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun HomeEmptyStateCard(
    hasInstalledPlatforms: Boolean,
    isLight: Boolean,
    spec: LiquidGlassSpec,
    onOpenPlatforms: () -> Unit,
    onRetry: () -> Unit,
    onImportLocalAudio: () -> Unit,
) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .iosLiquidGlass(
                cornerRadius = 22.dp,
                tintAlpha = if (isLight) 0.80f else 0.36f,
                elevation = if (isLight) 10.dp else 8.dp,
                isLight = isLight,
            )
            .padding(horizontal = 24.dp, vertical = 34.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        CodaSfIcon(glyph = CodaSfGlyph.MusicNote, tint = spec.mutedInk, size = 34.dp)
        Spacer(modifier = Modifier.height(10.dp))
        if (!hasInstalledPlatforms) {
            Text("欢迎使用 Coda-Omni 纯净播放器", color = spec.foregroundInk, fontSize = 16.sp, fontWeight = FontWeight.SemiBold)
            Spacer(modifier = Modifier.height(6.dp))
            Text("本体不含内置商业音乐源；前往插件中心按需下载平台，或直接导入本地无损音频", color = spec.secondaryInk, fontSize = 12.5.sp)
            Spacer(modifier = Modifier.height(16.dp))
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Button(
                    onClick = onOpenPlatforms,
                    shape = IosSquircleShape(99.dp),
                    colors = ButtonDefaults.buttonColors(containerColor = spec.primaryCtaBg, contentColor = spec.primaryCtaFg),
                ) { Text("下载平台插件", fontWeight = FontWeight.SemiBold, maxLines = 1, softWrap = false) }
                Button(
                    onClick = onImportLocalAudio,
                    shape = IosSquircleShape(99.dp),
                    colors = ButtonDefaults.buttonColors(containerColor = spec.secondaryCtaBg, contentColor = spec.secondaryCtaFg),
                ) { Text("导入本地音频", maxLines = 1, softWrap = false) }
            }
        } else {
            Text("暂未加载到网络推荐", color = spec.foregroundInk, fontSize = 16.sp, fontWeight = FontWeight.SemiBold)
            Spacer(modifier = Modifier.height(6.dp))
            Text("请检查网络连接后点击重试，或直接导入本机无损音频", color = spec.secondaryInk, fontSize = 12.5.sp)
            Spacer(modifier = Modifier.height(16.dp))
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Button(
                    onClick = onRetry,
                    shape = IosSquircleShape(99.dp),
                    colors = ButtonDefaults.buttonColors(containerColor = spec.primaryCtaBg, contentColor = spec.primaryCtaFg),
                ) { Text("重试加载", fontWeight = FontWeight.SemiBold, maxLines = 1, softWrap = false) }
                Button(
                    onClick = onImportLocalAudio,
                    shape = IosSquircleShape(99.dp),
                    colors = ButtonDefaults.buttonColors(containerColor = spec.secondaryCtaBg, contentColor = spec.secondaryCtaFg),
                ) { Text("导入本地音频", maxLines = 1, softWrap = false) }
            }
        }
    }
}
