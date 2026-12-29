// 账户页、全高侧栏和「我的」共用账户状态、曲库入口及方案切换条。
package dev.codaomni.android.ui.components

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

internal object PanelTypography {
    val title = TextStyle(fontSize = 17.sp, lineHeight = 23.sp, letterSpacing = (-0.25).sp, fontWeight = FontWeight.SemiBold)
    val section = TextStyle(fontSize = 12.sp, lineHeight = 16.sp, letterSpacing = 0.2.sp, fontWeight = FontWeight.SemiBold)
    val item = TextStyle(fontSize = 15.sp, lineHeight = 20.sp, letterSpacing = (-0.15).sp, fontWeight = FontWeight.Medium)
    val value = TextStyle(fontSize = 13.sp, lineHeight = 18.sp, fontWeight = FontWeight.Normal, fontFeatureSettings = "tnum")
}

internal fun Modifier.menuGlass(spec: LiquidGlassSpec, radius: Dp) = iosLiquidGlass(
    cornerRadius = radius,
    tintAlpha = LiquidGlassOpticalParams.unifiedRequestedTint(spec.isLight),
    blurRadius = LiquidGlassOpticalParams.unifiedBlurRadiusDp(spec.isLight),
    elevation = 8.dp,
    isLight = spec.isLight,
)

@Composable
internal fun HomeMenuComparison(spec: LiquidGlassSpec) {
    val menu = LocalHomeMenu.current
    ComparisonStrip("首页菜单方案对比", spec, HomeMenuPlan.entries, menu.plan, { it.label }, menu.select)
}

@Composable
internal fun HomeLayoutComparison(spec: LiquidGlassSpec) {
    val layout = LocalHomeLayout.current
    ComparisonStrip("首页排版对比", spec, HomeLayout.entries, layout.current, { it.label }, layout.select)
}

