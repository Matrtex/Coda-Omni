// Android 聚合搜索页视图：支持本地离线音频与已接入云端音乐平台联合搜索。

package dev.codaomni.android.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import dev.codaomni.android.ui.components.TrackLazyList
import dev.codaomni.shared.SongModel

@Composable
fun SearchScreen(
    keyword: String,
    onKeywordChange: (String) -> Unit,
    results: List<SongModel>,
    activeSongKey: String?,
    onSearch: () -> Unit,
    onPlayIndex: (Int) -> Unit,
) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        OutlinedTextField(
            value = keyword,
            onValueChange = onKeywordChange,
            placeholder = { Text("搜索歌曲、歌手或专辑...") },
            modifier = Modifier.weight(1f),
            singleLine = true,
        )
        Button(
            onClick = onSearch,
            colors = ButtonDefaults.buttonColors(containerColor = Color(0xFFFA2D48)),
        ) {
            Text("搜索")
        }
    }
    Spacer(modifier = Modifier.height(14.dp))
    TrackLazyList(results, activeSongKey, onPlay = onPlayIndex)
}
