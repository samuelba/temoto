package dev.samuelba.temoto.core.model

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ModelTest {

    @Test
    fun `versions are compared by their numbers`() {
        assertTrue("0.10.0".isNewerVersionThan("0.9.3"))
        assertTrue("1.0.0".isNewerVersionThan("0.9.3-debug"))
        assertFalse("0.9.3".isNewerVersionThan("0.9.3"))
        assertFalse("0.9.3".isNewerVersionThan("0.10.0"))
        assertFalse("later".isNewerVersionThan("0.1.0"))
    }

    @Test
    fun `a run goes on where it was paused`() {
        val started = Run(startedAt = null).toggled(now = 1_000)
        assertTrue(started.isRunning)
        assertEquals(11_000L, started.endsAt(10_000))
        val paused = started.toggled(now = 4_000)
        assertFalse(paused.isRunning)
        assertEquals(3_000, paused.elapsed(now = 99_000))
        assertNull(paused.endsAt(10_000))
        val resumed = paused.toggled(now = 100_000)
        assertEquals(5_000, resumed.elapsed(now = 102_000))
        assertEquals(107_000L, resumed.endsAt(10_000))
    }

    @Test
    fun `a clock that was set back does not make time negative`() {
        assertEquals(0, Run(startedAt = 5_000).elapsed(now = 1_000))
    }

    @Test
    fun `a track goes on by itself until its end`() {
        val progress = Progress(position = 10_000, length = 60_000, speed = 2f, canSeek = true, since = 1_000)
        assertEquals(16_000, progress.at(now = 4_000))
        assertEquals("the clock was set back", 10_000, progress.at(now = 0))
        assertEquals(60_000, progress.at(now = 999_000))
        assertEquals(10_000, progress.copy(speed = 0f).at(now = 999_000))
    }

    @Test
    fun `colors are read strictly`() {
        assertEquals(Rgb(0xE4572E), Rgb.parse("#e4572e"))
        listOf("", "#fff", "e4572e", "#zzzzzz", "#-12345", "#+12345", "#e4572eff").forEach {
            assertNull(it, Rgb.parse(it))
        }
    }
}
