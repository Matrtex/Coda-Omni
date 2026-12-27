// 主界面贴底玻璃栏，播放器与三个主页签、搜索入口各自保留独立触区。
package dev.codaomni.android.ui.components

import dev.codaomni.android.LocalPane
import androidx.compose.material3.IconButton
import androidx.compose.ui.platform.LocalDensity
import android.graphics.BlendMode
import android.graphics.RenderEffect
import android.graphics.Shader
import android.os.Build
import androidx.compose.foundation.background
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.asComposeRenderEffect
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.ceil
import kotlin.math.roundToInt

private data class DockItem(val id: String, val label: String, val icon: CodaIconKind)

private val dockItems = listOf(
    DockItem("home", "主页", CodaIconKind.Home),
    DockItem("discover", "新发现", CodaIconKind.Explore),
    DockItem("plugins", "我的", CodaIconKind.Platforms),
    DockItem("search", "搜索", CodaIconKind.Search),
)

// 胶囊在容器中垂直居中。内容从玻璃上沿开始渐隐，在中线处回到页面底色。
internal val DockCapsuleEmbed = 32.dp
internal val DockCapsuleHeight = 56.dp
private val fadeStart = DockCapsuleEmbed - DockCapsuleHeight / 2

@Composable
internal fun LiquidGlassDock(
    playerExpanded: Boolean,
    activeTab: String,
    onSelectTab: (String) -> Unit,
    modifier: Modifier = Modifier,
    spec: LiquidGlassSpec = LocalGlassSpec.current,
    safeInsets: WindowInsets = WindowInsets.safeDrawing,
    onCompactPlayer: () -> Unit = {},
    miniPlayer: @Composable () -> Unit,
) {
    val sides = safeInsets.only(WindowInsetsSides.Horizontal)
    val density = LocalDensity.current
    val pane = LocalPane.current
    val bottomInset = with(density) {
        (safeInsets.getBottom(this) - pane.margins.getBottom(this)).coerceAtLeast(0).toDp()
    }
    // 导航栏留足底部空间，使播放胶囊下沿与四个入口之间有清晰呼吸间距。
    val actionHeight = maxOf(54.dp, 33.dp + with(LocalDensity.current) { 14.sp.toDp() })
    if (pane.short) {
        Row(
            modifier.fillMaxWidth().pageBackground(spec).windowInsetsPadding(sides)
                .padding(bottom = bottomInset).height(actionHeight),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            DockActions(activeTab, onSelectTab, spec, Modifier.weight(1f))
            IconButton(onClick = onCompactPlayer) {
                CodaSfIcon(CodaSfGlyph.MusicNote, contentDescription = "打开播放台", tint = spec.foregroundInk, size = 22.dp)
            }
        }
        return
    }
    val navHeight = actionHeight + 40.dp + bottomInset
    val totalHeight = DockCapsuleEmbed + navHeight
    BoxWithConstraints(modifier.fillMaxWidth()) {
        val sidePadding = sides.asPaddingValues()
        val direction = LocalLayoutDirection.current
        val usableWidth = (maxWidth - sidePadding.calculateLeftPadding(direction) - sidePadding.calculateRightPadding(direction))
            .coerceAtLeast(0.dp)
        // 播放胶囊左右各留约 5% 边距，完整圆角悬浮跨越内容渐隐区与底栏上沿。
        val capsuleHorizontalMargin = usableWidth * 0.05f

        Box(Modifier.fillMaxWidth().height(totalHeight)) {
            Box(
                Modifier.fillMaxSize()
                    .dockBlur()
                    .pageBackground(spec) {
                        verticalMask(
                            fadeStart.toPx(), DockCapsuleEmbed.toPx(),
                            0f to 0f, 0.1f to 0.028f, 0.25f to 0.156f, 0.5f to 0.5f,
                            0.75f to 0.844f, 0.9f to 0.972f, 1f to 1f,
                        )
                    },
            ) {
                DockActions(
                    activeTab, onSelectTab, spec,
                    Modifier.align(Alignment.BottomCenter)
                        .fillMaxWidth()
                        .windowInsetsPadding(sides)
                        .padding(bottom = bottomInset)
                        .height(actionHeight),
                )
            }
            // 播放胶囊垂直中心落在内容与底栏过渡处，完整圆角与液态玻璃连续一体。
            Box(
                Modifier.align(Alignment.TopCenter)
                    .fillMaxWidth()
                    .windowInsetsPadding(sides)
                    .padding(horizontal = capsuleHorizontalMargin)
                    .height(DockCapsuleEmbed * 2),
            ) {
                miniPlayer()
            }
        }
    }
}

