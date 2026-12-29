// 唱片内页共用分组、开关、读数及等宽拨档。开关整行只有一个命中节点。
package dev.codaomni.android.ui.components

import androidx.compose.animation.core.*
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.*
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.*
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.*

internal val LiquidGlassSpec.groupPaper get() = if (isLight) Color(0xFFF0F0F3) else Color(0xFF1B1C20)
internal val LiquidGlassSpec.indexMuted get() = if (isLight) Color(0xFF646773) else Color(0xFFB1B3BC)
internal val LiquidGlassSpec.rule get() = foregroundInk.copy(alpha = if (isLight) .065f else .075f)
internal val indexEase = CubicBezierEasing(.2f, 0f, 0f, 1f)

@Composable
internal fun IndexMark(spec: LiquidGlassSpec) {
    Canvas(Modifier.size(18.dp)) {
        listOf(.22f, .61f, .96f, .55f, .3f).forEachIndexed { i, h ->
            val x = (i + .5f) * size.width / 5
            val dy = (size.height - 2.dp.toPx()) * h / 2
            drawLine(spec.platformAccent, Offset(x, center.y - dy), Offset(x, center.y + dy), 2.dp.toPx(), StrokeCap.Round)
        }
    }
}

internal fun Modifier.grooves(spec: LiquidGlassSpec) = drawBehind {
    repeat(10) { drawCircle(spec.foregroundInk.copy(.04f), (14 + it * 5).dp.toPx(),
        Offset(size.width - 34.dp.toPx(), 22.dp.toPx()), style = androidx.compose.ui.graphics.drawscope.Stroke(.75.dp.toPx())) }
}

@Composable
internal fun IndexHeading(number: Int, title: String, spec: LiquidGlassSpec, count: String = "") {
    Row(Modifier.fillMaxWidth().padding(horizontal = 12.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(number.toString().padStart(2, '0'), Modifier.clearAndSetSemantics {}, fontFamily = FontFamily.Monospace,
            fontSize = 12.sp, letterSpacing = .6.sp, color = spec.indexMuted)
        Text(title, Modifier.weight(1f).padding(start = 10.dp), color = spec.foregroundInk,
            fontSize = 14.sp, fontWeight = FontWeight.Medium)
        if (count.isNotEmpty() && LocalDensity.current.fontScale <= 1.2f)
            Text(count, fontSize = 11.sp, fontFamily = FontFamily.Monospace, color = spec.indexMuted)
    }
}

@Composable
internal fun IndexToggle(label: String, value: Boolean, spec: LiquidGlassSpec, enabled: Boolean = true,
    change: (Boolean) -> Unit) {
    val q = animateFloatAsState(if (value) 1f else 0f, tween(if (LocalMotion.current) 160 else 0, easing = indexEase))
    Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).alpha(if (enabled) 1f else .55f)
        .toggleable(value, enabled, Role.Switch, change), verticalAlignment = Alignment.CenterVertically) {
        Text(label, Modifier.weight(1f), color = spec.foregroundInk, fontSize = 15.sp)
        Box(Modifier.size(46.dp, 28.dp).drawBehind {
            val off = if (spec.isLight) Color(0xFFCED0D6) else Color(0xFF484950)
            drawRoundRect(lerp(off, spec.platformAccent, q.value), cornerRadius = androidx.compose.ui.geometry.CornerRadius(size.height / 2))
        }.padding(2.dp)) {
            Box(Modifier.offset { IntOffset((18.dp.toPx() * q.value).toInt(), 0) }.size(24.dp)
                .shadow(2.dp, CircleShape).background(Brush.verticalGradient(0f to Color.White,
                    .58f to Color(0xFFFBFBFD), 1f to Color(0xFFD8DAE0))).drawBehind {
                    drawCircle(Color(0xFFB3B6BF), 1.55.dp.toPx())
                })
        }
    }
}

