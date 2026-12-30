// 唱片内页设置保留首页滚动位置，系统权限和更新使用独立的二级读数。

package dev.codaomni.android.ui.screens

import android.content.Intent
import android.net.Uri
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import dev.codaomni.android.playback.OemMediaCompat
import dev.codaomni.android.storage.ApkInstallLaunchResult
import dev.codaomni.android.storage.AppUpdateInstaller
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.PanelTypography
import dev.codaomni.android.ui.components.*

import dev.codaomni.android.ui.components.rememberPageBottomInset
import dev.codaomni.android.ui.components.SyncLiquidGlassScroll
import dev.codaomni.shared.BridgeApiClient
import java.io.File
import java.util.Locale
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

@Composable
fun SettingsScreen(
    bridge: BridgeApiClient,
    isLight: Boolean,
    onRefreshBridge: () -> Unit,
    onBack: () -> Unit = {},
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val spec = LiquidGlassSpec.of(isLight)
    val oemProfile = remember { OemMediaCompat.detectOemProfile() }
    val abiText = remember { OemMediaCompat.deviceAbiSummary() }
    var audioOut by remember { mutableStateOf(OemMediaCompat.currentAudioOutputLabel(context)) }
    var notifGranted by remember { mutableStateOf(OemMediaCompat.hasNotificationPermission(context)) }
    var batteryOk by remember { mutableStateOf(OemMediaCompat.isIgnoringBatteryOptimizations(context)) }
    val lifecycleOwner = LocalLifecycleOwner.current
    DisposableEffect(lifecycleOwner) {
        val observer = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_RESUME) {
                audioOut = OemMediaCompat.currentAudioOutputLabel(context)
                notifGranted = OemMediaCompat.hasNotificationPermission(context)
                batteryOk = OemMediaCompat.isIgnoringBatteryOptimizations(context)
            }
        }
        lifecycleOwner.lifecycle.addObserver(observer)
        onDispose { lifecycleOwner.lifecycle.removeObserver(observer) }
    }

    val installedVersion = remember { AppUpdateInstaller.readInstalledVersionName(context, "0.1.21") }
    var checking by remember { mutableStateOf(false) }
    var downloading by remember { mutableStateOf(false) }
    var downloadProgress by remember { mutableFloatStateOf(-1f) }
    var downloadedApk by remember { mutableStateOf<File?>(null) }
    var statusText by remember { mutableStateOf("") }
    var latestVersion by remember { mutableStateOf(installedVersion) }
    var downloadUrl by remember { mutableStateOf("https://github.com/Matrtex/Coda-Omni/releases") }
    var hasUpdate by remember { mutableStateOf(false) }
    var showCompatNotes by remember { mutableStateOf(false) }

    val accent = spec.platformAccent
    val warnAmber = if (isLight) Color(0xFF854507) else Color(0xFFFBBF24)

    fun triggerApkInstall(file: File) {
        statusText = when (AppUpdateInstaller.launchApkInstall(context, file)) {
            ApkInstallLaunchResult.Launched -> "已调起系统安装器，确认后即可原位覆盖升级至 v$latestVersion"
            ApkInstallLaunchResult.NeedsUnknownSourcesPermission -> "请先开启「允许安装未知应用」，返回后再次点击「立即安装」"
            ApkInstallLaunchResult.Failed -> "拉起安装器失败，请点击下方「改用浏览器下载」"
        }
    }

    fun checkForUpdate() {
        if (checking) return
        scope.launch {
            checking = true
            statusText = "正在检查最新版本…"
            val info = bridge.checkAppUpdate(installedVersion, "android")
            if (info != null) {
                latestVersion = info.latestVersion.trimStart('v', 'V')
                hasUpdate = info.hasUpdate
                downloadUrl = info.assetUrl.ifBlank { info.releaseUrl }
                downloadedApk = null
                statusText = if (info.hasUpdate) "发现新版本 v$latestVersion" else "当前已是最新版本 v$installedVersion"
            } else {
                statusText = "暂时无法连接更新服务，请稍后重试"
            }
            checking = false
        }
    }

    fun startInAppDownload() {
        val readyFile = downloadedApk?.takeIf { it.exists() }
        if (readyFile != null) {
            triggerApkInstall(readyFile)
            return
        }
        if (downloading) return
        scope.launch {
            downloading = true
            downloadProgress = -1f
            statusText = "正在下载 v$latestVersion 安装包…"
            val result = try {
                AppUpdateInstaller.downloadApk(context, downloadUrl) { done, total ->
                    val doneMb = done / (1024.0 * 1024.0)
                    val msg = if (total > 0L) {
                        val totalMb = total / (1024.0 * 1024.0)
                        val pct = ((done * 100L) / total).coerceIn(0L, 100L)
                        downloadProgress = (done.toFloat() / total.toFloat()).coerceIn(0f, 1f)
                        String.format(Locale.US, "正在下载 %.1f / %.1f MB (%d%%)", doneMb, totalMb, pct)
                    } else {
                        String.format(Locale.US, "正在下载 %.1f MB…", doneMb)
                    }
                    scope.launch(Dispatchers.Main) { if (downloading) statusText = msg }
                }
            } finally {
                downloading = false
            }
            withContext(Dispatchers.Main) {
                result.onSuccess { file ->
                    downloadedApk = file
                    triggerApkInstall(file)
                }.onFailure { err ->
                    statusText = "下载失败（${err.message ?: "网络异常"}），可改用浏览器下载"
                }
            }
        }
    }

    var section by androidx.compose.runtime.saveable.rememberSaveable { mutableStateOf("") }
    val close: () -> Unit = { if (section.isEmpty()) onBack() else section = "" }
    androidx.activity.compose.BackHandler(section.isNotEmpty(), close)
    val overview = rememberScrollState()
    val readableWidth = dev.codaomni.android.LocalPane.current.readableWidth
    val motion = LocalMotion.current
    Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
        AnimatedContent(
            targetState = section,
            transitionSpec = {
                appPageTransition(
                    motion = motion,
                    isPush = targetState.isNotEmpty(),
                    hasInitialContent = true,
                    hasTargetContent = true,
                )
            },
            label = "settingsSectionNav",
            modifier = Modifier.fillMaxHeight().widthIn(max = readableWidth).fillMaxWidth(),
        ) { currentSection ->
            val sectionScroll = remember(currentSection) { if (currentSection.isEmpty()) overview else null } ?: rememberScrollState()
            SyncLiquidGlassScroll(sectionScroll)
            Column(modifier = Modifier.fillMaxSize()) {
                ProfileSubpageHeader(currentSection.ifEmpty { "设置与关于" }, isLight, spec, close)
                Column(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxWidth()
                        .verticalScroll(sectionScroll)
                        .padding(top = 14.dp, bottom = rememberPageBottomInset() + 16.dp),
                    verticalArrangement = Arrangement.spacedBy(24.dp),
                ) {
        if (currentSection.isEmpty()) {
            MediaSettings(spec)
            SettingsSectionGroup(3, "系统与更新", spec) {
                SettingsActionRow("系统权限", "通知与后台播放", spec) { section = "系统权限" }
                SettingsGroupDivider(spec)
                SettingsActionRow("关于与更新", if (hasUpdate) "v$latestVersion 可用" else "检查更新", spec) {
                    section = "关于与更新"
                }
            }
            return@Column
        }
        if (statusText.isNotBlank()) {
            Text(
                text = statusText,
                color = spec.secondaryInk,
                fontSize = 12.5.sp,
                lineHeight = 18.sp,
                modifier = Modifier.padding(horizontal = 4.dp),
            )
        }

        if (currentSection == "系统权限") {
            SettingsSectionGroup(1, title = "播放与后台", spec = spec) {
                SettingsActionRow(
                    label = "当前音频输出",
                    value = audioOut,
                    spec = spec,
                    showChevron = false,
                    onClick = null,
                )
                SettingsGroupDivider(spec)
                SettingsActionRow(
                    label = "通知与锁屏播控",
                    value = if (notifGranted) "已开启" else "去开启",
                    valueColor = if (notifGranted) accent else warnAmber,
                    spec = spec,
                    onClick = { OemMediaCompat.openNotificationSettings(context) },
                )
                SettingsGroupDivider(spec)
                SettingsActionRow(
                    label = "后台播放保活",
                    value = if (batteryOk) "已允许" else "去设置",
                    valueColor = if (batteryOk) accent else warnAmber,
                    spec = spec,
                    onClick = { OemMediaCompat.openBatteryOptimizationSettings(context) },
                )
                SettingsGroupDivider(spec)
                DiagnosticsRow(spec) { statusText = it }
            }

            return@Column
        }
        SettingsSectionGroup(1, title = "更新与数据", spec = spec) {
            SettingsActionRow(
                label = "检查软件更新",
                value = when {
                    checking -> "检查中…"
                    hasUpdate -> "v$latestVersion 可用"
                    else -> "v$installedVersion"
                },
                valueColor = if (hasUpdate) accent else spec.mutedInk,
                spec = spec,
                onClick = ::checkForUpdate,
            )

            AnimatedVisibility(visible = hasUpdate) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(start = 2.dp, end = 2.dp, bottom = 12.dp, top = 4.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    if (downloading) {
                        if (downloadProgress in 0f..1f) {
                            LinearProgressIndicator(
                                progress = { downloadProgress },
                                modifier = Modifier.fillMaxWidth().height(4.dp).clip(IosSquircleShape(99.dp)),
                                color = accent,
                                trackColor = spec.dividerColor,
                            )
                        } else {
                            LinearProgressIndicator(
                                modifier = Modifier.fillMaxWidth().height(4.dp).clip(IosSquircleShape(99.dp)),
                                color = accent,
                                trackColor = spec.dividerColor,
                            )
                        }
                    }
                    val readyFile = downloadedApk?.takeIf { it.exists() }
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(IosSquircleShape(concentricRadius(IndexRadii.GroupCard, 8.dp)))
                            .background(if (downloading) accent.copy(alpha = 0.55f) else accent)
                            .clickable(enabled = !downloading, onClick = ::startInAppDownload)
                            .padding(vertical = 11.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            text = when {
                                downloading -> "正在下载安装包…"
                                readyFile != null -> "立即安装 v$latestVersion"
                                else -> "应用内下载并安装 v$latestVersion"
                            },
                            color = Color.White,
                            fontSize = 13.5.sp,
                            fontWeight = FontWeight.SemiBold,
                            maxLines = 1,
                            softWrap = false,
                        )
                    }
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(IosSquircleShape(10.dp))
                            .clickable {
                                context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(downloadUrl)))
                            }
                            .padding(vertical = 4.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            text = "改用浏览器下载安装包",
                            color = spec.secondaryInk,
                            fontSize = 12.sp,
                            fontWeight = FontWeight.Medium,
                            maxLines = 1,
                            softWrap = false,
                        )
                    }
                }
            }

            SettingsGroupDivider(spec)
            SettingsActionRow(
                label = if (bridge.pluginEngine.recoveryRequired) "重试插件恢复并刷新歌单" else "歌单与推荐",
                value = "立即刷新",
                spec = spec,
                onClick = {
                    onRefreshBridge()
                    statusText = if (bridge.pluginEngine.recoveryRequired) "正在重试本地插件恢复" else "正在刷新歌单与推荐"
                },
            )
        }

        SettingsSectionGroup(2, title = "关于", spec = spec) {
            SettingsActionRow(label = "系统环境", value = "${oemProfile.romName} · $abiText", spec = spec, showChevron = false, onClick = null)
            SettingsGroupDivider(spec)
            SettingsActionRow(label = "开源许可", value = "PolyForm Noncommercial", spec = spec, showChevron = false, onClick = null)
            SettingsGroupDivider(spec)
            SettingsActionRow(
                label = "锁屏播控说明",
                value = if (showCompatNotes) "收起" else "展开",
                spec = spec,
                onClick = { showCompatNotes = !showCompatNotes },
            )
            AnimatedVisibility(visible = showCompatNotes) {
                Column(
                    modifier = Modifier.fillMaxWidth().padding(bottom = 12.dp, top = 2.dp),
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    Text(oemProfile.nativeFeature, color = spec.secondaryInk, fontSize = 11.5.sp, lineHeight = 17.sp)
                    Text(oemProfile.keepAliveHint, color = spec.mutedInk, fontSize = 11.5.sp, lineHeight = 17.sp)
                }
            }
        }
                }
            }
        }
    }
}

