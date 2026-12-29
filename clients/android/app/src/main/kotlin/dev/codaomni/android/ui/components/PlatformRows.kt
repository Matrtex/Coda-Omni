// 展示已安装账号和商店插件，区分音源级管理与整包下载状态。
package dev.codaomni.android.ui.components

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.progressSemantics
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.shared.PackageProgress
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.PlatformPreferences
import dev.codaomni.shared.PluginRepoEntryModel
import kotlin.math.roundToInt

internal class InstalledSource(val account: PlatformAccountModel?, val entry: PluginRepoEntryModel?) {
    val id = account?.pluginId ?: requireNotNull(entry).id
    val name = account?.name ?: requireNotNull(entry).name
    val version = account?.installedVersion.orEmpty().ifBlank { entry?.installedVersion.orEmpty() }
}

internal fun installedSources(
    accounts: List<PlatformAccountModel>,
    catalog: List<PluginRepoEntryModel>,
): List<InstalledSource> {
    // 同一包可提供多个音源。沿用用户的音源顺序，仅首个音源显示整包更新。
    val packages = catalog.associateBy { it.id }.toMutableMap()
    return buildList {
        accounts.forEach { add(InstalledSource(it, packages.remove(it.pluginId))) }
        packages.values.filter { it.installed }.forEach { add(InstalledSource(null, it)) }
    }
}

private fun accountStatus(account: PlatformAccountModel?): String = when {
    account == null -> "已安装"
    !account.enabled -> "已停用"
    !account.sessionError.isNullOrBlank() -> "登录异常"
    account.loggedIn -> listOf(account.nickname.ifBlank { "已登录" }, account.membershipLabel)
        .filter(String::isNotBlank).joinToString(" · ")
    account.supported -> "未登录"
    else -> "无需登录"
}

