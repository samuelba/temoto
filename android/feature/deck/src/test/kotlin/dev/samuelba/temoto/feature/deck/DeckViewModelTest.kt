package dev.samuelba.temoto.feature.deck

import androidx.lifecycle.viewModelScope
import app.cash.turbine.test
import dev.samuelba.temoto.core.domain.Bell
import dev.samuelba.temoto.core.domain.Clock
import dev.samuelba.temoto.core.domain.Countdowns
import dev.samuelba.temoto.core.model.ComponentState
import dev.samuelba.temoto.core.model.Control
import dev.samuelba.temoto.core.model.CountdownEnd
import dev.samuelba.temoto.core.model.CountdownEnds
import dev.samuelba.temoto.core.model.Gesture
import dev.samuelba.temoto.core.model.GaugeView
import dev.samuelba.temoto.core.model.LinkStatus
import dev.samuelba.temoto.core.model.PageId
import dev.samuelba.temoto.core.model.PairedDesktop
import dev.samuelba.temoto.core.model.PointerButton
import dev.samuelba.temoto.core.model.Settings
import dev.samuelba.temoto.core.model.VolumeControl
import dev.samuelba.temoto.core.model.Way
import dev.samuelba.temoto.core.testing.FakeAlarm
import dev.samuelba.temoto.core.testing.FakeBatteryRepository
import dev.samuelba.temoto.core.testing.FakeBell
import dev.samuelba.temoto.core.testing.FakeDeckRepository
import dev.samuelba.temoto.core.testing.FakeDesktopRepository
import dev.samuelba.temoto.core.testing.FakePresence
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
    private val timers = FakeTimerRepository("ab")
    private val alarm = FakeAlarm()
    private val bell = FakeBell()
    private val presence = FakePresence()
    private val desktops = FakeDesktopRepository(PairedDesktop("ab", "Workshop", emptyList()))
    private val settings = FakeSettingsRepository(Settings())

    private fun TestScope.viewModel() = DeckViewModel(
        deck, timers, alarm, Clock { currentTime }, Countdowns(deck, timers), bell, presence, settings,
        desktops, FakeBatteryRepository(),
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
    fun `a long press is not asked about`() = test { viewModel ->
        viewModel.onEvent(DeckEvent.Touched(command, Gesture.Hold))
        assertNull(viewModel.state.value.confirming)
        assertEquals(listOf(command.id to Gesture.Hold), deck.touches)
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
    fun `asks nothing of a locked computer that it would refuse`() = test { viewModel ->
        val volume = placed(5, Control.Volume(VolumeControl.MUTE))
        deck.isLocked.value = true
        viewModel.effects.test {
            for (refused in listOf(app, command, placed(6, Control.Microphone))) {
                viewModel.onEvent(DeckEvent.Touched(refused, Gesture.Tap))
                assertEquals(DeckEffect.Unheard, awaitItem())
            }
            assertNull(viewModel.state.value.confirming)
            viewModel.onEvent(DeckEvent.Touched(volume, Gesture.Tap))
            assertEquals(listOf(volume.id to Gesture.Tap), deck.touches)
            deck.isLocked.value = false
            viewModel.onEvent(DeckEvent.Touched(app, Gesture.Tap))
            assertEquals(app.id to Gesture.Tap, deck.touches.last())
        }
    }

    @Test
    fun `movement that nobody heard is not worth a word`() = test { viewModel ->
        val touchpad = placed(7, Control.Touchpad(hasButtons = false, hasPages = true))
        viewModel.onEvent(DeckEvent.Touched(touchpad, Gesture.Move(1f, 2f)))
        assertEquals(listOf(touchpad.id to Gesture.Move(1f, 2f)), deck.touches)
        deck.isLocked.value = true
        viewModel.effects.test {
            for (quiet in listOf(Gesture.Move(1f, 2f), Gesture.Scroll(1f, 2f), Gesture.Release)) {
                viewModel.onEvent(DeckEvent.Touched(touchpad, quiet))
            }
            expectNoEvents()
            viewModel.onEvent(DeckEvent.Touched(touchpad, Gesture.Click(PointerButton.LEFT)))
            assertEquals(DeckEffect.Unheard, awaitItem())
        }
        assertEquals("nothing moves while it is locked", 1, deck.touches.size)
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
        assertTrue(viewModel.state.value.isRinging)
        advanceTimeBy(60_000)
        assertFalse(alarm.isRinging)
        assertFalse(viewModel.state.value.isRinging)
        viewModel.onEvent(DeckEvent.TimerReset(countdown))
        assertTrue(timers.runs.value.isEmpty())
    }

    @Test
    fun `the bell rings while the app is not in front`() = test { viewModel ->
        viewModel.onEvent(DeckEvent.TimerToggled(countdown))
        runCurrent()
        val ends = mapOf(countdown.id to CountdownEnd(10_000, seconds = 10))
        assertEquals(CountdownEnds("ab", ends), bell.planned)
        presence.isInFront.value = false
        bell.hushed.clear()
        advanceTimeBy(15_000)
        assertFalse("the bell does", alarm.isRinging)
        presence.isInFront.value = true
        runCurrent()
        assertTrue("somebody came to look", alarm.isRinging)
        assertEquals(listOf("ab"), bell.hushed)
        viewModel.onEvent(DeckEvent.TimerToggled(countdown))
        runCurrent()
        assertEquals(CountdownEnds("ab", emptyMap()), bell.planned)
    }

    @Test
    fun `asks once whether countdowns may ring`() = test { viewModel ->
        viewModel.onEvent(DeckEvent.TimerToggled(countdown))
        runCurrent()
        assertFalse("they may already", viewModel.state.value.isAskingToRing)
        bell.readiness = Bell.Readiness.LATE
        viewModel.onEvent(DeckEvent.TimerToggled(countdown))
        runCurrent()
        assertTrue(viewModel.state.value.isAskingToRing)
        viewModel.onEvent(DeckEvent.AskedToRing)
        runCurrent()
        viewModel.onEvent(DeckEvent.TimerToggled(countdown))
        runCurrent()
        assertFalse(viewModel.state.value.isAskingToRing)
        assertTrue(settings.settings.value.wasAskedToRing)
    }

    @Test
    fun `the desktop knows when countdowns end`() = test { viewModel ->
        viewModel.onEvent(DeckEvent.TimerToggled(countdown))
        runCurrent()
        assertEquals(mapOf(countdown.id to CountdownEnd(10_000, seconds = 10)), deck.countdowns)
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

    private val DeckViewModel.countdown get() = state.value.layout?.pages?.first()?.components?.get(2)?.control

    @Test
    fun `a countdown runs for the time that was chosen on the phone`() = test { viewModel ->
        viewModel.onEvent(DeckEvent.TimeAsked(countdown))
        assertEquals(countdown, viewModel.state.value.timed)
        viewModel.onEvent(DeckEvent.TimeChosen(20))
        runCurrent()
        assertNull(viewModel.state.value.timing)
        assertEquals(Control.Countdown(20, usual = 10), viewModel.countdown)
        viewModel.onEvent(DeckEvent.TimerToggled(countdown.copy(control = checkNotNull(viewModel.countdown))))
        advanceTimeBy(19_900)
        assertEquals(mapOf(countdown.id to CountdownEnd(20_000, seconds = 20)), deck.countdowns)
        assertFalse(alarm.isRinging)
        advanceTimeBy(200)
        assertTrue(alarm.isRinging)
    }

    @Test
    fun `the time of the desktop counts again when either side says so`() = test { viewModel ->
        fun choose(seconds: Long) {
            viewModel.onEvent(DeckEvent.TimeAsked(countdown))
            viewModel.onEvent(DeckEvent.TimeChosen(seconds))
            runCurrent()
        }
        choose(20)
        choose(10)
        assertEquals(countdown.control, viewModel.countdown)
        assertTrue(timers.times.value.isEmpty())
        choose(20)
        deck.layout.value = layout(command, app, placed(3, Control.Countdown(seconds = 30)))
        runCurrent()
        assertEquals(Control.Countdown(30), viewModel.countdown)
        deck.layout.value = layout(command, app, countdown)
        runCurrent()
        assertEquals("not the one from before", countdown.control, viewModel.countdown)
    }

    @Test
    fun `the time is chosen instead of what the desktop says by then`() = test { viewModel ->
        viewModel.onEvent(DeckEvent.TimeAsked(countdown))
        deck.layout.value = layout(command, app, placed(3, Control.Countdown(seconds = 30)))
        runCurrent()
        viewModel.onEvent(DeckEvent.TimeChosen(20))
        runCurrent()
        assertEquals(Control.Countdown(20, usual = 30), viewModel.countdown)
        viewModel.onEvent(DeckEvent.TimeAsked(countdown))
        deck.layout.value = layout(command, app)
        runCurrent()
        assertNull("it is gone", viewModel.state.value.timed)
    }

    @Test
    fun `no time is chosen without asking`() = test { viewModel ->
        viewModel.onEvent(DeckEvent.TimeChosen(20))
        viewModel.onEvent(DeckEvent.TimeAsked(countdown))
        viewModel.onEvent(DeckEvent.Dismissed)
        viewModel.onEvent(DeckEvent.TimeChosen(20))
        runCurrent()
        assertTrue(timers.times.value.isEmpty())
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
        deck.states.value = mapOf(graph.id to ComponentState.Gauge(0.5f, "50 %", second = 0.1f, full = 8f))
        viewModel.onEvent(DeckEvent.PageShown(PageId(1)))
        assertEquals(listOf(PageId(1)), deck.shown)
        val looking = backgroundScope.launch { viewModel.state.collect { } }
        advanceTimeBy(6_100)
        assertEquals(List(3) { GraphPoint(0.5f, 0.1f, 8f) }, viewModel.state.value.history[graph.id])
        deck.status.value = LinkStatus.Connecting
        advanceTimeBy(6_000)
        assertEquals(3, viewModel.state.value.history[graph.id]?.size)
        deck.status.value = LinkStatus.Connected(Way.USB)
        advanceTimeBy(400_000)
        assertEquals(60, viewModel.state.value.history[graph.id]?.size)
        looking.cancel()
    }

    @Test
    fun `nothing of one computer stays when another is shown`() = test { viewModel ->
        desktops.desktops.value += PairedDesktop("cd", "Attic", emptyList())
        deck.states.value = mapOf(graph.id to ComponentState.Gauge(0.5f, "50 %"))
        viewModel.onEvent(DeckEvent.PageShown(PageId(1)))
        val looking = backgroundScope.launch { viewModel.state.collect { } }
        advanceTimeBy(4_100)
        viewModel.onEvent(DeckEvent.Touched(command, Gesture.Tap))
        assertEquals(command, viewModel.state.value.confirming)
        viewModel.onEvent(DeckEvent.DesktopsAsked)
        assertTrue(viewModel.state.value.isChoosingDesktop)
        viewModel.onEvent(DeckEvent.DesktopChosen("cd"))
        runCurrent()
        val now = viewModel.state.value
        assertEquals("cd", now.desktop)
        assertFalse(now.isChoosingDesktop)
        assertNull(now.confirming)
        assertTrue(now.history.isEmpty())
        looking.cancel()
    }
}
