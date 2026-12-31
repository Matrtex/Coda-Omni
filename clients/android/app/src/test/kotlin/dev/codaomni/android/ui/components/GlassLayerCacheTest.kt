// 检查玻璃镜片复用及动画、主题、位置变化触发的参数更新。
package dev.codaomni.android.ui.components

import androidx.compose.ui.geometry.Size
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class GlassLayerCacheTest {
    @Test
    fun reusesStaticLensAndRefreshesWhenOpticsChange() {
        val cache = GlassLayerCache()
        val base = LensParams(Size(200f, 50f), 2f, true, 25f, 20)
        assertTrue(cache.updateLens(base))
        assertFalse(cache.updateLens(base.copy()))
        listOf(base.copy(light = false), base.copy(density = 3f), base.copy(tint = 0.6f),
            base.copy(glow = 1f), base.copy(expansion = 0.4f), base.copy(tension = 0.1f),
            base.copy(center = 70f), base.copy(fade = 12f), base.copy(size = Size(180f, 50f))).forEach {
            assertTrue(cache.updateLens(it))
            assertTrue(cache.updateLens(base))
        }
    }
}