@Composable
internal fun SettingsGroupDivider(spec: LiquidGlassSpec) {
    HorizontalDivider(color = spec.rule, thickness = 0.5.dp)
}

@Composable
internal fun SettingsSectionGroup(
    number: Int,
    title: String,
    spec: LiquidGlassSpec,
    content: @Composable ColumnScope.() -> Unit,
) {
    val groupShape = IosSquircleShape(IndexRadii.GroupCard)
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        IndexHeading(number, title, spec)
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .clip(groupShape)
                .background(spec.groupPaper).padding(horizontal = 16.dp),
            content = content,
        )
    }
}

@Composable
internal fun SettingsActionRow(
    label: String,
    value: String,
    spec: LiquidGlassSpec,
    valueColor: Color = spec.indexMuted,
    showChevron: Boolean = true,
    onClick: (() -> Unit)?,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .then(if (onClick != null) Modifier.iosTactileClickable(onClick = onClick) else Modifier)
            .heightIn(min = 48.dp)
            .padding(vertical = 7.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        if (LocalDensity.current.fontScale > 1.2f) {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(label, color = spec.foregroundInk, style = PanelTypography.item)
                Text(value, color = valueColor, style = PanelTypography.value)
            }
        } else {
            Text(label, Modifier.weight(1f), color = spec.foregroundInk, style = PanelTypography.item,
                maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(
                value,
                Modifier.widthIn(max = 126.dp),
                color = valueColor,
                style = PanelTypography.value,
                textAlign = TextAlign.End,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
        }
        if (showChevron && onClick != null) {
            CodaSfIcon(
                glyph = CodaSfGlyph.ChevronRight,
                tint = spec.mutedInk.copy(alpha = 0.68f),
                size = 11.5.dp,
            )
        }
    }
}