@Composable
private fun <T> ComparisonStrip(
    title: String, spec: LiquidGlassSpec, choices: List<T>, selected: T, label: (T) -> String, select: (T) -> Unit,
) {
    Column(verticalArrangement = Arrangement.spacedBy(7.dp)) {
        Text(title, color = spec.secondaryInk, fontSize = 13.sp, fontWeight = FontWeight.SemiBold,
            modifier = Modifier.padding(start = 5.dp))
        Row(Modifier.fillMaxWidth().selectableGroup().compactGlass(spec.isLight).padding(3.dp), verticalAlignment = Alignment.CenterVertically) {
            choices.forEach { plan ->
                val active = plan == selected
                Box(
                    Modifier.weight(if (plan == choices.last()) 1.14f else 1f)
                        .tactileSelectable(active, role = Role.RadioButton) { select(plan) }
                        .clip(IosSquircleShape(18.dp))
                        .background(if (active) spec.platformAccent.copy(alpha = 0.14f) else Color.Transparent)
                        .heightIn(min = 40.dp).padding(vertical = 4.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(label(plan), color = if (active) spec.platformAccent else spec.foregroundInk,
                        fontSize = 12.sp, lineHeight = 16.sp, fontWeight = FontWeight.SemiBold, textAlign = TextAlign.Center)
                }
            }
        }
    }
}

@Composable
internal fun MenuAvatar(spec: LiquidGlassSpec, size: Dp) {
    val menu = LocalHomeMenu.current
    Box(Modifier.size(size).clip(CircleShape).background(spec.platformAccent.copy(alpha = 0.11f)),
        contentAlignment = Alignment.Center) {
        when {
            menu.avatar != null -> Image(menu.avatar, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
            menu.name.isNotBlank() -> Text(menu.name.take(1), color = spec.platformAccent,
                fontSize = (size.value * 0.42f).sp, fontWeight = FontWeight.Bold)
            else -> CodaSfIcon(CodaSfGlyph.Person, tint = spec.platformAccent, size = size * 0.52f)
        }
    }
}

@Composable
private fun RowScope.MenuIdentity(spec: LiquidGlassSpec) {
    val menu = LocalHomeMenu.current
    MenuAvatar(spec, 52.dp)
    Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
        Text(menu.name.ifBlank { "Coda-Omni" }, color = spec.foregroundInk, fontSize = 21.sp, fontWeight = FontWeight.Bold,
            maxLines = 1, overflow = TextOverflow.Ellipsis)
        Text(if (menu.signedIn > 0) "个人账户" else "尚未登录", color = spec.secondaryInk, fontSize = 13.sp)
    }
}

@Composable
internal fun ColumnScope.AccountMenuContent(
    side: Boolean,
    spec: LiquidGlassSpec,
    close: () -> Unit,
    onNavigate: (ProfileSubpage) -> Unit,
    onPlaylists: () -> Unit,
    onProfile: () -> Unit,
) {
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        if (side) Text("Coda-Omni", Modifier.weight(1f), color = spec.foregroundInk,
            fontSize = 26.sp, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
        else MenuIdentity(spec)
        LiquidGlassOrbButton(40.dp, close, isLight = spec.isLight, touchSize = 48.dp) {
            CodaSfIcon(CodaSfGlyph.Close, tint = spec.foregroundInk, size = 15.dp, contentDescription = "关闭菜单")
        }
    }
    Spacer(Modifier.height(16.dp))
    HomeLayoutComparison(spec)
    Spacer(Modifier.height(12.dp))
    if (side) {
        HomeMenuComparison(spec)
        MenuHeading("音源", spec)
        MenuGroup(spec) { PlatformEntry(spec, onNavigate) }
        MenuHeading("我的曲库", spec)
        LibraryEntries(spec, onNavigate)
        MenuDivider(spec)
        MenuRow("我的歌单", CodaIconKind.Library, spec, LocalHomeMenu.current.playlists.toString(), onClick = onPlaylists)
        MenuDivider(spec)
        LocalEntry(spec, onNavigate)
        MenuHeading("偏好", spec)
        SettingsEntry(spec, onNavigate)
        Spacer(Modifier.height(22.dp))
        Spacer(Modifier.weight(1f))
        HorizontalDivider(color = spec.dividerColor)
        Row(Modifier.fillMaxWidth().iosTactileClickable(onClick = onProfile).padding(vertical = 14.dp),
            verticalAlignment = Alignment.CenterVertically) {
            MenuIdentity(spec)
            CodaSfIcon(CodaSfGlyph.ChevronRight, tint = spec.mutedInk, size = 12.dp)
        }
    } else if (dev.codaomni.android.ui.screens.useTwoColumns()) {
        Row(horizontalArrangement = Arrangement.spacedBy(18.dp)) {
            Box(Modifier.weight(1f)) {
                MenuGroup(spec) {
                    PlatformEntry(spec, onNavigate)
                    MenuDivider(spec)
                    LocalEntry(spec, onNavigate)
                }
            }
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                MenuGroup(spec) { SettingsEntry(spec, onNavigate) }
                HomeMenuComparison(spec)
            }
        }
    } else {
        MenuGroup(spec) {
            PlatformEntry(spec, onNavigate)
            MenuDivider(spec)
            LocalEntry(spec, onNavigate)
        }
        Spacer(Modifier.height(12.dp))
        MenuGroup(spec) { SettingsEntry(spec, onNavigate) }
        Spacer(Modifier.height(16.dp))
        HomeMenuComparison(spec)
    }
}

@Composable
internal fun ProfileMenuEntries(spec: LiquidGlassSpec, onNavigate: (ProfileSubpage) -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(16.dp)) {
        HomeLayoutComparison(spec)
        HomeMenuComparison(spec)
        ProfileManagementEntries(spec, onNavigate)
        ProfileLibraryEntries(spec, onNavigate)
    }
}

@Composable
internal fun ProfileManagementEntries(spec: LiquidGlassSpec, onNavigate: (ProfileSubpage) -> Unit) {
    Column(Modifier.fillMaxWidth().menuGlass(spec, 22.dp)) {
        PlatformEntry(spec, onNavigate)
        MenuDivider(spec)
        LocalEntry(spec, onNavigate)
        MenuDivider(spec)
        SettingsEntry(spec, onNavigate)
    }
}

