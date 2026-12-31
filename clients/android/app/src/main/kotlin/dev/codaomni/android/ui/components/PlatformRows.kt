// 展示已安装账号和商店插件，区分音源级管理与整包下载状态。
package dev.codaomni.android.ui.components

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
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
import androidx.compose.ui.graphics.Color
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

internal fun accountStatus(account: PlatformAccountModel?): String = when {
    account == null -> "已安装"
    !account.enabled -> "已停用"
    !account.sessionError.isNullOrBlank() -> "登录异常"
    account.loggedIn -> listOf(account.nickname.ifBlank { "已登录" }, account.membershipLabel)
        .filter(String::isNotBlank).joinToString(" · ")
    account.supported -> "未登录"
    else -> "无需登录"
}

internal fun canLoginAccount(account: PlatformAccountModel?): Boolean =
    account != null && account.enabled && account.supported && !account.loggedIn &&
        (account.supportsQr || account.supportsSms || account.supportsPassword || account.supportsWebLogin || account.supportsCookie)

@Composable
internal fun InstalledSourceRow(
    source: InstalledSource,
    index: Int,
    primary: Boolean,
    preferences: PlatformPreferences,
    spec: LiquidGlassSpec,
    message: String?,
    progress: PackageProgress?,
    busyId: String?,
    move: (String, Int) -> Unit,
    toggle: (PlatformAccountModel) -> Unit,
    download: (PluginRepoEntryModel) -> Unit,
    loginContent: @Composable (PlatformAccountModel, () -> Unit) -> Unit,
    sync: (PlatformAccountModel) -> Unit,
    logout: (PlatformAccountModel) -> Unit,
    uninstall: (String, String) -> Unit,
) {
    val account = source.account
    val entry = source.entry
    val update = entry?.takeIf { it.updateAvailable }
    var manage by remember { mutableStateOf(false) }
    var signingIn by remember { mutableStateOf(false) }
    var choosing by remember { mutableStateOf(false) }
    var confirmLogout by remember { mutableStateOf(false) }
    var confirmRemoval by remember { mutableStateOf(false) }
    val tiers = account?.let { it.qualityCatalog?.menuQualities ?: it.qualities }.orEmpty()
    var quality by remember(preferences, account?.sourceId) {
        mutableStateOf(account?.let { preferences.quality(it.sourceId) }.orEmpty())
    }
    val qualityLabel = if (tiers.isNotEmpty() || quality.isNotBlank()) {
        tiers.find { it.id == quality }?.label ?: "自动最高"
    } else null
    val canLogin = canLoginAccount(account)
    val idle = busyId == null
    val status = accountStatus(account)
    fun manageSource() { choosing = false; manage = true }
    PlatformRow(
        modifier = Modifier.iosTactileClickable(pressedScale = 0.99f,
            onClickLabel = if (canLogin) "登录${source.name}" else "管理${source.name}",
            onLongClickLabel = "管理${source.name}", onLongClick = ::manageSource) {
            if (canLogin && idle) signingIn = true else manageSource()
        },
        icon = {
            Box {
                PlatformLogoIcon(
                    account?.sourceId ?: source.id, source.name, 40.dp, 11.dp,
                    account?.iconUrl ?: entry?.iconUrl, account?.brandColor ?: entry?.brandColor, account?.glyph ?: entry?.glyph,
                )
                if (update != null) Box(Modifier.align(Alignment.TopEnd).size(8.dp)
                    .background(spec.platformAccent, CircleShape).semantics { contentDescription = "有可用更新" })
            }
        },
        details = {
            PlatformTitle(source.name, spec)
            SourceStatus(primary, status, spec)
        },
    ) {
        if (update != null && !canLogin) PackageAction(update, true, spec, progress, busyId, download)
        else if (canLogin) Box(Modifier.size(48.dp).iosTactileClickable(onClick = ::manageSource)
            .semantics { contentDescription = "管理${source.name}" }, contentAlignment = Alignment.Center) {
            Text("•••", color = spec.indexMuted, fontSize = 12.sp)
        }
    }
    InstalledSourceManageSheets(
        source = source,
        index = index,
        primary = primary,
        preferences = preferences,
        spec = spec,
        message = message,
        progress = progress,
        busyId = busyId,
        manage = manage,
        signingIn = signingIn,
        choosing = choosing,
        confirmLogout = confirmLogout,
        confirmRemoval = confirmRemoval,
        onManageChange = { manage = it },
        onSigningInChange = { signingIn = it },
        onChoosingChange = { choosing = it },
        onConfirmLogoutChange = { confirmLogout = it },
        onConfirmRemovalChange = { confirmRemoval = it },
        move = move,
        toggle = toggle,
        download = download,
        loginContent = loginContent,
        sync = sync,
        logout = logout,
        uninstall = uninstall,
    )
}