@Composable
private fun Modifier.dockBlur(): Modifier {
    val backdrop = LocalLiquidGlassBackdrop.current
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S || backdrop == null) return this

    val band = rememberGraphicsLayer()
    var origin by remember { mutableStateOf(Offset.Unspecified) }
    return onGloballyPositioned { origin = it.positionInRoot() }
        .drawWithCache {
            if (origin == Offset.Unspecified || backdrop.sizePx.width < 2) return@drawWithCache onDrawBehind {}
            val top = fadeStart.roundToPx()
            val bottom = DockCapsuleEmbed.roundToPx()
            val height = bottom - top
            val relative = origin - backdrop.originInRoot
            // 仅模糊窄带，限制横向采样，避免高亮封面向两侧空白处散光。
            val radius = 3.dp.toPx()
            val bleed = ceil(radius * 2f).toInt()
            val bounds = IntSize(size.width.roundToInt() + bleed * 2, height + bleed * 2)
            val feather = verticalMask(
                bleed.toFloat(), (bleed + height).toFloat(),
                0f to 0f, 0.15f to 0.10f, 0.50f to 0.80f, 1f to 1f,
            )
            // 页面底纹在取景层外。用原内容的覆盖范围裁掉模糊溢出，留白处仍显示原始底纹。
            val contentBlur = RenderEffect.createBlendModeEffect(
                RenderEffect.createOffsetEffect(0f, 0f),
                RenderEffect.createBlurEffect(1.5.dp.toPx(), radius, Shader.TileMode.CLAMP),
                BlendMode.SRC_IN,
            )
            band.renderEffect = RenderEffect.createBlendModeEffect(
                contentBlur,
                RenderEffect.createShaderEffect(feather),
                BlendMode.DST_IN,
            ).asComposeRenderEffect()
            var recorded = -1L
            onDrawBehind {
                val revision = backdrop.revision
                if (recorded != revision) {
                    band.record(size = bounds) {
                        translate(bleed - relative.x, bleed - top - relative.y) {
                            drawLayer(backdrop.layer)
                        }
                    }
                    recorded = revision
                }
                clipRect(top = top.toFloat(), bottom = bottom.toFloat()) {
                    translate(-bleed.toFloat(), (top - bleed).toFloat()) { drawLayer(band) }
                }
            }
        }
}

@Composable
private fun DockActions(
    activeTab: String,
    onSelectTab: (String) -> Unit,
    spec: LiquidGlassSpec,
    modifier: Modifier,
) {
    val pane = LocalPane.current
    val tabWidth = (pane.width - if (pane.short) 49.dp else 1.dp) / dockItems.size
    val labelSize = with(LocalDensity.current) { minOf(11f, (tabWidth.coerceAtLeast(48.dp) / 3.2f).toSp().value).sp }
    Row(
        modifier.selectableGroup(),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        dockItems.forEach { item ->
            if (item.id == "search") {
                Spacer(Modifier.width(1.dp).height(24.dp).background(spec.inputFocusBorder))
            }
            val selected = activeTab == item.id
            // 仅用字体/图标颜色区分 Active：高亮亮色 vs 非 Active 暗淡灰。
            val ink = if (selected) spec.activeAccent else spec.mutedInk.copy(alpha = 0.55f)
            val interaction = remember { MutableInteractionSource() }
            Column(
                modifier = Modifier.weight(1f)
                    .selectable(
                        selected = selected,
                        interactionSource = interaction,
                        indication = null,
                        role = Role.Tab,
                        onClick = { onSelectTab(item.id) },
                    )
                    .heightIn(min = 54.dp)
                    .padding(top = 4.dp, bottom = 4.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.Center,
            ) {
                CodaIcon(kind = item.icon, tint = ink, size = 22.dp)
                Spacer(Modifier.height(3.dp))
                Text(
                    text = item.label,
                    color = ink,
                    fontSize = labelSize,
                    lineHeight = 14.sp,
                    fontWeight = FontWeight.Medium,
                    textAlign = TextAlign.Center,
                    maxLines = 1,
                    softWrap = false,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}
