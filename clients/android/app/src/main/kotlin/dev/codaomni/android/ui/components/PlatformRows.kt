// 展示已安装账号和商店插件，区分音源级管理与整包下载状态。
package dev.codaomni.android.ui.components

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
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
    count: Int,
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
        modifier = Modifier.clickable(onClickLabel = "管理${source.name}") { manage = true },
        icon = {
            Box {
                PlatformLogoIcon(
                    account?.sourceId ?: source.id, source.name, 44.dp, 12.dp,
                    account?.iconUrl ?: entry?.iconUrl, account?.brandColor ?: entry?.brandColor, account?.glyph ?: entry?.glyph,
                )
                if (update != null) Box(Modifier.align(Alignment.TopEnd).size(8.dp)
                    .background(spec.platformAccent, CircleShape).semantics { contentDescription = "有可用更新" })
            }
        },
        details = {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                PlatformTitle(source.name, spec, Modifier.weight(1f, fill = false))
                if (canLogin || update != null) {
                    CodaSfIcon(CodaSfGlyph.ChevronRight, spec.mutedInk.copy(alpha = 0.72f), 11.dp)
                }
            }
            Text(listOfNotNull(status, qualityLabel).joinToString(" · "), color = spec.mutedInk,
                fontSize = 13.sp, lineHeight = 18.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (!message.isNullOrBlank()) Text(message, color = spec.secondaryInk, fontSize = 12.sp,
                maxLines = 1, overflow = TextOverflow.Ellipsis)
        },
    ) {
        when {
            update != null -> PackageAction(update, true, spec, progress, busyId, download)
            canLogin -> PlatformPill("登录", spec, idle) { login(account) }
            else -> PlatformPill("管理", spec, accent = false) { manage = true }
        }
    }
    if (manage) PlatformDialog(source.name, spec, { manage = false }) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            if (account != null && account.loggedIn) {
                val avatar = rememberCachedArtwork(account.avatarUrl, "pf-${account.sourceId}", 44)
                if (avatar != null) Image(avatar, null, Modifier.size(36.dp).clip(CircleShape), contentScale = ContentScale.Crop)
            }
            val version = source.version.takeIf { it.isNotBlank() }?.let { "v$it" }
            Text(listOfNotNull(status, version, update?.let { "可更新至 v${it.version}" }).joinToString(" · "),
                color = spec.secondaryInk, fontSize = 14.sp)
        }
        account?.sessionError?.takeIf { it.isNotBlank() }?.let { Text(it, color = spec.secondaryInk) }
        if (!message.isNullOrBlank()) Text(message, color = spec.secondaryInk)
        if (account != null) {
            if (canLogin) PlatformPill(resolvePlatformLoginLabel(account), spec, idle) {
                manage = false
                login(account)
            }
            if (account.loggedIn && account.enabled && account.hasLibrary) {
                PlatformPill("同步资料库", spec, idle) { manage = false; sync(account) }
            }
            SourceOptions(account, tiers, quality, qualityLabel, index, count, spec, idle, move, toggle) {
                preferences.choose(account.sourceId, it)
                quality = it
            }
            if (account.loggedIn) PlatformPill("退出登录", spec, idle, accent = false) {
                manage = false
                logout(account)
            }
        }
        Spacer(Modifier.fillMaxWidth().height(0.5.dp).background(spec.dividerColor))
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            PlatformPill("卸载整包", spec, idle) { manage = false; confirmRemoval = true }
            PlatformPill("完成", spec, accent = false) { manage = false }
        }
    }
    if (confirmRemoval) PlatformConfirm(
        "卸载「${source.name}」？", "此插件提供的所有音源都会从设备移除。", "卸载", spec,
        { confirmRemoval = false; manage = true },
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
        Modifier.fillMaxWidth().platformGlass(spec),
        icon = { PlatformLogoIcon(entry.id, entry.name, 48.dp, 13.dp, entry.iconUrl, entry.brandColor, entry.glyph) },
        details = {
            PlatformTitle(entry.name, spec)
            if (entry.description.isNotBlank()) Text(entry.description, fontSize = 13.sp, lineHeight = 18.sp,
                maxLines = 2, overflow = TextOverflow.Ellipsis, color = spec.secondaryInk)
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
    BoxWithConstraints(modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 13.dp)) {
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
            PlatformPill(label, spec, busyId == null) { download(entry) }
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
                drawRect(spec.platformAccent.copy(alpha = 0.15f), size = Size(size.width * animated, size.height))
            }.padding(horizontal = 10.dp, vertical = 6.dp),
        contentAlignment = Alignment.Center,
    ) {
        if (value == null) CircularProgressIndicator(Modifier.size(18.dp), color = spec.platformAccent, strokeWidth = 2.dp)
        else Text("${(value * 100).roundToInt()}%", color = spec.foregroundInk, fontSize = 13.sp,
            fontWeight = FontWeight.SemiBold)
    }
}
