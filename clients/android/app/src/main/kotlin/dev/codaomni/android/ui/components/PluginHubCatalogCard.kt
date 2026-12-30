// 音源和商店分别保留浏览位置，所有下载入口共用社区授权确认。
package dev.codaomni.android.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.ui.draw.clip
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.shared.BootstrapCatalogModel
import dev.codaomni.shared.PackageProgress
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.PlatformPreferences
import dev.codaomni.shared.PluginRepoEntryModel

@Composable
internal fun PluginHubCatalogCard(
    hubUrlInput: String,
    onHubUrlChange: (String) -> Unit,
    catalog: BootstrapCatalogModel,
    installedAccounts: List<PlatformAccountModel>,
    preferences: PlatformPreferences,
    progress: PackageProgress?,
    messages: Map<String, String>,
    onMove: (String, Int) -> Unit,
    onToggle: (PlatformAccountModel) -> Unit,
    onRetry: () -> Unit,
    busyPluginId: String?,
    spec: LiquidGlassSpec,
    onRefreshDiscovery: () -> Unit,
    onConnectHub: () -> Unit,
    onResetDiscovery: () -> Unit,
    onDownloadAll: () -> Unit,
    onDownloadOne: (PluginRepoEntryModel) -> Unit,
    loginContent: @Composable (PlatformAccountModel, () -> Unit) -> Unit,
    onSyncLikedAccount: (PlatformAccountModel) -> Unit,
    onLogoutAccount: (PlatformAccountModel) -> Unit,
    onUninstallById: (pluginId: String, name: String) -> Unit,
    advanced: @Composable () -> Unit,
) {
    val entries = remember(catalog.items) { catalog.items.distinctBy { it.id } }
    val installed = remember(installedAccounts, entries) {
        installedSources(installedAccounts, entries)
    }
    val initialStore = LocalHomeMenu.current.store
    var store by rememberSaveable { mutableStateOf(initialStore || installed.isEmpty()) }
    var deckExpanded by rememberSaveable { mutableStateOf(false) }
    var deckReordering by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(deckExpanded, installed.size) {
        if (!deckExpanded || installed.size <= 1) deckReordering = false
    }
    var query by rememberSaveable(catalog.repoUrl) { mutableStateOf("") }
    var editSource by rememberSaveable { mutableStateOf(false) }
    var pending by remember(catalog.repoUrl, catalog.items) { mutableStateOf<(() -> Unit)?>(null) }
    val focus = LocalFocusManager.current
    val myList = rememberLazyListState()
    val shopList = rememberLazyListState()
    val currentList = if (store) shopList else myList
    SyncLiquidGlassScroll(currentList)
    val idle = busyPluginId == null
    val custom = catalog.discoveryMode == "custom"
    val localIds = remember(installedAccounts) { installedAccounts.mapTo(mutableSetOf()) { it.pluginId } }
    val downloadable = remember(entries, localIds) {
        entries.filter { (!it.installed && it.id !in localIds) || it.updateAvailable }
    }
    val failures = remember(downloadable, progress?.failures) {
        val failedIds = progress?.failures.orEmpty().mapTo(mutableSetOf()) { it.id }
        downloadable.count { it.id in failedIds }
    }
    fun confirm(action: () -> Unit) {
        if (catalog.disclaimerAccepted) action() else pending = action
    }
    val download: (PluginRepoEntryModel) -> Unit = { entry ->
        confirm { onDownloadOne(entry) }
    }
    val matches = remember(entries, query) {
        val pattern = query.trim()
        entries.filter {
            it.name.contains(pattern, true) || it.shortName.contains(pattern, true) ||
                it.description.contains(pattern, true)
        }
    }

    IndexSegments(listOf("我的音源", "插件商店"), if (store) 1 else 0, spec, Modifier.fillMaxWidth()) {
        focus.clearFocus()
        store = it == 1
    }
    LazyColumn(
        state = currentList,
        modifier = Modifier.fillMaxSize().imePadding(),
        contentPadding = PaddingValues(top = 8.dp, bottom = rememberPageBottomInset() + 24.dp),
        verticalArrangement = Arrangement.spacedBy(if (store) 0.dp else 12.dp),
    ) {
        if (!store) {
            if (installed.isNotEmpty()) item("sources-title") {
                SourceDeckHeading(
                    title = "已安装",
                    sourceCount = installed.size,
                    expanded = deckExpanded,
                    spec = spec,
                    onToggle = { deckExpanded = !deckExpanded },
                    reordering = deckReordering,
                    onToggleReordering = { deckReordering = !deckReordering },
                )
            }
            item("installed") {
                if (installed.isEmpty()) {
                    Column(
                        Modifier.fillMaxWidth().platformGlass(spec).padding(24.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        CodaSfIcon(CodaSfGlyph.Headphones, tint = spec.platformAccent, size = 32.dp)
                        Text("还没有安装音源", color = spec.foregroundInk, fontWeight = FontWeight.SemiBold)
                        PlatformPill("浏览插件商店", spec) { store = true }
                    }
                } else {
                    SourceAccountDeck(
                        sources = installed,
                        expanded = deckExpanded,
                        onExpandedChange = { deckExpanded = it },
                        list = myList,
                        preferences = preferences,
                        spec = spec,
                        messages = messages,
                        progress = progress,
                        busyId = busyPluginId,
                        onMove = onMove,
                        onToggle = onToggle,
                        onDownload = download,
                        loginContent = loginContent,
                        onSync = onSyncLikedAccount,
                        onLogout = onLogoutAccount,
                        onUninstall = onUninstallById,
                        reordering = deckReordering,
                    )
                }
            }
            if (installedAccounts.size > 1) item("hint") {
                Text(
                    when {
                        deckReordering -> "拖动右侧把手调整优先级，首个启用的平台为主音源。"
                        deckExpanded -> "轻点卡片登录或右侧圆标管理，点上方「排序」可拖动调整主音源。"
                        else -> "点按前卡或露边展开全部账号，首个启用的平台为主音源。"
                    },
                    Modifier.padding(horizontal = 12.dp),
                    color = spec.indexMuted,
                    fontSize = 12.sp,
                )
            }
            item("advanced") { advanced() }
        } else {
            item("search") {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    PlatformField(
                        query, { query = it }, "搜索插件", spec, Modifier.weight(1f),
                        leading = {
                            Icon(Icons.Rounded.Search, null, tint = spec.mutedInk, modifier = Modifier.size(20.dp))
                        },
                        trailing = if (query.isEmpty()) null else ({
                            StoreTool(CodaSfGlyph.Close, "清空搜索", spec, true) { query = "" }
                        }),
                    )
                    Box(Modifier.platformGlass(spec, 99.dp, 2.dp)) {
                        StoreTool(CodaSfGlyph.Refresh, "刷新目录", spec, idle, onRefreshDiscovery)
                    }
                }
            }
            item("catalog") {
                StoreActions(
                    if (custom) "自定义源" else "社区源", spec, idle, busyPluginId,
                    progress, failures, downloadable.size, query.isBlank(),
                    { editSource = true }, { confirm(onDownloadAll) }, { confirm(onRetry) },
                )
            }
            if (catalog.error != null || catalog.items.isEmpty() || matches.isEmpty()) {
                item("feedback") {
                    val feedback = when {
                        catalog.error != null -> catalog.feedback
                        catalog.items.isNotEmpty() -> "没有找到匹配的插件"
                        catalog.catalogName.isBlank() -> "正在加载目录…"
                        else -> catalog.feedback
                    }
                    Column(Modifier.fillMaxWidth().padding(16.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                        Text(feedback, textAlign = TextAlign.Center, color = spec.secondaryInk, fontSize = 14.sp)
                        if (catalog.error != null) PlatformPill("重试刷新", spec, idle, onClick = onRefreshDiscovery)
                    }
                }
            }
            val groups = matches.groupBy { it.installed || it.id in localIds }.toSortedMap()
            groups.entries.forEachIndexed { i, (present, rows) ->
                item("group-$present") {
                    Spacer(Modifier.height(if (i == 0) 8.dp else 24.dp))
                    IndexHeading(if (present) "已安装" else "可获取", spec, "${rows.size} PLUGINS")
                    Spacer(Modifier.height(8.dp))
                }
                itemsIndexed(rows, key = { _, item -> "plugin:" + item.id }, contentType = { _, _ -> "plugin" }) { index, entry ->
                    StorePluginCard(entry, present, spec, progress, busyPluginId, download,
                        installedAccounts.firstOrNull { it.pluginId == entry.id }, index == 0, index == rows.lastIndex)
                }
            }
        }
    }

    if (editSource) PlatformDialog("插件源", spec, { editSource = false }) {
        Text("自定义目录或深链", color = spec.secondaryInk, fontSize = 14.sp)
        PlatformField(hubUrlInput, onHubUrlChange, "catalog.json 或 codaomni://hub", spec)
        if (custom) PlatformPill("恢复社区自动发现", spec, idle) {
            editSource = false
            onResetDiscovery()
        }
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End)) {
            PlatformPill("取消", spec, accent = false) { editSource = false }
            PlatformPill("应用", spec, idle && hubUrlInput.isNotBlank()) {
                editSource = false
                onConnectHub()
            }
        }
    }

    pending?.let { action ->
        PlatformConfirm(
            "第三方社区扩展确认",
            "以下音乐平台扩展由第三方开源社区提供，下载后仅在您本机隔离沙盒中运行。" +
                "Coda-Omni 本体不内置商业曲库，也不代理或留存任何账号凭据。请遵守各平台用户协议与版权规范。",
            "同意并下载", spec, { pending = null },
        ) {
            pending = null
            action()
        }
    }
}

