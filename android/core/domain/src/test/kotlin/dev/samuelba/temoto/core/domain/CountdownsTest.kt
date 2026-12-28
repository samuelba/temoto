package dev.samuelba.temoto.core.domain

import dev.samuelba.temoto.core.model.Area
import dev.samuelba.temoto.core.model.ChosenTime
import dev.samuelba.temoto.core.model.ComponentId
import dev.samuelba.temoto.core.model.Control
import dev.samuelba.temoto.core.model.CountdownEnd
import dev.samuelba.temoto.core.model.Face
import dev.samuelba.temoto.core.model.Layout
import dev.samuelba.temoto.core.model.Orientation
import dev.samuelba.temoto.core.model.Page
import dev.samuelba.temoto.core.model.PageId
import dev.samuelba.temoto.core.model.PairedDesktop
import dev.samuelba.temoto.core.model.Placed
import dev.samuelba.temoto.core.model.Run
import dev.samuelba.temoto.core.testing.FakeDeckRepository
import dev.samuelba.temoto.core.testing.FakeDesktopRepository
import dev.samuelba.temoto.core.testing.FakeTimerRepository
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class CountdownsTest {

    private val tea = ComponentId(1)
    private val stopwatch = ComponentId(2)
    private val paused = ComponentId(3)
    private val timers = FakeTimerRepository(
        mapOf(tea to Run(startedAt = 5_000, collected = 1_000), stopwatch to Run(5_000), paused to Run(null, 1_000)),
    )
    private val desktops = FakeDesktopRepository(PairedDesktop("ab", "Workshop", emptyList()))
    private val deck = FakeDeckRepository(
        Layout(
            4, 6, Orientation.PORTRAIT, isLight = false, accent = null,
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
        ),
    )
    private val countdowns = Countdowns(deck, timers, desktops)

    private fun placed(id: ComponentId, control: Control, label: String? = null) =
        Placed(id, Area(0, 0, 1, 1), control, Face(label))

    @Test
    fun `only countdowns that run have an end`() = runTest {
        assertEquals(mapOf(tea to CountdownEnd(64_000, 60, "Tea")), countdowns.ends.first())
        timers.choose(tea, ChosenTime(seconds = 10, insteadOf = 60))
        assertEquals(mapOf(tea to CountdownEnd(14_000, 10, "Tea")), countdowns.ends.first())
    }

    @Test
    fun `without a deck nothing is known, and without a computer nothing ends`() = runTest {
        deck.layout.value = null
        assertNull(countdowns.ends.first())
        desktops.save(null)
        assertEquals(emptyMap<ComponentId, CountdownEnd>(), countdowns.ends.first())
    }
}
