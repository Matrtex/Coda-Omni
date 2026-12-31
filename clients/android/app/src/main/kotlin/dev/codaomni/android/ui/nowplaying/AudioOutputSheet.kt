// Android 正在播放页可交互音频输出与实时媒体音量液态玻璃浮层（支持系统输出切换器、已连接设备列表与蓝牙快捷跳转）。

package dev.codaomni.android.ui.nowplaying

import dev.codaomni.android.ui.components.iosTactileClickable
import dev.codaomni.android.ui.components.compactGlass
import android.media.AudioDeviceCallback
import android.media.AudioDeviceInfo
import android.media.AudioManager
import android.os.Handler
import android.os.Looper
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.playback.AudioOutputDeviceItem
import dev.codaomni.android.playback.OemMediaCompat
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.iosLiquidGlass
import kotlin.math.roundToInt

/** 实时监听系统音频输出路由变化（蓝牙耳机 / 有线耳机 / USB DAC / 扬声器拔插即时刷新标签）。 */
@Composable
internal fun rememberLiveAudioOutputLabel(refreshKey: Any? = Unit): String {
    val context = LocalContext.current
    var label by remember(refreshKey) { mutableStateOf(OemMediaCompat.currentAudioOutputLabel(context)) }
    DisposableEffect(context) {
        val am = context.getSystemService(AudioManager::class.java)
        val callback = object : AudioDeviceCallback() {
            override fun onAudioDevicesAdded(addedDevices: Array<out AudioDeviceInfo>?) {
                label = OemMediaCompat.currentAudioOutputLabel(context)
            }
            override fun onAudioDevicesRemoved(removedDevices: Array<out AudioDeviceInfo>?) {
                label = OemMediaCompat.currentAudioOutputLabel(context)
            }
        }
        runCatching { am?.registerAudioDeviceCallback(callback, Handler(Looper.getMainLooper())) }
        onDispose { runCatching { am?.unregisterAudioDeviceCallback(callback) } }
    }
    return label
}

