// 验证随机历史、插播与失败跳转的队列边界。
package dev.codaomni.shared

import org.junit.Assert.*
import org.junit.Test

class QueueControllerTest {
    private val songs = "ABCD".map { SongModel(it.toString(), title = it.toString()) }
    private fun shuffled() = QueueController().apply {
        loopMode = LoopMode.SHUFFLE
        setQueue(songs)
        selectIndex(3)
        selectIndex(1)
    }

    @Test
    fun previousAndNextWalkRealHistoryAcrossMovesAndRemoval() {
        val queue = shuffled()
        assertEquals("D", queue.movePrevious()?.id)
        assertEquals("A", queue.movePrevious()?.id)
        assertNull(queue.movePrevious())
        queue.moveItem(3, 1)
        assertEquals("D", queue.moveNext()?.id)
        assertEquals("B", queue.moveNext()?.id)
        queue.removeAt(1)
        assertEquals("A", queue.movePrevious()?.id)
        assertEquals("B", queue.moveNext()?.id)
        queue.clear()
        assertNull(queue.movePrevious())
        assertNull(queue.moveNext())
    }

    @Test
    fun insertWinsAndFailedAttemptsDoNotPolluteHistory() {
        val queue = shuffled()
        queue.movePrevious()
        queue.enqueueNext(songs[2])
        assertEquals("C", queue.moveNext()?.id)
        assertEquals("D", queue.movePrevious()?.id)
        assertEquals("C", queue.moveNext()?.id)
        val confirmed = QueueController(waitForPlayback = true)
        confirmed.loopMode = LoopMode.SHUFFLE
        confirmed.setQueue(songs)
        confirmed.confirmPlayback()
        confirmed.selectIndex(1)
        confirmed.selectIndex(2)
        confirmed.confirmPlayback()
        assertEquals("A", confirmed.movePrevious()?.id)
    }

    @Test
    fun historyIncludesAtMostTwoHundredVisits() {
        val queue = shuffled()
        repeat(260) { queue.moveNext() }
        repeat(199) { assertNotNull(queue.movePrevious()) }
        assertNull(queue.movePrevious())
    }

    @Test
    fun skipEligibilityAndRepeatOneRespectManualActions() {
        val queue = QueueController()
        queue.setQueue(songs.take(1))
        assertFalse(queue.canAutoSkip)
        queue.setQueue(songs)
        assertTrue(queue.canAutoSkip)
        queue.loopMode = LoopMode.REPEAT_ONE
        assertFalse(queue.canAutoSkip)
        assertEquals("A", queue.moveNext(manual = false)?.id)
        assertEquals("B", queue.moveNext()?.id)
        queue.loopMode = LoopMode.SEQUENCE
        queue.selectIndex(3)
        assertFalse(queue.canAutoSkip)
    }
}