@Composable
internal fun InstalledSourceRow(
    source: InstalledSource,
    index: Int,
    preferences: PlatformPreferences,
    spec: LiquidGlassSpec,
    message: String?,
    progress: PackageProgress?,
    busyId: String?,
    move: (String, Int) -> Unit,
    toggle: (PlatformAccountModel) -> Unit,
    download: (PluginRepoEntryModel) -> Unit,
    login: (PlatformAccountModel) -> Unit,
    sync: (PlatformAccountModel) -> Unit,
    logout: (PlatformAccountModel) -> Unit,
    uninstall: (String, String) -> Unit,
) {
    val account = source.account
    val entry = source.entry
    val update = entry?.takeIf { it.updateAvailable }
    var manage by remember { mutableStateOf(false) }
    var confirmRemoval by remember { mutableStateOf(false) }
    val tiers = account?.let { it.qualityCatalog?.menuQualities ?: it.qualities }.orEmpty()
    var quality by remember(preferences, account?.sourceId) {
        mutableStateOf(account?.let { preferences.quality(it.sourceId) }.orEmpty())
    }
    val qualityLabel = if (tiers.isNotEmpty() || quality.isNotBlank()) {
        tiers.find { it.id == quality }?.label ?: "自动最高"
    } else null
    val canLogin = account != null && account.enabled && account.supported && !account.loggedIn
    val idle = busyId == null
    val status = accountStatus(account)
    PlatformRow(
        modifier = Modifier.iosTactileClickable(pressedScale = 0.99f, onClickLabel = "管理${source.name}") { manage = true },
        icon = {
            Box {
                PlatformLogoIcon(
                    account?.sourceId ?: source.id, source.name, 44.dp, 12.dp,
                    account?.iconUrl ?: entry?.iconUrl, account?.brandColor ?: entry?.brandColor, account?.glyph ?: entry?.glyph,
                )
                if (update != null) Box(Modifier.align(Alignment.TopEnd).size(8.dp)
                    .background(spec.signalInk, CircleShape).semantics { contentDescription = "有可用更新" })
            }
        },
        details = {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                PlatformTitle(source.name, spec, Modifier.weight(1f, fill = false))
                if (canLogin || update != null) {
                    CodaSfIcon(CodaSfGlyph.ChevronRight, spec.mutedInk.copy(alpha = 0.72f), 11.dp)
                }
            }
            Text(status, color = spec.mutedInk,
                fontSize = 13.sp, lineHeight = 18.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (!message.isNullOrBlank()) Text(message, color = spec.secondaryInk, fontSize = 12.sp,
                maxLines = 1, overflow = TextOverflow.Ellipsis)
        },
    ) {
        when {
            update != null -> PackageAction(update, true, spec, progress, busyId, download)
            canLogin -> PlatformButton("登录", spec, idle, accent = false) { login(account) }
            else -> PlatformButton("管理", spec, accent = false) { manage = true }
        }
    }
    if (manage) PaneDialog({ manage = false }) {
        Column(
            Modifier.fillMaxWidth().menuGlass(spec, 26.dp).background(spec.pageCanvas.copy(alpha = .55f))
                .verticalScroll(rememberScrollState()).padding(22.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(11.dp)) {
                val avatar = account?.takeIf { it.loggedIn }?.let { rememberCachedArtwork(it.avatarUrl, "pf-${it.sourceId}", 48) }
                if (avatar != null) Image(avatar, null, Modifier.size(48.dp).clip(IosSquircleShape(11.dp)), contentScale = ContentScale.Crop)
                else PlatformLogoIcon(
                    account?.sourceId ?: source.id, source.name, 46.dp, 11.dp,
                    account?.iconUrl ?: entry?.iconUrl, account?.brandColor ?: entry?.brandColor, account?.glyph ?: entry?.glyph,
                )
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                    PlatformTitle(source.name, spec)
                    val version = source.version.takeIf { it.isNotBlank() }?.let { "v$it" }
                    Text(listOfNotNull(status, version).joinToString(" · "), color = spec.secondaryInk,
                        fontSize = 13.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
                }
                if (canLogin) PlatformButton("登录", spec, idle) {
                    manage = false
                    login(account)
                } else if (account != null && account.loggedIn && account.enabled && account.hasLibrary) {
                    PlatformButton("同步", spec, idle, glyph = FolioGlyph.Sync) {
                        manage = false
                        sync(account)
                    }
                }
            }
            account?.sessionError?.takeIf { it.isNotBlank() }?.let { Text(it, color = spec.secondaryInk) }
            if (!message.isNullOrBlank()) Text(message, Modifier.padding(top = 8.dp), color = spec.secondaryInk,
                fontSize = 13.sp, lineHeight = 18.sp)
            if (account != null) {
                Spacer(Modifier.height(22.dp))
                SourceOptions(account, tiers, quality, qualityLabel, index, spec, idle, move, toggle) {
                    preferences.choose(account.sourceId, it)
                    quality = it
                }
            }
            Spacer(Modifier.height(22.dp))
            FolioHeading(if (account?.loggedIn == true) "账号" else "插件", spec)
            if (account?.loggedIn == true) FolioOption("退出登录", spec, FolioGlyph.Logout, enabled = idle) {
                manage = false
                logout(account)
            }
            if (update != null) FolioOption("更新", spec, FolioGlyph.Download, "v${update.version}", idle) {
                manage = false
                download(update)
            }
            Row(verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.weight(1f)) {
                    FolioOption("卸载整包", spec, FolioGlyph.Delete, enabled = idle, danger = true) {
                        manage = false
                        confirmRemoval = true
                    }
                }
                androidx.compose.material3.TextButton(onClick = { manage = false }) {
                    Text("完成", color = spec.foregroundInk)
                }
            }
        }
    }
    if (confirmRemoval) PlatformConfirm(
        "卸载「${source.name}」？", "此插件提供的所有音源都会从设备移除。", "卸载", spec,
        { confirmRemoval = false; manage = true }, destructive = true,
    ) {
        confirmRemoval = false
        uninstall(source.id, source.name)
    }
}

