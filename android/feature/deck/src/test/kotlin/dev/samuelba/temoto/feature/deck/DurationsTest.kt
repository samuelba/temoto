package dev.samuelba.temoto.feature.deck

import androidx.compose.ui.unit.dp
import dev.samuelba.temoto.core.model.Area
import org.junit.Assert.assertEquals
import org.junit.Test

class DurationsTest {

    @Test
    fun `durations are short`() {
        assertEquals("0:00", formatDuration(999))
        assertEquals("4:07", formatDuration(247_900))
        assertEquals("1:04:07", formatDuration(3_847_000))
        assertEquals("4:07.009", formatPrecisely(247_009))
        assertEquals("1:04:07.900", formatPrecisely(3_847_900))
        assertEquals("5:00", formatRemaining(300_000))
        assertEquals("5:00", formatRemaining(299_001))
        assertEquals("0:01", formatRemaining(1))
        assertEquals("0:00", formatRemaining(-5))
    }

    @Test
    fun `cells fill the screen and are not stretched too far`() {
        val phone = CellGrid(390.dp, 690.dp, columns = 4, rows = 7)
        assertEquals(390f, phone.size(Area(0, 0, 4, 7)).width.value, 0.01f)
        assertEquals(690f, phone.size(Area(0, 0, 4, 7)).height.value, 0.01f)
        val wide = CellGrid(1_990.dp, 690.dp, columns = 4, rows = 7)
        val cell = wide.size(Area(0, 0, 1, 1))
        assertEquals(1.8f, cell.width / cell.height, 0.01f)
        val left = wide.x(Area(0, 0, 4, 1))
        assertEquals(1_990f, (left * 2 + wide.size(Area(0, 0, 4, 1)).width).value, 0.1f)
    }
}
