// 回归不同文字宽度、尾部和宽屏下的平台选择条最终位置。

package dev.codaomni.android.ui.screens

import org.junit.Assert.assertEquals
import org.junit.Test

class HomePlatformRailTest {
    @Test
    fun alignFromCollapsedSlots() {
        assertEquals(0, platformScrollTarget(0, 8, 46, 50, 275))
        assertEquals(46, platformScrollTarget(1, 8, 46, 37, 275))
        assertEquals(92, platformScrollTarget(2, 8, 46, 72, 275))
    }

    @Test
    fun clampToFinalContentWidth() {
        assertEquals(0, platformScrollTarget(4, 5, 46, 37, 320))
        assertEquals(130, platformScrollTarget(7, 8, 46, 37, 275))
        assertEquals(165, platformScrollTarget(6, 8, 46, 72, 275))
    }
}
