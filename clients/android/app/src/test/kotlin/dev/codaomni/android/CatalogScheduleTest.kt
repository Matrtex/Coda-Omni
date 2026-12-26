// 用单调时间模拟前后台切换、跨多个周期与手动刷新后的检查时间。
package dev.codaomni.android

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class CatalogScheduleTest {
    @Test
    fun delayedFirstAndSingleCatchUp() {
        val schedule = CatalogSchedule()
        assertNull(schedule.waitMs(0, false))
        assertEquals(15_000L, schedule.waitMs(200, true))
        assertEquals(0L, schedule.waitMs(15_200, true))
        schedule.checked(15_200)
        assertEquals(1L, schedule.waitMs(1_815_199, true))
        assertNull(schedule.waitMs(6_000_000, false))
        assertEquals(0L, schedule.waitMs(6_000_001, true))
        schedule.checked(6_000_001)
        assertEquals(1_800_000L, schedule.waitMs(6_000_001, true))
        schedule.checked(6_300_000)
        assertEquals(1_799_999L, schedule.waitMs(6_300_001, true))
    }
}