@Composable
internal fun InstalledSourceManageSheets(
    source: InstalledSource,
    index: Int,
    primary: Boolean,
    preferences: PlatformPreferences,
    spec: LiquidGlassSpec,
    message: String?,
    progress: PackageProgress?,
    busyId: String?,
    manage: Boolean,
    signingIn: Boolean,
    choosing: Boolean,
    confirmLogout: Boolean,
    confirmRemoval: Boolean,
    onManageChange: (Boolean) -> Unit,
    onSigningInChange: (Boolean) -> Unit,
    onChoosingChange: (Boolean) -> Unit,
    onConfirmLogoutChange: (Boolean) -> Unit,
    onConfirmRemovalChange: (Boolean) -> Unit,
    move: (String, Int) -> Unit,
    toggle: (PlatformAccountModel) -> Unit,
    download: (PluginRepoEntryModel) -> Unit,
    loginContent: @Composable (PlatformAccountModel, () -> Unit) -> Unit,
    sync: (PlatformAccountModel) -> Unit,
    logout: (PlatformAccountModel) -> Unit,
    uninstall: (String, String) -> Unit,
) {
    val account = source.account
    val entry = source.entry
    val update = entry?.takeIf { it.updateAvailable }
    val tiers = account?.let { it.qualityCatalog?.menuQualities ?: it.qualities }.orEmpty()
    var quality by remember(preferences, account?.sourceId) {
        mutableStateOf(account?.let { preferences.quality(it.sourceId) }.orEmpty())
    }
    val qualityLabel = if (tiers.isNotEmpty() || quality.isNotBlank()) {
        tiers.find { it.id == quality }?.label ?: "自动最高"
    } else null
    val canLogin = canLoginAccount(account)
    val idle = busyId == null
    val status = accountStatus(account)
    val heading = when {
        signingIn -> "LOGIN"
        choosing -> "QUALITY"
        else -> "INDEX"
    }
    fun close() {
        onManageChange(false)
        onChoosingChange(false)
        onSigningInChange(false)
    }
    if (manage || signingIn) IndexSheet(heading, spec, ::close,
        back = if (manage && (choosing || signingIn)) ({ onChoosingChange(false); onSigningInChange(false) }) else null) {
        if (signingIn && account != null) {
            loginContent(account, ::close)
            return@IndexSheet
        }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            PlatformLogoIcon(account?.sourceId ?: source.id, source.name, 44.dp, 12.dp,
                account?.iconUrl ?: entry?.iconUrl, account?.brandColor ?: entry?.brandColor, account?.glyph ?: entry?.glyph)
            Column(Modifier.weight(1f)) {
                PlatformTitle(if (choosing) "优先音质" else source.name, spec)
                if (!choosing) SourceStatus(primary, status, spec)
            }
            if (choosing || source.version.isNotBlank()) Text(if (choosing) source.name else "v${source.version}",
                color = spec.indexMuted, fontSize = 13.sp, fontFamily = androidx.compose.ui.text.font.FontFamily.Monospace)
        }
        if (choosing && account != null) {
            SourceOptions(tiers, quality, spec, idle) {
                preferences.choose(account.sourceId, it)
                quality = it
                onChoosingChange(false)
            }
            return@IndexSheet
        }
        val cardShape = IosSquircleShape(IndexRadii.GroupCard)
        account?.sessionError?.takeIf { it.isNotBlank() }?.let {
            Text(it, Modifier.padding(horizontal = 16.dp), color = spec.secondaryInk)
        }
        if (account != null) {
            Column(Modifier.fillMaxWidth().clip(cardShape).background(spec.groupPaper).padding(horizontal = 16.dp)) {
                IndexToggle("启用音源", account.enabled, spec, idle) { toggle(account) }
                if (qualityLabel != null) {
                    Spacer(Modifier.fillMaxWidth().height(.5.dp).background(spec.rule))
                    dev.codaomni.android.ui.screens.SettingsActionRow("优先音质", qualityLabel, spec,
                        onClick = if (idle) ({ onChoosingChange(true) }) else null)
                }
                if (index > 0 && !primary) {
                    Spacer(Modifier.fillMaxWidth().height(.5.dp).background(spec.rule))
                    SourceAction("设为主音源", spec, idle, Modifier.fillMaxWidth()) { move(account.sourceId, 0) }
                }
            }
            if (canLogin && update != null) {
                Row(
                    Modifier.fillMaxWidth().clip(cardShape).background(spec.groupPaper)
                        .padding(horizontal = 16.dp, vertical = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text("可更新至 v${update.version}", Modifier.weight(1f), color = spec.indexMuted, fontSize = 14.sp)
                    PackageAction(update, true, spec, progress, busyId) { onManageChange(false); download(it) }
                }
            }
            if (canLogin) {
                val primaryFill = spec.platformAccent.copy(alpha = if (spec.isLight) 0.10f else 0.16f)
                val primaryBorder = spec.platformAccent.copy(alpha = if (spec.isLight) 0.18f else 0.28f)
                val primaryInk = if (idle) spec.platformAccent else spec.indexMuted
                Row(
                    Modifier.fillMaxWidth().clip(cardShape).background(primaryFill)
                        .border(0.75.dp, primaryBorder, cardShape)
                        .heightIn(min = 52.dp)
                        .iosTactileClickable(enabled = idle, onClick = { onSigningInChange(true) })
                        .padding(horizontal = 16.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text(
                        resolvePlatformLoginLabel(account),
                        Modifier.weight(1f),
                        color = primaryInk,
                        fontSize = 15.sp,
                        fontWeight = FontWeight.SemiBold,
                    )
                    CodaSfIcon(CodaSfGlyph.ChevronRight, primaryInk.copy(alpha = 0.72f), 11.5.dp)
                }
            }
            if (account.loggedIn && account.enabled && account.hasLibrary) {
                Row(
                    Modifier.fillMaxWidth().clip(cardShape).background(spec.groupPaper).padding(horizontal = 16.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text("同步资料库", Modifier.weight(1f), color = spec.foregroundInk, fontSize = 15.sp)
                    SourceAction("立即同步", spec, idle, emphasized = true) { onManageChange(false); sync(account) }
                }
            }
            if (!message.isNullOrBlank()) {
                Text(message, Modifier.padding(horizontal = 16.dp), color = spec.indexMuted, fontSize = 12.sp)
            }
        }
        Column(Modifier.fillMaxWidth().clip(cardShape).background(spec.groupPaper).padding(horizontal = 16.dp)) {
            if (account?.loggedIn == true) {
                SourceAction("退出登录", spec, idle, Modifier.fillMaxWidth()) {
                    onManageChange(false)
                    onConfirmLogoutChange(true)
                }
                Spacer(Modifier.fillMaxWidth().height(.5.dp).background(spec.rule))
            }
            SourceAction("卸载整包", spec, idle, Modifier.fillMaxWidth(), danger = true) {
                onManageChange(false)
                onConfirmRemovalChange(true)
            }
        }
        Text("同时移除此插件提供的所有音源。", Modifier.padding(horizontal = 16.dp), fontSize = 12.sp, color = spec.indexMuted)
    }
    if (confirmLogout && account != null) PlatformConfirm("退出「${source.name}」登录？",
        "将结束当前账号会话，再次同步资料库需重新登录。", "退出", spec,
        { onConfirmLogoutChange(false); onManageChange(true) }) {
        onConfirmLogoutChange(false)
        logout(account)
    }
    if (confirmRemoval) PlatformConfirm(
        "卸载「${source.name}」？", "此插件提供的所有音源都会从设备移除。", "卸载", spec,
        { onConfirmRemovalChange(false); onManageChange(true) },
    ) {
        onConfirmRemovalChange(false)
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
    account: PlatformAccountModel?, first: Boolean, last: Boolean,
) {
    PlatformRow(
        Modifier.fillMaxWidth().background(spec.groupPaper, IosSquircleShape(IndexRadii.GroupCard)).drawBehind {
            val half = size.height / 2
            if (!first) {
                drawRect(spec.groupPaper, size = Size(size.width, half))
                drawLine(spec.rule, androidx.compose.ui.geometry.Offset(68.dp.toPx(), 0f),
                    androidx.compose.ui.geometry.Offset(size.width, 0f), .5.dp.toPx())
            }
            if (!last) drawRect(spec.groupPaper, androidx.compose.ui.geometry.Offset(0f, half),
                Size(size.width, half))
        },
        icon = { PlatformLogoIcon(account?.sourceId ?: entry.id, entry.name, 40.dp, 11.dp,
            account?.iconUrl ?: entry.iconUrl, account?.brandColor ?: entry.brandColor, account?.glyph ?: entry.glyph) },
        details = {
            PlatformTitle(entry.name, spec)
            if (!installed && entry.description.isNotBlank()) Text(entry.description, fontSize = 13.sp, lineHeight = 18.sp,
                maxLines = 2, overflow = TextOverflow.Ellipsis, color = spec.secondaryInk)
            val version = account?.installedVersion.orEmpty().ifBlank { entry.installedVersion.orEmpty() }.ifBlank { entry.version }
            if (version.isNotBlank()) Text("v$version", fontSize = 12.sp, color = spec.indexMuted,
                fontFamily = androidx.compose.ui.text.font.FontFamily.Monospace,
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
    BoxWithConstraints(modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 9.dp)) {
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
internal fun PackageAction(
    entry: PluginRepoEntryModel,
    installed: Boolean,
    spec: LiquidGlassSpec,
    progress: PackageProgress?,
    busyId: String?,
    download: (PluginRepoEntryModel) -> Unit,
) {
    val active = progress?.current == entry.name && (busyId == entry.id || busyId == "__all__")
    Box(Modifier.sizeIn(minWidth = 64.dp, minHeight = 48.dp), contentAlignment = Alignment.Center) {
        when {
            active -> DownloadProgress(spec, progress.fraction)
            installed && !entry.updateAvailable -> Text("已安装", fontSize = 13.sp, color = spec.mutedInk)
            else -> {
                val label = when {
                    progress?.failures?.any { it.id == entry.id } == true -> "重试"
                    entry.updateAvailable -> "更新"
                    else -> "获取"
                }
                PlatformPill(label, spec, busyId == null) { download(entry) }
            }
        }
    }
}

@Composable
private fun DownloadProgress(spec: LiquidGlassSpec, fraction: Float?) {
    val value = fraction?.coerceIn(0f, 1f)
    val animated by animateFloatAsState(value ?: 0f, tween(if (LocalMotion.current) 180 else 0), label = "下载进度")
    val description = if (value == null) Modifier.progressSemantics() else Modifier.progressSemantics(value)
    Box(
        Modifier.widthIn(min = 60.dp).heightIn(min = 30.dp).clip(IosSquircleShape(9.dp))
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

@Composable
private fun SourceStatus(primary: Boolean, status: String, spec: LiquidGlassSpec) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        if (primary) {
            Box(Modifier.size(5.dp).background(spec.platformAccent, CircleShape))
            Spacer(Modifier.width(6.dp))
        }
        Text(if (primary) "主音源  ·  $status" else status, color = spec.indexMuted,
            fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
private fun SourceAction(
    label: String,
    spec: LiquidGlassSpec,
    enabled: Boolean,
    modifier: Modifier = Modifier,
    emphasized: Boolean = false,
    danger: Boolean = false,
    action: () -> Unit,
) {
    val activeInk = if (danger) {
        if (spec.isLight) Color(0xFFD92D20) else Color(0xFFFF453A)
    } else spec.platformAccent
    Box(modifier.heightIn(min = 48.dp).iosTactileClickable(enabled = enabled, onClick = action),
        contentAlignment = Alignment.CenterStart) {
        Text(
            label,
            color = if (enabled) activeInk else spec.indexMuted,
            fontSize = 15.sp,
            fontWeight = if (emphasized) FontWeight.SemiBold else FontWeight.Normal,
        )
    }
}
