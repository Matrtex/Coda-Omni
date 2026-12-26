// 验证私有缓存的路径隔离、完整发布、坏包回源、清理代次和按字节淘汰。
package dev.codaomni.android.storage

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class MediaDiskCacheTest {
    @get:Rule val folder = TemporaryFolder()
    private val store by lazy { MediaDiskCache(folder.root, 8L) }

    private fun write(key: String, size: Int = 4) {
        val entry = checkNotNull(store.begin(cacheId(key), size.toLong()))
        entry.append(ByteArray(size) { it.toByte() }, 0, size)
        assertTrue(entry.publish())
    }

    private fun hit(key: String) = store.open(cacheId(key))?.use { it.readBytes().size }

    @Test
    fun filesystemNamesNeverIncludeOpaqueInput() {
        assertNull(store.begin("../ticket", 1))
        assertNotEquals(cacheId("a:", "b"), cacheId("a", ":b"))
        write("../path/secret?ticket=123")
        assertTrue(folder.root.listFiles()!!.single().name.matches(Regex("[a-f0-9]{64}\\.[a-f0-9]{64}")))
    }

    @Test
    fun readsRefreshLruAndResizeImmediatelyEvicts() {
        write("a")
        write("b")
        assertEquals(4, hit("a"))
        write("c")
        assertNull(hit("b"))
        assertEquals(4, hit("a"))
        assertEquals(8L, store.usage())
        assertEquals(4L, store.resize(4L))
        assertNull(hit("c"))
        assertEquals(4, hit("a"))
        assertNull(store.begin(cacheId("d"), 5L))
    }

    @Test
    fun partialOrCorruptOrExternallyRemovedFilesCannotHit() {
        val partial = store.begin(cacheId("a"), 4L)!!
        partial.append(ByteArray(2), 0, 2)
        assertNull(hit("a"))
        assertFalse(partial.publish())
        write("a")
        folder.root.listFiles()!!.single().writeBytes(ByteArray(4))
        assertNull(hit("a"))
        assertEquals(0L, store.usage())
        write("a")
        folder.root.listFiles()!!.single().delete()
        assertNull(hit("a"))
        write("a")
        assertEquals(4, hit("a"))
    }

    @Test
    fun clearFencesLateWritesAndStartupReapsOrphans() {
        folder.newFile("orphan.part")
        val late = store.begin(cacheId("a"), 2L)!!
        late.append(ByteArray(2), 0, 2)
        assertEquals(1, folder.root.listFiles()!!.size)
        store.clear()
        assertFalse(late.publish())
        assertNull(hit("a"))
        assertEquals(0L, store.usage())
    }
}