/** 音频输出胶囊正上方弹性展开的统一液态玻璃音频输出与音量面板。 */
@Composable
internal fun AudioOutputPickerDropdown(
    visible: Boolean,
    onDismiss: () -> Unit,
    modifier: Modifier = Modifier,
    onInteraction: () -> Unit = {},
) {
    val panel = dev.codaomni.android.ui.components.LocalGlassSpec.current
    val context = LocalContext.current
    val audioManager = remember(context) { context.getSystemService(AudioManager::class.java) }
    var devices by remember { mutableStateOf<List<AudioOutputDeviceItem>>(emptyList()) }
    var volumeFraction by remember { mutableFloatStateOf(0.5f) }

    LaunchedEffect(visible) {
        if (visible) {
            devices = OemMediaCompat.listAudioOutputDevices(context)
            if (audioManager != null) {
                val maxVol = audioManager.getStreamMaxVolume(AudioManager.STREAM_MUSIC).coerceAtLeast(1)
                val curVol = audioManager.getStreamVolume(AudioManager.STREAM_MUSIC).coerceIn(0, maxVol)
                volumeFraction = curVol.toFloat() / maxVol.toFloat()
            }
        }
    }

    AnimatedVisibility(
        visible = visible,
        modifier = modifier,
        enter = expandVertically(
            expandFrom = Alignment.Bottom,
            clip = false,
            animationSpec = spring(dampingRatio = 0.74f, stiffness = 400f),
        ) + scaleIn(
            initialScale = 0.92f,
            transformOrigin = TransformOrigin(0.5f, 1f),
            animationSpec = spring(dampingRatio = 0.74f, stiffness = 400f),
        ) + fadeIn(tween(150)),
        exit = shrinkVertically(
            shrinkTowards = Alignment.Bottom,
            clip = false,
            animationSpec = tween(150),
        ) + fadeOut(tween(130)),
    ) {
        Column(
            modifier = Modifier
                .padding(horizontal = 28.dp)
                .widthIn(min = 232.dp, max = 268.dp)
                .iosLiquidGlass(
                    cornerRadius = 20.dp,
                    tintAlpha = 0.90f,
                    elevation = 22.dp,
                    isLight = panel.isLight,
                )
                .clip(IosSquircleShape(20.dp))
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 12.dp, vertical = 12.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth().padding(horizontal = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Text(
                    text = "音频输出与音量",
                    color = panel.secondaryInk,
                    fontSize = 11.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    softWrap = false,
                )
                Text(
                    text = "${(volumeFraction * 100f).roundToInt()}%",
                    color = panel.secondaryInk,
                    fontSize = 11.sp,
                    fontWeight = FontWeight.Medium,
                    maxLines = 1,
                    softWrap = false,
                )
            }

            // 实时媒体音量滑动调节
            Slider(
                value = volumeFraction,
                onValueChange = { next ->
                    onInteraction()
                    volumeFraction = next.coerceIn(0f, 1f)
                    if (audioManager != null) {
                        val maxVol = audioManager.getStreamMaxVolume(AudioManager.STREAM_MUSIC).coerceAtLeast(1)
                        val target = (volumeFraction * maxVol).roundToInt().coerceIn(0, maxVol)
                        runCatching { audioManager.setStreamVolume(AudioManager.STREAM_MUSIC, target, 0) }
                    }
                },
                colors = SliderDefaults.colors(
                    thumbColor = panel.activeAccent,
                    activeTrackColor = panel.activeAccent.copy(alpha = 0.92f),
                    inactiveTrackColor = panel.activeAccent.copy(alpha = 0.22f),
                ),
                modifier = Modifier.fillMaxWidth().height(26.dp),
            )

            // 当前可用输出硬件列表
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                devices.forEach { dev ->
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(IosSquircleShape(12.dp))
                            .background(if (dev.isActive) panel.activeAccent.copy(alpha = 0.16f) else Color.Transparent)
                            .iosTactileClickable {
                                if (!dev.isActive) {
                                    if (!OemMediaCompat.openSystemAudioOutputSwitcher(context)) {
                                        OemMediaCompat.openSoundOrVolumePanel(context)
                                    }
                                }
                                onDismiss()
                            }
                            .padding(horizontal = 10.dp, vertical = 8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        CodaSfIcon(
                            glyph = CodaSfGlyph.Headphones,
                            tint = if (dev.isActive) panel.activeAccent else panel.secondaryInk,
                            size = 15.dp,
                        )
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = dev.name,
                                color = if (dev.isActive) panel.activeAccent else panel.activeAccent.copy(alpha = 0.86f),
                                fontSize = 12.5.sp,
                                fontWeight = if (dev.isActive) FontWeight.Bold else FontWeight.Medium,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                text = dev.typeLabel,
                                color = panel.secondaryInk,
                                fontSize = 10.5.sp,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        if (dev.isActive) {
                            Box(
                                modifier = Modifier
                                    .size(7.dp)
                                    .clip(CircleShape)
                                    .background(Color(0xFF4ADE80)),
                            )
                        }
                    }
                }
            }

            // 底部快捷操作：原生系统输出切换器 + 蓝牙设备设置
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Box(
                    modifier = Modifier
                        .weight(1f)
                        .compactGlass(panel.isLight)
                        .background(panel.activeAccent.copy(alpha = 0.16f))
                        .iosTactileClickable {
                            if (!OemMediaCompat.openSystemAudioOutputSwitcher(context)) {
                                OemMediaCompat.openSoundOrVolumePanel(context)
                            }
                            onDismiss()
                        }
                        .padding(horizontal = 10.dp, vertical = 7.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        text = "系统输出切换",
                        color = panel.activeAccent,
                        fontSize = 11.5.sp,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 1,
                        softWrap = false,
                    )
                }
                Box(
                    modifier = Modifier
                        .compactGlass(panel.isLight)
                        .background(panel.activeAccent.copy(alpha = 0.11f))
                        .iosTactileClickable {
                            OemMediaCompat.openBluetoothSettings(context)
                            onDismiss()
                        }
                        .padding(horizontal = 12.dp, vertical = 7.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        text = "蓝牙",
                        color = panel.activeAccent.copy(alpha = 0.88f),
                        fontSize = 11.5.sp,
                        fontWeight = FontWeight.Medium,
                        maxLines = 1,
                        softWrap = false,
                    )
                }
            }
        }
    }
}
