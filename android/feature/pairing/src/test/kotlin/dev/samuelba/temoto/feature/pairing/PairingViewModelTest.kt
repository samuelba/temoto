package dev.samuelba.temoto.feature.pairing

import dev.samuelba.temoto.core.model.FoundDesktop
import dev.samuelba.temoto.core.model.PairingFailure
import dev.samuelba.temoto.core.model.PairingStep
import dev.samuelba.temoto.core.testing.FakePairingRepository
import dev.samuelba.temoto.core.testing.MainDispatcherRule
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.runTest
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class PairingViewModelTest {

    @get:Rule
    val main = MainDispatcherRule()

    private val pairing = FakePairingRepository()
    private val model by lazy { PairingViewModel(pairing) }
    private val screen = CoroutineScope(UnconfinedTestDispatcher())
    private val state get() = model.state.value

    @Before
    fun watch() {
        screen.launch { model.state.collect {} }
    }

    @After
    fun leave() = screen.cancel()

    @Test
    fun `desktops are shown as they are found`() {
        assertTrue(state.found.isEmpty())
        pairing.found.value = listOf(FoundDesktop.OnUsb)
        assertEquals(listOf(FoundDesktop.OnUsb), state.found)
    }

    @Test
    fun `a code is used once`() = runTest {
        model.onEvent(PairingEvent.ScanOpened)
        repeat(3) { model.onEvent(PairingEvent.CodeSeen("temoto://pair")) }
        assertEquals(listOf<Any>("temoto://pair"), pairing.asked)
        assertFalse(state.isScanning)
        pairing.steps.emit(PairingStep.Paired("Workshop"))
        assertEquals(PairingStep.Paired("Workshop"), state.step)
    }

    @Test
    fun `other codes are only mentioned`() {
        model.onEvent(PairingEvent.ScanOpened)
        model.onEvent(PairingEvent.CodeSeen("https://example.com"))
        assertTrue(state.isScanning && state.seesOtherCode)
        assertTrue(pairing.asked.isEmpty())
    }

    @Test
    fun `digits have to be confirmed here`() = runTest {
        model.onEvent(PairingEvent.Chosen(FoundDesktop.OnUsb))
        assertEquals(PairingStep.CompareDigits("123456"), state.step)
        assertFalse(pairing.isConfirmed)
        model.onEvent(PairingEvent.DigitsConfirmed)
        assertTrue(pairing.isConfirmed)
        pairing.steps.emit(PairingStep.WaitingForDesktop)
        assertEquals(PairingStep.WaitingForDesktop, state.step)
    }

    @Test
    fun `a confirmation does not count for the next attempt`() {
        model.onEvent(PairingEvent.DigitsConfirmed)
        model.onEvent(PairingEvent.Chosen(FoundDesktop.OnUsb))
        assertFalse(pairing.isConfirmed)
    }

    @Test
    fun `cancelling ends the attempt`() = runTest {
        model.onEvent(PairingEvent.Chosen(FoundDesktop.OnUsb))
        model.onEvent(PairingEvent.Cancelled)
        assertNull(state.step)
        model.onEvent(PairingEvent.DigitsConfirmed)
        assertFalse(pairing.isConfirmed)
    }

    @Test
    fun `one can try again after a failure`() = runTest {
        model.onEvent(PairingEvent.ScanOpened)
        model.onEvent(PairingEvent.CodeSeen("temoto://pair"))
        pairing.steps.emit(PairingStep.Failed(PairingFailure.Unreachable))
        assertEquals(PairingStep.Failed(PairingFailure.Unreachable), state.step)
        model.onEvent(PairingEvent.Cancelled)
        assertNull(state.step)
    }
}
