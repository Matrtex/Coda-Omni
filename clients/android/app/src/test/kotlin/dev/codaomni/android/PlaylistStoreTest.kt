// 验证 Android PlaylistStore 损坏库保护与安全恢复、Activity 重建后暂存导出不丢以及重命名/删歌/删单持久化。
package dev.codaomni.android

import android.content.Context
import dev.codaomni.shared.LocalPlaylist
import dev.codaomni.shared.PlaylistJson
import dev.codaomni.shared.SongModel
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import java.io.File

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class PlaylistStoreTest {
    private fun context(): Context = RuntimeEnvironment.getApplication()

    @Test
    fun corruptStorePreservesOriginalAndRecoversSafelyWithBackup() = runBlocking {
        val ctx = context()
        val playlistsFile = File(ctx.filesDir, "playlists.json")
        ctx.filesDir.listFiles()?.filter { it.name.startsWith("playlists") }?.forEach { it.delete() }
        val corruptContent = "{broken-json-keep-me"
        playlistsFile.writeText(corruptContent, Charsets.UTF_8)

        val messages = mutableListOf<String>()
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Unconfined)
        val store = PlaylistStore(ctx, scope) { messages.add(it) }
        store.awaitInit()

        assertFalse("损坏库启动后不应允许直接写入", store.ready)
        assertTrue("损坏库应标记为 corrupted", store.corrupted)
        assertTrue("损坏态入口应允许点击直达恢复界面", store.ready || store.corrupted)
        assertEquals(corruptContent, playlistsFile.readText(Charsets.UTF_8))

        // 损坏状态下尝试写入必须被拒绝且不破坏原件
        store.edit("should-not-write") { it + LocalPlaylist("非法写入") }.join()
        assertEquals(corruptContent, playlistsFile.readText(Charsets.UTF_8))
        assertTrue(store.lists.isEmpty())

        // 执行安全恢复：先备份并校验，再恢复空库
        store.recoverCorruptStore().join()
        assertTrue("恢复后应进入可写状态", store.ready)
        assertFalse("恢复后应清除损坏标记", store.corrupted)
        val backupName = requireNotNull(store.corruptBackupName)
        val backupFile = File(ctx.filesDir, backupName)
        assertTrue("应生成带时间戳备份文件", backupFile.isFile)
        assertEquals(corruptContent, backupFile.readText(Charsets.UTF_8))
        assertEquals("[]", playlistsFile.readText(Charsets.UTF_8))

        // 恢复后可正常创建、重命名、删歌、删单并跨重启持久化
        val s1 = SongModel("9007199254740993", "source-alpha", "普通曲", "甲", kind = "song")
        val s2 = SongModel("9007199254740993", "source-alpha", "云盘曲", "甲", kind = "cloud")
        store.edit("created") { listOf(LocalPlaylist("测试单", listOf(s1, s2), id = "pl-1")) }.join()
        store.edit("renamed") { all ->
            all.map { it.copy(title = "已重命名", songs = it.songs.filterNot { s -> s.songKey == s1.songKey }) }
        }.join()

        val restarted = PlaylistStore(ctx, CoroutineScope(SupervisorJob() + Dispatchers.Unconfined)) {}
        restarted.awaitInit()
        assertEquals(1, restarted.lists.size)
        assertEquals("已重命名", restarted.lists[0].title)
        assertEquals(1, restarted.lists[0].songs.size)
        assertEquals("cloud", restarted.lists[0].songs[0].normalizedKind)

        restarted.edit("deleted") { emptyList() }.join()
        val afterDelete = PlaylistStore(ctx, CoroutineScope(SupervisorJob() + Dispatchers.Unconfined)) {}
        afterDelete.awaitInit()
        assertTrue(afterDelete.lists.isEmpty())
    }

    @Test
    fun pendingExportSurvivesRecreatedStoreAndEditAwaitsInit() = runBlocking {
        val ctx = context()
        ctx.filesDir.listFiles()?.filter { it.name.startsWith("playlists") }?.forEach { it.delete() }

        val firstStore = PlaylistStore(ctx, CoroutineScope(SupervisorJob() + Dispatchers.Unconfined)) {}
        firstStore.awaitInit()
        val pl = LocalPlaylist("重建测试", listOf(SongModel("1001", "source-alpha", "星夜", "甲")), id = "pl-recreate")
        val json = PlaylistJson.encodeSingle(pl, 1735344000000L)
        val token = firstStore.stagePendingExport(json)

        // 模拟 Activity 重建：构造全新 PlaylistStore 实例，先通过 readPendingExport 保留令牌以支持失败重试，确认写成功后再清理
        val recreatedStore = PlaylistStore(ctx, CoroutineScope(SupervisorJob() + Dispatchers.Unconfined)) {}
        val firstAttempt = recreatedStore.readPendingExport(token)
        assertEquals(json, firstAttempt)
        val retryAttempt = recreatedStore.readPendingExport(token)
        assertEquals("写失败后令牌文件仍应保留以支持重试", json, retryAttempt)
        recreatedStore.clearPendingExport(token)
        assertNull("写成功后调用 clearPendingExport 才清理暂存文件", recreatedStore.readPendingExport(token))

        // 刚重建立即触发导入 edit，应自动等待 initJob 完成而不丢弃请求
        recreatedStore.edit("imported") { it + pl }.join()
        assertEquals(1, recreatedStore.lists.size)
        assertEquals("pl-recreate", recreatedStore.lists[0].id)
    }

    @Test
    fun customCoverCodecStripsMetadataPersistsOfflineAndSurvivesRecreation() = runBlocking {
        val ctx = context()
        ctx.filesDir.listFiles()?.filter { it.name.startsWith("playlists") }?.forEach { it.delete() }

        // 生成带 tEXt 敏感元数据的非方形 160x100 PNG 样图，验证 1:1 裁剪、去元数据与坏图保护
        val bmp = android.graphics.Bitmap.createBitmap(160, 100, android.graphics.Bitmap.Config.ARGB_8888)
        bmp.eraseColor(android.graphics.Color.rgb(42, 128, 220))
        val rawOut = java.io.ByteArrayOutputStream()
        bmp.compress(android.graphics.Bitmap.CompressFormat.PNG, 100, rawOut)
        bmp.recycle()
        val pngBytes = injectPngTextChunk(rawOut.toByteArray(), "GPS=39.9,116.4 /Users/alice/secret.png")

        val cover = PlaylistCoverCodec.processLocalCoverBytes(pngBytes)
        assertEquals("image/jpeg", cover.mimeType)
        assertEquals(100, cover.width)
        assertEquals(100, cover.height)
        val decodedJpeg = dev.codaomni.shared.PlaylistCoverValidator.decodeBase64Strict(cover.dataBase64)
        val jpegText = String(decodedJpeg, Charsets.ISO_8859_1)
        assertFalse(jpegText.contains("GPS=39.9"))
        assertFalse(jpegText.contains("alice"))
        assertFalse(jpegText.contains("tEXt"))

        // 坏图拒绝解码
        assertThrows(Exception::class.java) {
            PlaylistCoverCodec.processLocalCoverBytes("not-an-image".toByteArray())
        }

        // 草稿封面跨重建保活 + 离线重启持久化 + 移除恢复默认
        val store1 = PlaylistStore(ctx, CoroutineScope(SupervisorJob() + Dispatchers.Unconfined)) {}
        store1.awaitInit()
        val draftToken = store1.stageDraftCover(cover)
        val store2 = PlaylistStore(ctx, CoroutineScope(SupervisorJob() + Dispatchers.Unconfined)) {}
        store2.awaitInit()
        val recoveredDraft = requireNotNull(store2.readDraftCover(draftToken))
        assertEquals(cover, recoveredDraft)
        store2.clearDraftCover(draftToken)
        assertNull(store2.readDraftCover(draftToken))

        store2.edit("save-cover") {
            listOf(LocalPlaylist("封面歌单", emptyList(), id = "pl-cov", coverImage = recoveredDraft))
        }.join()
        val restarted = PlaylistStore(ctx, CoroutineScope(SupervisorJob() + Dispatchers.Unconfined)) {}
        restarted.awaitInit()
        assertEquals(cover, restarted.lists.single().coverImage)

        restarted.edit("clear-cover") { all -> all.map { it.copy(coverImage = null) } }.join()
        val afterClear = PlaylistStore(ctx, CoroutineScope(SupervisorJob() + Dispatchers.Unconfined)) {}
        afterClear.awaitInit()
        assertNull(afterClear.lists.single().coverImage)
    }

    private fun injectPngTextChunk(png: ByteArray, text: String): ByteArray {
        val iendOffset = png.size - 12
        val body = ("Comment\u0000$text").toByteArray(Charsets.UTF_8)
        val type = "tEXt".toByteArray(Charsets.US_ASCII)
        val crc = java.util.zip.CRC32().apply {
            update(type)
            update(body)
        }.value
        val out = java.io.ByteArrayOutputStream()
        out.write(png, 0, iendOffset)
        val len = body.size
        out.write((len ushr 24) and 0xFF)
        out.write((len ushr 16) and 0xFF)
        out.write((len ushr 8) and 0xFF)
        out.write(len and 0xFF)
        out.write(type)
        out.write(body)
        out.write(((crc ushr 24) and 0xFF).toInt())
        out.write(((crc ushr 16) and 0xFF).toInt())
        out.write(((crc ushr 8) and 0xFF).toInt())
        out.write((crc and 0xFF).toInt())
        out.write(png, iendOffset, 12)
        return out.toByteArray()
    }
}
