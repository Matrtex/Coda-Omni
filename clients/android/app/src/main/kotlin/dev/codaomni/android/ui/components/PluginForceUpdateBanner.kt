// Android 插件强制更新全局强提示横幅：下载中显示「正在更新必要插件…」，校验/网络失败显示错误并支持一键重试。

package dev.codaomni.android.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.shared.PluginForceUpdateStatusModel

@Composable
fun PluginForceUpdateBanner(
    status: PluginForceUpdateStatusModel?,
    isLight: Boolean,
    onRetry: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val st = status ?: return
    if (st.state != "updating" && st.state != "failed") return
    val isFailed = st.state == "failed"
    val accent = if (isFailed) Color(0xFFFA2D48) else Color(0xFF3B82F6)
    val bg = if (isLight) accent.copy(alpha = 0.14f) else accent.copy(alpha = 0.24f)
    val ink = if (isLight) Color(0xFF111827) else Color(0xFFF8FAFC)
    val text = st.message.ifBlank {
        if (isFailed) "插件更新失败，请重试" else "正在更新必要插件…"
    }
    val shape = IosSquircleShape(16.dp)

    Row(
        modifier = modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp, vertical = 8.dp)
            .clip(shape)
            .background(if (isLight) Color(0xF5FFFFFF) else Color(0xEB181A20))
            .background(bg)
            .border(1.dp, accent.copy(alpha = 0.45f), shape)
            .padding(horizontal = 14.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(
                text = text,
                color = ink,
                fontSize = 13.sp,
                fontWeight = FontWeight.SemiBold,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
            if (isFailed && st.failedItems.isNotEmpty()) {
                val detail = st.failedItems.take(2).joinToString("；") { item ->
                    val err = item.error?.takeIf { it.isNotBlank() } ?: "更新失败"
                    "${item.name}：$err"
                }
                Text(
                    text = detail,
                    color = ink.copy(alpha = 0.78f),
                    fontSize = 11.5.sp,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        if (isFailed) {
            Button(
                onClick = onRetry,
                shape = IosSquircleShape(99.dp),
                colors = ButtonDefaults.buttonColors(containerColor = accent, contentColor = Color.White),
                contentPadding = PaddingValues(horizontal = 14.dp, vertical = 0.dp),
                modifier = Modifier.heightIn(min = 34.dp),
            ) {
                Text("重试", fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
            }
        }
    }
}
