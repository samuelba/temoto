package dev.samuelba.temoto.feature.deck

import androidx.lifecycle.viewModelScope
import app.cash.turbine.test
import dev.samuelba.temoto.core.domain.Clock
import dev.samuelba.temoto.core.model.ComponentState
import dev.samuelba.temoto.core.model.Control
import dev.samuelba.temoto.core.model.Gesture
import dev.samuelba.temoto.core.model.GaugeView
import dev.samuelba.temoto.core.model.LinkStatus
import dev.samuelba.temoto.core.model.PageId
import dev.samuelba.temoto.core.model.Settings
import dev.samuelba.temoto.core.model.Way
import dev.samuelba.temoto.core.testing.FakeAlarm
import dev.samuelba.temoto.core.testing.FakeBatteryRepository
import dev.samuelba.temoto.core.testing.FakeDeckRepository
import dev.samuelba.temoto.core.testing.FakeSettingsRepository
import dev.samuelba.temoto.core.testing.FakeTimerRepository
import dev.samuelba.temoto.core.testing.MainDispatcherRule
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.currentTime
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class DeckViewModelTest {

    @get:Rule
    val main = MainDispatcherRule()

    private val command = placed(1, Control.Button(mustConfirm = true))
    private val app = placed(2, Control.Button(mustConfirm = false))
    private val countdown = placed(3, Control.Countdown(seconds = 10))
    private val graph = placed(4, Control.Gauge(GaugeView.GRAPH))
    private val deck = FakeDeckRepository(layout(command, app, countdown, graph))
    private val timers = FakeTimerRepository()
    private val alarm = FakeAlarm()

    private fun TestScope.viewModel() = DeckViewModel(
        deck, timers, alarm, Clock { currentTime }, FakeSettingsRepository(Settings()), FakeBatteryRepository(),
    )

    private fun test(check: suspend TestScope.(DeckViewModel) -> Unit) = runTest(main.dispatcher) {
        val viewModel = viewModel()
        try {
            check(viewModel)
        } finally {
            viewModel.viewModelScope.cancel()
        }
    }

    @Test
    fun `is connected only while someone looks`() = test { viewModel ->
        assertEquals(0, deck.connections.value)
        val looking = backgroundScope.launch { viewModel.state.collect { } }
        runCurrent()
        assertEquals(1, deck.connections.value)
        looking.cancel()
        advanceTimeBy(1_000)
        assertEquals("turning the phone takes a moment", 1, deck.connections.value)
        advanceTimeBy(1_500)
        assertEquals(0, deck.connections.value)
    }

    @Test
    fun `asks before it runs what must be confirmed`() = test { viewModel ->
        viewModel.onEvent(DeckEvent.Touched(app, Gesture.Tap))
        viewModel.onEvent(DeckEvent.Touched(command, Gesture.Tap))
        assertEquals(command, viewModel.state.value.confirming)
        assertEquals(listOf(app.id to Gesture.Tap), deck.touches)
        viewModel.onEvent(DeckEvent.Dismissed)
        viewModel.onEvent(DeckEvent.Confirmed)
        assertEquals("nothing is left to confirm", 1, deck.touches.size)
        viewModel.onEvent(DeckEvent.Touched(command, Gesture.Tap))
        viewModel.onEvent(DeckEvent.Confirmed)
        assertEquals(command.id to Gesture.Tap, deck.touches.last())
        assertNull(viewModel.state.value.confirming)
    }

    @Test
    fun `says when nobody heard a touch`() = test { viewModel ->
        deck.status.value = LinkStatus.Connecting
        viewModel.effects.test {
            viewModel.onEvent(DeckEvent.Touched(command, Gesture.Tap))
            assertEquals(DeckEffect.Unheard, awaitItem())
            assertNull(viewModel.state.value.confirming)
        }
    }

    @Test
    fun `a countdown rings at its end, until it is touched`() = test { viewModel ->
        viewModel.onEvent(DeckEvent.TimerToggled(countdown))
        advanceTimeBy(4_000)
        viewModel.onEvent(DeckEvent.TimerToggled(countdown))
        advanceTimeBy(60_000)
        assertFalse("it was paused", alarm.isRinging)
        viewModel.onEvent(DeckEvent.TimerToggled(countdown))
        advanceTimeBy(5_900)
        assertFalse(alarm.isRinging)
        advanceTimeBy(200)
        assertTrue(alarm.isRinging)
        viewModel.onEvent(DeckEvent.TimerToggled(countdown))
        runCurrent()
        assertFalse(alarm.isRinging)
        assertTrue(timers.runs.value.isEmpty())
    }

    @Test
    fun `an alarm that nobody hears stops by itself`() = test { viewModel ->
        viewModel.onEvent(DeckEvent.TimerToggled(countdown))
        advanceTimeBy(10_100)
        assertTrue(alarm.isRinging)
        advanceTimeBy(60_000)
        assertFalse(alarm.isRinging)
        viewModel.onEvent(DeckEvent.TimerReset(countdown))
        assertTrue(timers.runs.value.isEmpty())
    }

    @Test
    fun `the desktop knows when countdowns end`() = test { viewModel ->
        viewModel.onEvent(DeckEvent.TimerToggled(countdown))
        runCurrent()
        assertEquals(mapOf(countdown.id to 10_000L), deck.countdowns)
        advanceTimeBy(4_000)
        viewModel.onEvent(DeckEvent.TimerToggled(countdown))
        runCurrent()
        assertTrue("it is paused", deck.countdowns.isEmpty())
        viewModel.onEvent(DeckEvent.TimerToggled(countdown))
        advanceTimeBy(20_000)
        assertEquals("it ended and nobody touched it", setOf(countdown.id), deck.countdowns.keys)
        viewModel.onEvent(DeckEvent.TimerToggled(countdown))
        runCurrent()
        assertTrue(deck.countdowns.isEmpty())
    }

    @Test
    fun `nothing is said about countdowns before the layout is known`() = test { viewModel ->
        viewModel.onEvent(DeckEvent.TimerToggled(countdown))
        runCurrent()
        val said = deck.countdowns
        deck.layout.value = null
        runCurrent()
        assertEquals(said, deck.countdowns)
    }

    @Test
    fun `graphs go on when nothing changes, but not while the desktop is gone`() = test { viewModel ->
        deck.states.value = mapOf(graph.id to ComponentState.Gauge(0.5f, "50 %", second = 0.1f))
        viewModel.onEvent(DeckEvent.PageShown(PageId(1)))
        assertEquals(listOf(PageId(1)), deck.shown)
        val looking = backgroundScope.launch { viewModel.state.collect { } }
        advanceTimeBy(6_100)
        assertEquals(List(3) { GraphPoint(0.5f, 0.1f) }, viewModel.state.value.history[graph.id])
        deck.status.value = LinkStatus.Connecting
        advanceTimeBy(6_000)
        assertEquals(3, viewModel.state.value.history[graph.id]?.size)
        deck.status.value = LinkStatus.Connected(Way.USB)
        advanceTimeBy(400_000)
        assertEquals(60, viewModel.state.value.history[graph.id]?.size)
        looking.cancel()
    }
}