@Composable
internal fun StorePluginCard(
    entry: PluginRepoEntryModel,
    installed: Boolean,
    spec: LiquidGlassSpec,
    progress: PackageProgress?,
    busyId: String?,
    download: (PluginRepoEntryModel) -> Unit,
) {
    PlatformRow(
        Modifier.fillMaxWidth(),
        icon = { PlatformLogoIcon(entry.id, entry.name, 48.dp, 13.dp, entry.iconUrl, entry.brandColor, entry.glyph) },
        details = {
            PlatformTitle(entry.name, spec)
            if (entry.description.isNotBlank()) Text(entry.description, fontSize = 13.sp, lineHeight = 18.sp,
                maxLines = 1, overflow = TextOverflow.Ellipsis, color = spec.secondaryInk)
            if (entry.version.isNotBlank()) Text("v${entry.version}", fontSize = 12.sp, color = spec.mutedInk,
                maxLines = 1, overflow = TextOverflow.Ellipsis)
        },
    ) {
        PackageAction(entry, installed, spec, progress, busyId, download)
    }
}

@Composable
private fun PlatformTitle(title: String, spec: LiquidGlassSpec, modifier: Modifier = Modifier) {
    Text(title, modifier, color = spec.foregroundInk, fontSize = 16.sp, lineHeight = 21.sp, fontWeight = FontWeight.SemiBold,
        maxLines = 2, overflow = TextOverflow.Ellipsis)
}

@Composable
private fun PlatformRow(
    modifier: Modifier,
    icon: @Composable () -> Unit,
    details: @Composable () -> Unit,
    action: @Composable () -> Unit,
) {
    BoxWithConstraints(modifier.fillMaxWidth().padding(vertical = 10.dp)) {
        val stack = maxWidth < 236.dp * LocalDensity.current.fontScale
        Column {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                icon()
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) { details() }
                if (!stack) action()
            }
            if (stack) Box(Modifier.align(Alignment.End)) { action() }
        }
    }
}

@Composable
private fun PackageAction(
    entry: PluginRepoEntryModel,
    installed: Boolean,
    spec: LiquidGlassSpec,
    progress: PackageProgress?,
    busyId: String?,
    download: (PluginRepoEntryModel) -> Unit,
) {
    val active = progress?.current == entry.name && (busyId == entry.id || busyId == "__all__")
    when {
        active -> DownloadProgress(spec, progress.fraction)
        installed && !entry.updateAvailable -> Text("已安装", fontSize = 13.sp, color = spec.mutedInk)
        else -> {
            val label = when {
                progress?.failures?.any { it.id == entry.id } == true -> "重试"
                entry.updateAvailable -> "更新"
                else -> "下载"
            }
            PlatformButton(label, spec, busyId == null, glyph = FolioGlyph.Download) { download(entry) }
        }
    }
}

@Composable
private fun DownloadProgress(spec: LiquidGlassSpec, fraction: Float?) {
    val value = fraction?.coerceIn(0f, 1f)
    val animated by animateFloatAsState(value ?: 0f, tween(if (LocalMotion.current) 180 else 0), label = "下载进度")
    val description = if (value == null) Modifier.progressSemantics() else Modifier.progressSemantics(value)
    Box(
        Modifier.widthIn(min = 68.dp).heightIn(min = 34.dp).platformGlass(spec, 99.dp, 1.dp)
            .then(description).semantics { contentDescription = "下载进度" }.drawBehind {
                drawRect(spec.foregroundInk.copy(alpha = 0.15f), size = Size(size.width * animated, size.height))
            }.padding(horizontal = 10.dp, vertical = 6.dp),
        contentAlignment = Alignment.Center,
    ) {
        if (value == null) CircularProgressIndicator(Modifier.size(18.dp), color = spec.foregroundInk, strokeWidth = 2.dp)
        else Text("${(value * 100).roundToInt()}%", color = spec.foregroundInk, fontSize = 13.sp,
            fontWeight = FontWeight.SemiBold)
    }
}
