// 音源页共用的玻璃材质、触控胶囊、输入框和分屏安全弹层。
package dev.codaomni.android.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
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

internal fun Modifier.platformGlass(spec: LiquidGlassSpec, radius: Dp = 22.dp, elevation: Dp = 4.dp) =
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
            Modifier.platformGlass(spec, 99.dp, 1.dp)
                .background(ink.copy(alpha = if (accent && enabled) 0.075f else 0.045f))
                .padding(horizontal = 15.dp, vertical = 7.dp),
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
        modifier = modifier.fillMaxWidth().platformGlass(spec, if (lines == 1) 99.dp else 16.dp, 2.dp)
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
            Modifier.fillMaxWidth().platformGlass(spec, 26.dp, 10.dp)
                .verticalScroll(rememberScrollState()).padding(20.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Text(title, fontSize = 20.sp, fontWeight = FontWeight.Bold, color = spec.foregroundInk)
            content()
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun PlatformConfirm(
    title: String,
    message: String,
    confirmLabel: String,
    spec: LiquidGlassSpec,
    dismiss: () -> Unit,
    confirm: () -> Unit,
) {
    PlatformDialog(title, spec, dismiss) {
        Text(message, fontSize = 15.sp, lineHeight = 22.sp, color = spec.secondaryInk)
        FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End)) {
            PlatformPill("取消", spec, accent = false, onClick = dismiss)
            PlatformPill(confirmLabel, spec, onClick = confirm)
        }
    }
}
