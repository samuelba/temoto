package dev.samuelba.temoto.core.link

import dev.samuelba.temoto.core.link.wire.Frame
import dev.samuelba.temoto.core.model.Picture
import dev.samuelba.temoto.core.model.PictureId
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File

class DeckCacheTest {

    @get:Rule
    val folder = TemporaryFolder()

    private val cache by lazy { DeckCache(folder.root) }
    private val icon = PictureId("ab".repeat(16))
    private val other = PictureId("cd".repeat(16))

    private fun layout(columns: Int) = Frame.Message(
        """{"type":"layout","columns":$columns,"rows":6,"orientation":"portrait","light":false,"accent":"#e4572e","pages":[]}"""
            .toByteArray(),
    )

    @Test
    fun `keeps the latest layout and only the icons it shows`() {
        val kept = cache.of("a1")
        assertNull(kept.layout())
        assertTrue(kept.icons().isEmpty())
        kept.keep(layout(4), setOf(icon, other))
        kept.keep(icon, Picture(byteArrayOf(1)))
        kept.keep(other, Picture(byteArrayOf(2)))
        kept.keep(layout(5), setOf(icon))
        assertEquals(5, cache.of("a1").layout()?.grid?.columns)
        assertArrayEquals(byteArrayOf(1), cache.of("a1").icons().getValue(icon).png)
        assertEquals(setOf(icon), cache.of("a1").icons().keys)
    }

    @Test
    fun `a damaged one is as good as none`() {
        cache.of("a1").keep(Frame.Message("{\"type\":\"lay".toByteArray()), emptySet())
        cache.of("b2").keep(Frame.Message("{\"type\":\"alive\"}".toByteArray()), emptySet())
        assertNull(cache.of("a1").layout())
        assertNull(cache.of("b2").layout())
    }

    @Test
    fun `an icon cannot be written elsewhere`() {
        cache.of("a1").keep(PictureId("../../x"), Picture(byteArrayOf(1)))
        assertTrue(folder.root.walk().none(File::isFile))
    }

    @Test
    fun `forgets the desktops that are not paired`() {
        listOf("a1", "b2").forEach { cache.of(it).keep(layout(4), emptySet()) }
        cache.keepOnly(setOf("b2"))
        assertNull(cache.of("a1").layout())
        assertEquals(4, cache.of("b2").layout()?.grid?.columns)
    }
}
