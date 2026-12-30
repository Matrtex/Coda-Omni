// 曲目操作沿用分屏弹窗和中性分组底色，避免窗口淡入时下层歌词或行标题透出。
package dev.codaomni.android

import androidx.compose.animation.*
import androidx.compose.animation.core.MutableTransitionState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.DialogWindowProvider
import dev.codaomni.android.ui.components.*

@Composable
internal fun SongActionPanel(title: String, hint: String?, dismiss: () -> Unit, content: @Composable () -> Unit) {
    val spec = LocalGlassSpec.current
    val motion = LocalMotion.current
    val state = remember { MutableTransitionState(false).also { it.targetState = true } }
    val close = { state.targetState = false }
    if (state.isIdle && !state.targetState) {
        LaunchedEffect(Unit) { dismiss() }
        return
    }
    PaneDialog(close) {
        val window = (LocalView.current.parent as? DialogWindowProvider)?.window
        DisposableEffect(window) {
            window?.setWindowAnimations(0)
            onDispose {}
        }
        AnimatedVisibility(
            state,
            enter = if (motion) scaleIn(tween(180, easing = indexEase), initialScale = .94f) else EnterTransition.None,
            exit = if (motion) scaleOut(tween(130, easing = indexEase), targetScale = .96f) else ExitTransition.None,
        ) {
            Column(
                Modifier.widthIn(max = 360.dp).fillMaxWidth().clip(IosSquircleShape(IndexRadii.ConfirmDialog))
                    .background(spec.groupPaper).verticalScroll(rememberScrollState()),
            ) {
                Column(Modifier.padding(horizontal = 20.dp, vertical = 14.dp), Arrangement.spacedBy(4.dp)) {
                    Text(title, Modifier.semantics { heading() }, color = spec.foregroundInk,
                        fontSize = 18.sp, lineHeight = 23.sp, fontWeight = FontWeight.SemiBold,
                        maxLines = 2, overflow = TextOverflow.Ellipsis)
                    if (hint != null) Text(hint, color = spec.indexMuted, fontSize = 13.sp, lineHeight = 18.sp)
                }
                Spacer(Modifier.fillMaxWidth().height(.5.dp).background(spec.rule))
                content()
                Spacer(Modifier.fillMaxWidth().height(.5.dp).background(spec.rule))
                Box(Modifier.fillMaxWidth().iosTactileClickable(role = Role.Button, onClick = close)
                    .heightIn(min = 50.dp), contentAlignment = Alignment.Center) {
                    Text("关闭", color = spec.foregroundInk, fontWeight = FontWeight.SemiBold, fontSize = 16.sp)
                }
            }
        }
    }
}

@Composable
internal fun SongActionRow(label: String, glyph: CodaSfGlyph, enabled: Boolean = true, onClick: () -> Unit) {
    val spec = LocalGlassSpec.current
    val ink = if (enabled) spec.foregroundInk else spec.indexMuted
    Row(Modifier.fillMaxWidth().iosTactileClickable(enabled = enabled, role = Role.Button, onClick = onClick)
        .heightIn(min = 48.dp).padding(horizontal = 20.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
        CodaSfIcon(glyph, ink, 20.dp)
        Text(label, color = ink, fontSize = 16.sp, lineHeight = 21.sp)
    }
}
