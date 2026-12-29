package dev.samuelba.temoto.feature.deck

import androidx.compose.ui.unit.dp
import dev.samuelba.temoto.core.model.Area
import dev.samuelba.temoto.core.model.Dial
import dev.samuelba.temoto.core.model.Grid
import dev.samuelba.temoto.feature.deck.tile.Hands
import dev.samuelba.temoto.feature.deck.tile.handsAt
import java.time.LocalTime
import org.junit.Assert.assertEquals
import org.junit.Test

class DurationsTest {

    @Test
    fun `hands point to the time`() {
        val time = LocalTime.of(15, 30, 45)
        assertEquals(Hands(hour = 105f, minute = 184.5f, second = 270f), handsAt(time, Dial.PLAIN))
        assertEquals("it jumps every minute", 180f, handsAt(time, Dial.STATION).minute)
    }

    @Test
    fun `the second hand of a station waits for the full minute`() {
        fun second(seconds: Double) =
            handsAt(LocalTime.MIDNIGHT.plusNanos((seconds * 1e9).toLong()), Dial.STATION).second
        assertEquals(0f, second(0.0))
        assertEquals(180f, second(29.25), 0.01f)
        assertEquals(360f, second(58.5), 0.01f)
        assertEquals(360f, second(59.9))
    }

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
    fun `cells fill the screen whatever their shape`() {
        val phone = CellGrid(390.dp, 690.dp, Grid(columns = 4, rows = 7))
        assertEquals(390f, phone.size(Area(0, 0, 4, 7)).width.value, 0.01f)
        assertEquals(690f, phone.size(Area(0, 0, 4, 7)).height.value, 0.01f)
        val wide = CellGrid(1_990.dp, 690.dp, Grid(columns = 4, rows = 7))
        assertEquals(0f, wide.x(Area(0, 0, 4, 1)).value, 0.01f)
        assertEquals(1_990f, wide.size(Area(0, 0, 4, 1)).width.value, 0.1f)
        assertEquals(490f, wide.size(Area(0, 0, 1, 1)).width.value, 0.1f)
    }

    @Test
    fun `a fine grid narrows its gaps to fit the screen`() {
        val fine = CellGrid(376.dp, 776.dp, Grid(columns = 64, rows = 64))
        assertEquals(376f, fine.size(Area(0, 0, 64, 64)).width.value, 0.01f)
        assertEquals(776f, fine.size(Area(0, 0, 64, 64)).height.value, 0.01f)
        val cell = fine.size(Area(0, 0, 1, 1))
        val gap = fine.x(Area(1, 0, 1, 1)) - fine.x(Area(0, 0, 1, 1)) - cell.width
        assertEquals(cell.width.value, gap.value, 0.01f)
    }
}
