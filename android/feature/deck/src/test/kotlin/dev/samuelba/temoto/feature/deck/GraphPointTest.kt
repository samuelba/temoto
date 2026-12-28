package dev.samuelba.temoto.feature.deck

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class GraphPointTest {
    @Test
    fun `a speed that climbs is no flat line at the top`() {
        val climbing = listOf(50f, 100f, 300f).map { GraphPoint(1f, second = 0.1f, full = it) }.onOneScale()
        assertEquals(listOf(0.15f, 0.30f, 0.91f), climbing.map { Math.round(it.fill * 100) / 100f })
        assertEquals(0.03f, climbing[1].second!!, 0.001f)
    }

    @Test
    fun `next to nothing stays low`() {
        val quiet = List(3) { GraphPoint(0.01f, full = 1f) }.onOneScale()
        assertTrue(quiet.all { it.fill < 0.02f })
    }

    @Test
    fun `what is always full at the same stays as it is`() {
        val load = listOf(GraphPoint(0.4f), GraphPoint(1f))
        assertEquals(load, load.onOneScale())
        assertEquals(emptyList<GraphPoint>(), emptyList<GraphPoint>().onOneScale())
    }
}