@Composable
internal fun ProfileLibraryEntries(spec: LiquidGlassSpec, onNavigate: (ProfileSubpage) -> Unit) {
    Column(Modifier.fillMaxWidth().menuGlass(spec, 22.dp)) { LibraryEntries(spec, onNavigate) }
}

@Composable
private fun MenuGroup(spec: LiquidGlassSpec, content: @Composable ColumnScope.() -> Unit) {
    val color = Color.White.copy(alpha = if (spec.isLight) 0.60f else 0.10f)
    Column(Modifier.fillMaxWidth().clip(IosSquircleShape(20.dp)).background(color), content = content)
}

@Composable
private fun MenuHeading(label: String, spec: LiquidGlassSpec) {
    Text(label, Modifier.padding(start = 6.dp, top = 24.dp, bottom = 8.dp),
        color = spec.secondaryInk, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
}

@Composable
private fun MenuDivider(spec: LiquidGlassSpec) {
    HorizontalDivider(Modifier.padding(start = 46.dp, end = 14.dp), thickness = 0.5.dp,
        color = spec.foregroundInk.copy(alpha = 0.14f))
}

@Composable
private fun PlatformEntry(spec: LiquidGlassSpec, navigate: (ProfileSubpage) -> Unit) {
    val menu = LocalHomeMenu.current
    val status = if (menu.enabled == 0) "添加或管理音乐平台" else "已启用 ${menu.enabled} 个平台 · 已登录 ${menu.signedIn} 个"
    MenuRow("音乐平台与账号", CodaIconKind.AllPlatforms, spec, description = status) { navigate(ProfileSubpage.PLATFORM_MANAGER) }
}

@Composable
private fun LocalEntry(spec: LiquidGlassSpec, navigate: (ProfileSubpage) -> Unit) {
    MenuRow("本地音乐", CodaIconKind.LocalMusic, spec, "${LocalHomeMenu.current.local} 首") { navigate(ProfileSubpage.LOCAL) }
}

@Composable
private fun SettingsEntry(spec: LiquidGlassSpec, navigate: (ProfileSubpage) -> Unit) {
    MenuRow("设置与关于", CodaIconKind.Settings, spec) { navigate(ProfileSubpage.SETTINGS) }
}

@Composable
private fun LibraryEntries(spec: LiquidGlassSpec, navigate: (ProfileSubpage) -> Unit) {
    MenuRow("我喜欢的", CodaIconKind.Liked, spec, "${LocalHomeMenu.current.liked} 首") { navigate(ProfileSubpage.LIKED) }
    MenuDivider(spec)
    MenuRow("最近播放", CodaIconKind.Report, spec) { navigate(ProfileSubpage.RECENT) }
}

@Composable
private fun MenuRow(
    label: String,
    icon: CodaIconKind,
    spec: LiquidGlassSpec,
    value: String = "",
    description: String = "",
    onClick: () -> Unit,
) {
    Row(Modifier.fillMaxWidth().iosTactileClickable(pressedScale = 0.98f, onClick = onClick)
        .heightIn(min = 54.dp).padding(horizontal = 12.dp, vertical = 10.dp),
        horizontalArrangement = Arrangement.spacedBy(9.dp), verticalAlignment = Alignment.CenterVertically) {
        CodaIcon(icon, tint = if (icon == CodaIconKind.Liked) spec.platformAccent else spec.foregroundInk, size = 24.dp)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Text(label, color = spec.foregroundInk, fontSize = 16.sp, fontWeight = FontWeight.SemiBold)
            if (description.isNotEmpty()) Text(description, color = spec.secondaryInk, fontSize = 12.sp, lineHeight = 17.sp)
        }
        if (value.isNotBlank()) Text(value, color = spec.secondaryInk, style = PanelTypography.value)
        CodaSfIcon(CodaSfGlyph.ChevronRight, tint = spec.mutedInk.copy(alpha = 0.7f), size = 12.dp)
    }
}