@Composable
private fun StoreTool(glyph: CodaSfGlyph, label: String, spec: LiquidGlassSpec, enabled: Boolean, action: () -> Unit) {
    Box(Modifier.size(48.dp).iosTactileClickable(enabled = enabled, role = Role.Button, onClick = action),
        contentAlignment = Alignment.Center) {
        CodaSfIcon(glyph, tint = if (enabled) spec.foregroundInk else spec.mutedInk.copy(alpha = 0.5f),
            size = 17.dp, contentDescription = label)
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun StoreActions(
    label: String,
    spec: LiquidGlassSpec,
    idle: Boolean,
    busyId: String?,
    progress: PackageProgress?,
    failures: Int,
    count: Int,
    unfiltered: Boolean,
    edit: () -> Unit,
    downloadAll: () -> Unit,
    retry: () -> Unit,
) {
    FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
        PlatformPill(
            if (busyId == "__hub__") "连接中…" else label, spec, idle, accent = false,
            trailingGlyph = CodaSfGlyph.ChevronDown, onClick = edit,
        )
        when {
            busyId == "__refresh__" -> Text("刷新中…", Modifier.padding(vertical = 12.dp), color = spec.secondaryInk)
            busyId == "__all__" && progress != null -> Text(
                "已完成 ${progress.completed}/${progress.total}", Modifier.padding(vertical = 12.dp), color = spec.secondaryInk,
            )
            failures > 1 -> PlatformPill("重试失败项 ($failures)", spec, idle, onClick = retry)
            unfiltered && count > 1 -> PlatformPill("全部下载与更新", spec, idle, onClick = downloadAll)
        }
    }
}
