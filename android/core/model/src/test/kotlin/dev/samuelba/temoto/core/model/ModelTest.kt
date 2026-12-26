package dev.samuelba.temoto.core.model

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ModelTest {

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
    fun `colors are read strictly`() {
        assertEquals(Rgb(0xE4572E), Rgb.parse("#e4572e"))
        listOf("", "#fff", "e4572e", "#zzzzzz", "#-12345", "#+12345", "#e4572eff").forEach {
            assertNull(it, Rgb.parse(it))
        }
    }
}
