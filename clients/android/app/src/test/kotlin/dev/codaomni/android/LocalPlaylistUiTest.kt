// 验证自建歌单全屏详情页、大封面遮罩自选封面交互、等宽中性功能格与状态机流转。
package dev.codaomni.android

import android.graphics.Bitmap
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.*
import androidx.compose.ui.unit.dp
import dev.codaomni.android.ui.components.*
import dev.codaomni.android.ui.screens.*
import dev.codaomni.shared.LocalPlaylist
import dev.codaomni.shared.PlaylistCoverImage
import dev.codaomni.shared.SongModel
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import kotlin.math.abs

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class LocalPlaylistLogicTest {
    @Test
    fun storeNavigationTransitionsOpenFullscreenDetailWithoutBottomSheet() {
        val ctx = RuntimeEnvironment.getApplication()
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Unconfined)
        try {
            val store = PlaylistStore(ctx, scope) {}
            store.openManager()
            assertTrue(store.open)
            assertNull(store.selected)

            store.openPlaylist("pl-alpha")
            assertEquals("pl-alpha", store.selected)
            assertFalse("进入全屏详情时不应同时保留底部管理 Sheet", store.open)

            store.closePlaylist()
            assertNull(store.selected)
            assertFalse(store.open)
        } finally {
            scope.cancel()
        }
    }

    @Test
    fun coverTokensAndOverlayRulesHold() {
        assertTrue(LocalPlaylistLayoutTokens.DetailCoverSize in 168.dp..196.dp)
        assertTrue(LocalPlaylistLayoutTokens.DialogCoverSize in 168.dp..196.dp)

        assertTrue(shouldShowCoverPickerOverlay(hasCustomCover = false, isEditingCover = false))
        assertFalse(shouldShowCoverPickerOverlay(hasCustomCover = true, isEditingCover = false))
        assertTrue(shouldShowCoverPickerOverlay(hasCustomCover = true, isEditingCover = true))
    }
}

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], qualifiers = "w390dp-h844dp-mdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class LocalPlaylistUiTest {
    @get:Rule val rule = adaptiveComposeRule()

    private fun sampleSongs() = listOf(
        SongModel("101", "source-alpha", "夜航星", "不才"),
        SongModel("102", "source-beta", "海阔天空", "Beyond"),
        SongModel("103", "local", "本地采样", "Local Artist"),
    )

    private fun sampleCover(): Pair<PlaylistCoverImage, androidx.compose.ui.graphics.ImageBitmap> {
        val bmp = Bitmap.createBitmap(64, 64, Bitmap.Config.ARGB_8888).apply {
            eraseColor(android.graphics.Color.rgb(48, 120, 210))
        }
        val out = java.io.ByteArrayOutputStream()
        bmp.compress(Bitmap.CompressFormat.PNG, 100, out)
        val cover = PlaylistCoverImage(
            mimeType = "image/png",
            width = 64,
            height = 64,
            dataBase64 = java.util.Base64.getEncoder().encodeToString(out.toByteArray()),
        )
        return cover to bmp.asImageBitmap()
    }

    @Test
    fun editableCoverPicksDirectlyWhenEmptyAndOffersReplaceOrResetWhenCustom() {
        val (cover, bmp) = sampleCover()
        var custom by mutableStateOf<PlaylistCoverImage?>(null)
        var picked = 0
        var reset = 0

        rule.setContent {
            CompositionLocalProvider(LocalMotion provides false) {
                CodaTheme(isLight = true) {
                    PlaylistEditableCover(
                        customCover = custom,
                        coverBitmap = if (custom != null) bmp else null,
                        size = LocalPlaylistLayoutTokens.DetailCoverSize,
                        cornerRadius = LocalPlaylistLayoutTokens.DetailCoverRadius,
                        isEditingCover = false,
                        spec = LiquidGlassSpec.Light,
                        onPickCover = { picked++ },
                        onResetCover = { reset++ },
                        showMenuWhenHasCover = true,
                    )
                }
            }
        }

        rule.onNodeWithText("自选封面").assertDoesNotExist()
        rule.onNodeWithContentDescription("自选歌单封面").performClick()
        assertEquals(1, picked)

        rule.runOnUiThread { custom = cover }
        rule.onNodeWithContentDescription("更换歌单封面").performClick()
        rule.onNodeWithText("更换封面").assertIsDisplayed().performClick()
        assertEquals(2, picked)

        rule.onNodeWithContentDescription("更换歌单封面").performClick()
        rule.onNodeWithText("恢复默认封面").assertIsDisplayed().performClick()
        assertEquals(1, reset)
    }

    @Test
    fun fullscreenLocalPlaylistSupportsPlayMenuExportInlineReorderAndRemove() {
        val songs = sampleSongs()
        var playlist by mutableStateOf(LocalPlaylist("Alpha Mix", emptyList(), id = "pl-alpha"))
        var playedIndex = -1
        var exported = false
        var edited = false
        var deleted = false
        var removedSong: SongModel? = null
        var backed = false

        rule.setContent {
            CompositionLocalProvider(LocalMotion provides false) {
                CodaTheme(isLight = true) {
                    LocalPlaylistDetailScreen(
                        playlist = playlist,
                        activeSongKey = null,
                        isPlaying = false,
                        isLight = true,
                        exportRetryPending = false,
                        onBack = { backed = true },
                        onPlayTrack = { playedIndex = it },
                        onAddAllToQueue = {},
                        onEnqueueNext = {},
                        onPickCover = {},
                        onResetCover = {},
                        onEditMetadata = { edited = true },
                        onExportPlaylist = { exported = true },
                        onRetryExport = {},
                        onDiscardExport = {},
                        onMoveTrack = { _, _ -> },
                        onRemoveTrack = { removedSong = it },
                        onDeletePlaylist = { deleted = true },
                    )
                }
            }
        }

        rule.onNodeWithText("Alpha Mix").assertIsDisplayed()
        val play = rule.onNodeWithContentDescription("播放全部")
        play.assertIsDisplayed().assertIsNotEnabled()
            .assert(SemanticsMatcher.expectValue(SemanticsProperties.Role, Role.Button))
            .assertWidthIsEqualTo(48.dp).assertHeightIsEqualTo(48.dp)
        rule.onNodeWithText("播放全部").assertDoesNotExist()
        play.performTouchInput { click() }
        assertEquals(-1, playedIndex)
        rule.runOnIdle { playlist = playlist.copy(songs = songs) }
        rule.onNodeWithText("自建歌单 · 3 首曲目").assertIsDisplayed()
        play.assertIsEnabled()
        val glyph = rule.onNodeWithContentDescription("播放全部", useUnmergedTree = true)
        val rest = glyph.fetchSemanticsNode().boundsInRoot
        assertEquals(rule.onNodeWithText("Alpha Mix").fetchSemanticsNode().boundsInRoot.center.x, rest.center.x, 1f)
        rule.mainClock.autoAdvance = false
        play.performTouchInput { down(center) }
        rule.mainClock.advanceTimeBy(400)
        assertTrue(glyph.fetchSemanticsNode().boundsInRoot.width < rest.width)
        play.assertWidthIsEqualTo(48.dp).assertHeightIsEqualTo(48.dp)
        play.performTouchInput { cancel() }
        rule.mainClock.autoAdvance = true
        assertEquals(rest.width, glyph.fetchSemanticsNode().boundsInRoot.width, 0.1f)
        assertEquals(-1, playedIndex)
        play.performClick()
        assertEquals(0, playedIndex)

        rule.onNodeWithText("夜航星").assertIsDisplayed()
        rule.onNodeWithText("整理").performClick()
        rule.onNodeWithText("整理曲目").assertIsDisplayed()
        rule.onAllNodesWithText("移除").onFirst().performClick()
        assertEquals("101", removedSong?.id)
        rule.onAllNodesWithText("完成").onFirst().performClick()
        rule.onNodeWithText("歌单曲目").assertIsDisplayed()

        rule.onNodeWithContentDescription("歌单更多操作").performClick()
        rule.onNodeWithText("编辑名称与封面").assertIsDisplayed().performClick()
        assertTrue(edited)

        rule.onNodeWithContentDescription("歌单更多操作").performClick()
        rule.onNodeWithText("导出歌单 JSON").assertIsDisplayed().performClick()
        assertTrue(exported)

        rule.onNodeWithContentDescription("歌单更多操作").performClick()
        rule.onNodeWithText("删除歌单").assertIsDisplayed().performClick()
        assertTrue(deleted)

        rule.onNodeWithContentDescription("返回").performClick()
        assertTrue(backed)
    }

    @Test
    fun managerActionTilesRenderEqualWidthAndHonorEnabledState() {
        val clicks = mutableListOf<String>()
        rule.setContent {
            CompositionLocalProvider(LocalMotion provides false) {
                CodaTheme(isLight = true) {
                    Row(
                        modifier = Modifier.width(340.dp).fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        PlaylistActionTile(CodaSfGlyph.Plus, "新建", LiquidGlassSpec.Light, true, Modifier.weight(1f)) {
                            clicks.add("new")
                        }
                        PlaylistActionTile(CodaSfGlyph.Import, "导入", LiquidGlassSpec.Light, true, Modifier.weight(1f)) {
                            clicks.add("import")
                        }
                        PlaylistActionTile(CodaSfGlyph.Share, "导出全部", LiquidGlassSpec.Light, false, Modifier.weight(1f)) {
                            clicks.add("export")
                        }
                    }
                }
            }
        }

        val b1 = rule.onNodeWithText("新建").getUnclippedBoundsInRoot()
        val b2 = rule.onNodeWithText("导入").getUnclippedBoundsInRoot()
        val b3 = rule.onNodeWithText("导出全部").getUnclippedBoundsInRoot()
        assertTrue("三个功能格应处于同一行", abs(b1.top.value - b2.top.value) <= 2f)
        assertTrue("三个功能格应处于同一行", abs(b2.top.value - b3.top.value) <= 2f)

        rule.onNodeWithText("新建").performClick()
        rule.onNodeWithText("导入").performClick()
        rule.onNodeWithText("导出全部").assertIsNotEnabled()
        assertEquals(listOf("new", "import"), clicks)
    }
}