@Composable
internal fun IndexSegments(labels: List<String>, selected: Int, spec: LiquidGlassSpec, modifier: Modifier = Modifier,
    numeric: Boolean = false, select: (Int) -> Unit) {
    if (labels.isEmpty()) return
    val slot = selected.coerceIn(labels.indices)
    val pos = animateFloatAsState(slot.toFloat(), tween(if (LocalMotion.current) 180 else 0, easing = indexEase))
    BoxWithConstraints(modifier.heightIn(min = 48.dp), contentAlignment = Alignment.CenterStart) {
        val fontScale = LocalDensity.current.fontScale
        val width = maxWidth / labels.size
        if (labels.size > 4 || width < (if (numeric) 71.dp else 54.dp) * fontScale || fontScale > 1.65f) {
            var open by remember { mutableStateOf(false) }
            Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).iosTactileClickable { open = true },
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.End) {
                Text(labels[slot], color = spec.foregroundInk, fontSize = 14.sp)
                CodaSfIcon(CodaSfGlyph.ChevronDown, spec.indexMuted, 12.dp)
            }
            DropdownMenu(open, { open = false }, shape = IosSquircleShape(16.dp), containerColor = spec.groupPaper) {
                labels.forEachIndexed { i, label ->
                    DropdownMenuItem(text = { Text(label, color = spec.foregroundInk) }, trailingIcon = {
                        if (slot == i) Text("✓", color = spec.platformAccent)
                    }, onClick = { open = false; select(i) })
                }
            }
        } else {
            Box(Modifier.fillMaxWidth().height(if (numeric) 36.dp else 40.dp).clip(IosSquircleShape(11.dp))
                .background(if (spec.isLight) Color(0xFFE0E1E6) else Color(0xFF28292F)).drawBehind {
                    if (numeric) for (i in 1 until labels.size) {
                        val x = size.width * i / labels.size
                        for (y in listOf(0f, size.height - 2.dp.toPx()))
                            drawLine(spec.foregroundInk.copy(.24f), Offset(x,y), Offset(x,y + 2.dp.toPx()), .8.dp.toPx())
                    }
                }) {
                Box(Modifier.offset { IntOffset((width.toPx() * pos.value).toInt(), 0) }.width(width).fillMaxHeight()
                    .padding(2.5.dp).shadow(2.dp, IosSquircleShape(9.dp))
                    .background(if (spec.isLight) Color(0xFFFCFCFE) else Color(0xFF4A4B54)))
            }
            Row(Modifier.fillMaxWidth().selectableGroup()) {
                labels.forEachIndexed { i, label ->
                    Row(Modifier.weight(1f).heightIn(min = 48.dp).tactileSelectable(i == slot, Role.Tab) { select(i) },
                        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.Center) {
                        if (numeric && i == slot) {
                            Box(Modifier.size(4.25.dp).background(spec.platformAccent, CircleShape))
                            Spacer(Modifier.width(5.dp))
                        }
                        Text(label, fontSize = if (numeric) 13.sp else 14.sp, color = if (i == slot) spec.foregroundInk else spec.indexMuted,
                            fontWeight = if (i == slot) FontWeight.SemiBold else FontWeight.Normal)
                    }
                }
            }
        }
    }
}

@Composable
internal fun UsageScale(bytes: Long, limitMb: Int, spec: LiquidGlassSpec, modifier: Modifier) {
    if (bytes < 0 || limitMb <= 0 || LocalDensity.current.fontScale > 1.2f) { Spacer(modifier); return }
    Canvas(modifier.height(14.dp)) {
        if (size.width < 66.dp.toPx()) return@Canvas
        val fraction = (bytes / (limitMb * 1048576f)).coerceIn(0f, 1f)
        for (i in 0..30) {
            val x = i * size.width / 30
            val dy = if (i % 5 == 0) 5.dp.toPx() else 2.75.dp.toPx()
            drawLine(spec.foregroundInk.copy(if (i <= fraction * 30) .54f else .18f),
                Offset(x, center.y - dy), Offset(x, center.y + dy), 1.dp.toPx())
        }
        val x = size.width * fraction
        drawLine(spec.platformAccent, Offset(x, 0f), Offset(x, size.height), 2.5.dp.toPx())
    }
}
