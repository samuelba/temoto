package dev.samuelba.temoto.core.domain

import dev.samuelba.temoto.core.model.Area
import dev.samuelba.temoto.core.model.ChosenTime
import dev.samuelba.temoto.core.model.ComponentId
import dev.samuelba.temoto.core.model.Control
import dev.samuelba.temoto.core.model.CountdownEnd
import dev.samuelba.temoto.core.model.CountdownEnds
import dev.samuelba.temoto.core.model.Face
import dev.samuelba.temoto.core.model.Grid
import dev.samuelba.temoto.core.model.Layout
import dev.samuelba.temoto.core.model.Orientation
import dev.samuelba.temoto.core.model.Page
import dev.samuelba.temoto.core.model.PageId
import dev.samuelba.temoto.core.model.Placed
import dev.samuelba.temoto.core.model.Run
import dev.samuelba.temoto.core.testing.FakeDeckRepository
import dev.samuelba.temoto.core.testing.FakeTimerRepository
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class CountdownsTest {

    private val tea = ComponentId(1)
    private val stopwatch = ComponentId(2)
    private val paused = ComponentId(3)
    private val timers = FakeTimerRepository(
        "ab",
        mapOf(tea to Run(startedAt = 5_000, collected = 1_000), stopwatch to Run(5_000), paused to Run(null, 1_000)),
    )
    private val deck = FakeDeckRepository(
        Layout(
            Grid(4, 6), Orientation.PORTRAIT, isLight = false, accent = null,
            listOf(
                Page(
                    PageId(1), "Home",
                    listOf(
                        placed(tea, Control.Countdown(60), "Tea"),
                        placed(stopwatch, Control.Stopwatch(false)),
                        placed(paused, Control.Countdown(60)),
                    ),
                ),
            ),
            desktop = "ab",
        ),
    )
    private val countdowns = Countdowns(deck, timers)

    private fun ends(end: CountdownEnd) = CountdownEnds("ab", mapOf(tea to end))

    private fun placed(id: ComponentId, control: Control, label: String? = null) =
        Placed(id, Area(0, 0, 1, 1), control, Face(label))

    @Test
    fun `only countdowns that run have an end`() = runTest {
        assertEquals(ends(CountdownEnd(64_000, 60, "Tea")), countdowns.ends.first())
        timers.choose("ab", tea, ChosenTime(seconds = 10, insteadOf = 60))
        assertEquals(ends(CountdownEnd(14_000, 10, "Tea")), countdowns.ends.first())
    }

    @Test
    fun `nothing is known without a deck, or while it is that of another computer`() = runTest {
        val layout = deck.layout.value
        deck.layout.value = null
        assertNull(countdowns.ends.first())
        timers.choose("ab", tea, ChosenTime(seconds = 10, insteadOf = 60))
        deck.layout.value = layout?.copy(desktop = "cd")
        assertNull(countdowns.ends.first())
        assertEquals(deck.layout.value, countdowns.layout.first())
    }

    @Test
    fun `times are forgotten once the computer says something else, but not by another one`() = runTest {
        val layout = checkNotNull(deck.layout.value)
        val time = ChosenTime(seconds = 10, insteadOf = 30)
        deck.layout.value = layout.copy(desktop = "cd")
        timers.choose("ab", tea, time)
        backgroundScope.launch { countdowns.forgetLapsedTimes() }
        runCurrent()
        assertEquals(mapOf(tea to time), timers.times.value)
        deck.layout.value = layout
        runCurrent()
        assertEquals(emptyMap<ComponentId, ChosenTime>(), timers.times.value)
    }
}
