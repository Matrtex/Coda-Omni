// 音源页共用的玻璃材质、实面按钮、输入框和分屏安全弹层。
package dev.codaomni.android.ui.components

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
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

internal fun Modifier.platformGlass(spec: LiquidGlassSpec, radius: Dp = 22.dp, elevation: Dp = 4.dp) =
    if (radius >= 48.dp) compactGlass(spec.isLight) else iosLiquidGlass(
        cornerRadius = radius,
        isLight = spec.isLight,
        tintAlpha = LiquidGlassOpticalParams.unifiedRequestedTint(spec.isLight),
        blurRadius = LiquidGlassOpticalParams.unifiedBlurRadiusDp(spec.isLight),
        elevation = elevation,
    )

@Composable
internal fun PlatformButton(
    label: String,
    spec: LiquidGlassSpec,
    enabled: Boolean = true,
    accent: Boolean = true,
    trailingGlyph: CodaSfGlyph? = null,
    glyph: FolioGlyph? = null,
    modifier: Modifier = Modifier,
    onClick: () -> Unit,
) {
    val ink = if (accent && enabled) spec.primaryCtaFg else spec.foregroundInk
    Box(
        modifier.iosTactileClickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .sizeIn(minWidth = 48.dp, minHeight = 48.dp),
        contentAlignment = Alignment.Center,
    ) {
        val tint = if (enabled) ink else spec.mutedInk.copy(alpha = 0.55f)
        Row(
            Modifier.folioFace(if (accent && enabled) spec.primaryCtaBg else spec.secondaryCtaBg)
                .heightIn(min = 36.dp)
                .padding(horizontal = 15.dp, vertical = 7.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            if (glyph != null) FolioIcon(glyph, if (accent && enabled) spec.spark else tint, 16.dp)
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
        modifier = modifier.fillMaxWidth().folioFace(spec.inputBg, 14.dp)
            .semantics { contentDescription = hint },
        textStyle = TextStyle(color = spec.foregroundInk, fontSize = 15.sp, lineHeight = 21.sp),
        cursorBrush = SolidColor(spec.foregroundInk),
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
    destructive: Boolean = false,
    confirm: () -> Unit,
) {
    PlatformDialog(title, spec, dismiss) {
        Text(message, fontSize = 15.sp, lineHeight = 22.sp, color = spec.secondaryInk)
        FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End)) {
            val cancel = remember { FocusRequester() }
            PlatformButton("取消", spec, accent = false, modifier = Modifier.focusRequester(cancel), onClick = dismiss)
            if (destructive) LaunchedEffect(Unit) { cancel.requestFocus() }
            if (destructive) {
                androidx.compose.material3.TextButton(onClick = confirm) { Text(confirmLabel, color = spec.danger) }
            } else PlatformButton(confirmLabel, spec, onClick = confirm)
        }
    }
}
