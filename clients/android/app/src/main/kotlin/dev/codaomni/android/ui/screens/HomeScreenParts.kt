// Android 主页纯净空态引导卡片组件：克制建筑感排版、微边框容器与双操作胶囊。

package dev.codaomni.android.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.LiquidGlassSpec

@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun HomeEmptyStateCard(
    hasInstalledPlatforms: Boolean,
    isLight: Boolean,
    spec: LiquidGlassSpec,
    onOpenPlatforms: () -> Unit,
    onRetry: () -> Unit,
    onImportLocalAudio: () -> Unit,
) {
    val cardShape = IosSquircleShape(24.dp)
    val cardFill = if (isLight) Color(0xFFF3F4F7) else Color(0xFF14151A)
    val cardBorder = if (isLight) Color(0x10141518) else Color(0x14FFFFFF)
    val emblemFill = if (isLight) Color(0x0D141518) else Color(0x14FFFFFF)

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(cardShape)
            .background(cardFill)
            .border(0.5.dp, cardBorder, cardShape)
            .padding(horizontal = 24.dp, vertical = 32.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Box(
            modifier = Modifier
                .size(52.dp)
                .clip(CircleShape)
                .background(emblemFill),
            contentAlignment = Alignment.Center,
        ) {
            CodaSfIcon(glyph = CodaSfGlyph.MusicNote, tint = spec.secondaryInk, size = 24.dp)
        }
        Spacer(modifier = Modifier.height(14.dp))
        if (!hasInstalledPlatforms) {
            Text(
                text = "欢迎使用 Coda-Omni",
                color = spec.foregroundInk,
                textAlign = TextAlign.Center,
                fontSize = 17.sp,
                letterSpacing = (-0.25).sp,
                fontWeight = FontWeight.SemiBold,
            )
            Spacer(modifier = Modifier.height(6.dp))
            Text(
                text = "纯净无损播放器，按需在插件中心添加音乐平台，或直接导入本机无损音频",
                color = spec.mutedInk,
                textAlign = TextAlign.Center,
                fontSize = 13.5.sp,
                lineHeight = 20.sp,
            )
            Spacer(modifier = Modifier.height(20.dp))
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Button(
                    onClick = onOpenPlatforms,
                    shape = IosSquircleShape(99.dp),
                    contentPadding = PaddingValues(horizontal = 18.dp, vertical = 10.dp),
                    modifier = Modifier.heightIn(min = 42.dp),
                    colors = ButtonDefaults.buttonColors(containerColor = spec.primaryCtaBg, contentColor = spec.primaryCtaFg),
                ) { Text("下载平台插件", fontSize = 13.5.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, softWrap = false) }
                Button(
                    onClick = onImportLocalAudio,
                    shape = IosSquircleShape(99.dp),
                    contentPadding = PaddingValues(horizontal = 18.dp, vertical = 10.dp),
                    modifier = Modifier.heightIn(min = 42.dp),
                    colors = ButtonDefaults.buttonColors(containerColor = spec.secondaryCtaBg, contentColor = spec.secondaryCtaFg),
                ) { Text("导入本地音频", fontSize = 13.5.sp, fontWeight = FontWeight.Medium, maxLines = 1, softWrap = false) }
            }
        } else {
            Text(
                text = "暂未加载到推荐内容",
                color = spec.foregroundInk,
                textAlign = TextAlign.Center,
                fontSize = 17.sp,
                letterSpacing = (-0.25).sp,
                fontWeight = FontWeight.SemiBold,
            )
            Spacer(modifier = Modifier.height(6.dp))
            Text(
                text = "请检查网络连接后重试，或直接导入本机无损音频开始聆听",
                color = spec.mutedInk,
                textAlign = TextAlign.Center,
                fontSize = 13.5.sp,
                lineHeight = 20.sp,
            )
            Spacer(modifier = Modifier.height(20.dp))
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Button(
                    onClick = onRetry,
                    shape = IosSquircleShape(99.dp),
                    contentPadding = PaddingValues(horizontal = 18.dp, vertical = 10.dp),
                    modifier = Modifier.heightIn(min = 42.dp),
                    colors = ButtonDefaults.buttonColors(containerColor = spec.primaryCtaBg, contentColor = spec.primaryCtaFg),
                ) { Text("重试加载", fontSize = 13.5.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, softWrap = false) }
                Button(
                    onClick = onImportLocalAudio,
                    shape = IosSquircleShape(99.dp),
                    contentPadding = PaddingValues(horizontal = 18.dp, vertical = 10.dp),
                    modifier = Modifier.heightIn(min = 42.dp),
                    colors = ButtonDefaults.buttonColors(containerColor = spec.secondaryCtaBg, contentColor = spec.secondaryCtaFg),
                ) { Text("导入本地音频", fontSize = 13.5.sp, fontWeight = FontWeight.Medium, maxLines = 1, softWrap = false) }
            }
        }
    }
}
