// 音源页共用的玻璃材质、触控胶囊、输入框和分屏安全弹层。
package dev.codaomni.android.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.animation.*
import androidx.compose.animation.core.*
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.window.*
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.*
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.font.FontFamily
import dev.codaomni.android.LocalPane
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

internal val LiquidGlassSpec.platformAccent: Color
    get() = if (isLight) Color(0xFFE52240) else IOS27_ACCENT_RED

internal fun Modifier.platformGlass(spec: LiquidGlassSpec, radius: Dp = IndexRadii.GroupCard, elevation: Dp = 4.dp) =
    if (radius >= 48.dp) compactGlass(spec.isLight) else iosLiquidGlass(
        cornerRadius = radius,
        isLight = spec.isLight,
        tintAlpha = 0.72f,
        elevation = elevation,
    )

@Composable
internal fun PlatformPill(
    label: String,
    spec: LiquidGlassSpec,
    enabled: Boolean = true,
    accent: Boolean = true,
    trailingGlyph: CodaSfGlyph? = null,
    onClick: () -> Unit,
) {
    val ink = if (accent) spec.platformAccent else spec.foregroundInk
    Box(
        Modifier.iosTactileClickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .sizeIn(minWidth = 48.dp, minHeight = 48.dp),
        contentAlignment = Alignment.Center,
    ) {
        val tint = if (enabled) ink else spec.mutedInk.copy(alpha = 0.55f)
        Row(
            Modifier.clip(IosSquircleShape(IndexRadii.Pill)).background(ink.copy(alpha =
                if (!accent || !enabled) .045f else if (spec.isLight) .085f else .15f))
                .heightIn(min = 30.dp).padding(horizontal = 14.dp, vertical = 5.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Text(label, color = tint, fontSize = 14.sp, lineHeight = 19.sp, fontWeight = FontWeight.SemiBold)
            if (trailingGlyph != null) CodaSfIcon(trailingGlyph, tint, 12.dp)
        }
    }
}

@Composable
internal fun PlatformField(
    value: String,
    onChange: (String) -> Unit,
    hint: String,
    spec: LiquidGlassSpec,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    lines: Int = 1,
    leading: (@Composable () -> Unit)? = null,
    trailing: (@Composable () -> Unit)? = null,
) {
    val focus = LocalFocusManager.current
    BasicTextField(
        value = value,
        onValueChange = onChange,
        modifier = modifier.fillMaxWidth().clip(IosSquircleShape(IndexRadii.Input)).background(spec.groupPaper)
            .semantics { contentDescription = hint },
        textStyle = TextStyle(color = spec.foregroundInk, fontSize = 15.sp, lineHeight = 21.sp),
        cursorBrush = SolidColor(spec.platformAccent),
        enabled = enabled,
        singleLine = lines == 1,
        maxLines = lines,
        keyboardOptions = KeyboardOptions(imeAction = if (lines == 1) ImeAction.Done else ImeAction.Default),
        keyboardActions = KeyboardActions(onDone = { focus.clearFocus() }),
        decorationBox = { input ->
            Row(
                Modifier.heightIn(min = 48.dp).padding(start = 15.dp, end = if (trailing == null) 15.dp else 0.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                leading?.invoke()
                Box(Modifier.weight(1f).padding(vertical = 11.dp)) {
                    if (value.isEmpty()) Text(hint, color = spec.mutedInk, fontSize = 15.sp,
                        maxLines = 1, overflow = TextOverflow.Ellipsis)
                    input()
                }
                trailing?.invoke()
            }
        },
    )
}

@Composable
internal fun PlatformDialog(
    title: String,
    spec: LiquidGlassSpec,
    dismiss: () -> Unit,
    content: @Composable ColumnScope.() -> Unit,
) {
    PaneDialog(dismiss) {
        Column(
            Modifier.fillMaxWidth().platformGlass(spec, IndexRadii.Dialog, 10.dp)
                .verticalScroll(rememberScrollState()).padding(20.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Text(title, fontSize = 20.sp, fontWeight = FontWeight.Bold, color = spec.foregroundInk)
            content()
        }
    }
}

@Composable
internal fun PlatformConfirm(
    title: String, message: String, confirmLabel: String, spec: LiquidGlassSpec,
    dismiss: () -> Unit, confirm: () -> Unit,
) {
    PaneDialog(dismiss) {
        val cancel = remember { FocusRequester() }
        val vertical = LocalDensity.current.fontScale > 1.2f
        Column(Modifier.widthIn(max = 310.dp).fillMaxWidth().platformGlass(spec, IndexRadii.ConfirmDialog, 10.dp)
            .verticalScroll(rememberScrollState()), horizontalAlignment = Alignment.CenterHorizontally) {
            Text(title, Modifier.padding(18.dp), color = spec.foregroundInk, fontSize = 17.sp,
                fontWeight = FontWeight.SemiBold, textAlign = TextAlign.Center)
            Text(message, Modifier.padding(horizontal = 18.dp).padding(bottom = 20.dp), fontSize = 14.sp,
                lineHeight = 21.sp, textAlign = TextAlign.Center, color = spec.indexMuted)
            Spacer(Modifier.fillMaxWidth().height(.5.dp).background(spec.rule))
            @Composable fun action(no: Boolean, modifier: Modifier) {
                Box(modifier.then(if (no) Modifier.focusRequester(cancel) else Modifier)
                    .iosTactileClickable(role = Role.Button, onClick = if (no) dismiss else confirm)
                    .heightIn(min = 50.dp), contentAlignment = Alignment.Center) {
                    Text(if (no) "取消" else confirmLabel, color = if (no) spec.foregroundInk else spec.platformAccent,
                        fontSize = 16.sp, fontWeight = if (no) FontWeight.SemiBold else FontWeight.Normal)
                }
            }
            if (vertical) {
                action(true, Modifier.fillMaxWidth())
                action(false, Modifier.fillMaxWidth())
            } else Row {
                action(true, Modifier.weight(1f))
                Spacer(Modifier.width(.5.dp).height(48.dp).background(spec.rule))
                action(false, Modifier.weight(1f))
            }
        }
        LaunchedEffect(Unit) { cancel.requestFocus() }
    }
}

@Composable
internal fun IndexSheet(label: String, spec: LiquidGlassSpec, dismiss: () -> Unit,
    back: (() -> Unit)? = null, content: @Composable ColumnScope.() -> Unit) {
    val state = remember { MutableTransitionState(false).also { it.targetState = true } }
    val close = { state.targetState = false }
    val latest by rememberUpdatedState(back ?: close)
    val motion = LocalMotion.current
    if (state.isIdle && !state.targetState) LaunchedEffect(Unit) { dismiss() }
    Dialog({ latest() }, properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
        val window = (LocalView.current.parent as? DialogWindowProvider)?.window
        // 全屏对话框由内容消化系统栏，避免 Android 15 的窗口偏移再次挤压底部。
        LaunchedEffect(window, spec.isLight) {
            window?.setDimAmount(if (spec.isLight) .30f else .50f)
            if (window != null && android.os.Build.VERSION.SDK_INT >= 30) {
                window.attributes = window.attributes.apply {
                    layoutInDisplayCutoutMode = android.view.WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
                    setFitInsetsTypes(0)
                }
            }
        }
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.BottomCenter) {
            Box(Modifier.matchParentSize().pointerInput(Unit) { detectTapGestures { close() } })
            AnimatedVisibility(state, enter = if (motion) slideInVertically(tween(240, easing = indexEase)) { it }
                else fadeIn(tween(140)), exit = if (motion) slideOutVertically(tween(180, easing = indexEase)) { it }
                else fadeOut(tween(140))) {
                val sheetShape = IosSquircleShape(IndexRadii.Sheet)
                Column(Modifier.windowInsetsPadding(LocalPane.current.margins).imePadding()
                    .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Top + WindowInsetsSides.Horizontal))
                    .widthIn(max = 540.dp).fillMaxWidth().menuGlass(spec, IndexRadii.Sheet)
                    .background(if (spec.isLight) Color(0x66ECEEF3) else Color(0x521C1D24), sheetShape)
                    .border(0.75.dp, if (spec.isLight) Color(0x90FFFFFF) else Color(0x22FFFFFF), sheetShape)
                    .pointerInput(Unit) { detectTapGestures {} }.grooves(spec)
                    .navigationBarsPadding().verticalScroll(key(label) { rememberScrollState() }).padding(horizontal = 20.dp)
                    .padding(top = 10.dp, bottom = 24.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    Box(Modifier.align(Alignment.CenterHorizontally).size(38.dp, 4.dp)
                        .background(spec.foregroundInk.copy(.22f), IosSquircleShape(2.dp)))
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                        IndexMark(spec)
                        if (LocalDensity.current.fontScale <= 1.2f)
                            Text(label, Modifier.padding(start = 8.dp), fontFamily = FontFamily.Monospace,
                                fontSize = 12.sp, letterSpacing = .55.sp, color = spec.indexMuted)
                        Spacer(Modifier.weight(1f))
                        Box(Modifier.sizeIn(minWidth = 48.dp, minHeight = 48.dp)
                            .iosTactileClickable { latest() }, contentAlignment = Alignment.CenterEnd) {
                            Text(if (back == null) "完成" else "返回", color = spec.platformAccent,
                                fontWeight = FontWeight.SemiBold, fontSize = 15.sp)
                        }
                    }
                    content()
                }
            }
        }
    }
}
