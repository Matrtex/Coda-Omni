// 验证国区短信入口保留本地号码并消除粘贴带入的重复区号。

package dev.codaomni.android.ui.components

import org.junit.Assert.assertEquals
import org.junit.Test

class SmsLoginTest {
    @Test
    fun normalizesOnlyChinaPrefix() {
        val number = "13800000000"
        for (prefix in listOf("", "+86", "86", "0086", "(+86) ")) {
            assertEquals(number, normalizeSmsPhone(prefix + "138-0000 0000"))
        }
        assertEquals("+44123", normalizeSmsPhone("+44 123"))
        assertEquals("86", normalizeSmsPhone("86"))
        assertEquals("18600000000", normalizeSmsPhone("18600000000"))
    }
}
