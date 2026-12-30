package dev.samuelba.temoto.core.link

import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class PointerWatchTest {

    private class TestRadio : Radio {
        var isAwake = false

        override fun stayAwake(isNeeded: Boolean) {
            isAwake = isNeeded
        }
    }

    private val radio = TestRadio()
    private var said = 0
    private val watch = PointerWatch(radio) { said++ }
    private val isOnNetwork = MutableStateFlow(true)

    @Test
    fun `the radio stays awake until the touchpad rests for a while`() = runTest {
        backgroundScope.launch { watch.run(isOnNetwork) }
        runCurrent()
        assertFalse(radio.isAwake)
        repeat(3) {
            watch.touched()
            advanceTimeBy(50_000)
            assertTrue(radio.isAwake)
        }
        advanceTimeBy(11_000)
        assertFalse(radio.isAwake)
    }

    @Test
    fun `the link stays busy for a while after the finger rests, so that it starts again at once`() = runTest {
        backgroundScope.launch { watch.run(isOnNetwork) }
        runCurrent()
        repeat(50) {
            watch.touched()
            advanceTimeBy(12)
        }
        assertEquals("the movement keeps it busy already", 0, said)
        advanceTimeBy(1_000)
        assertTrue("said $said times in a second", said in 15..25)
        advanceTimeBy(60_000)
        val all = said
        assertTrue("said $all times", all in 150..250)
        advanceTimeBy(60_000)
        assertEquals(all, said)
    }

    @Test
    fun `nothing is said over the cable`() = runTest {
        isOnNetwork.value = false
        backgroundScope.launch { watch.run(isOnNetwork) }
        runCurrent()
        watch.touched()
        advanceTimeBy(5_000)
        assertEquals(0, said)
    }

    @Test
    fun `the radio may sleep over the cable and once nobody looks`() = runTest {
        val watching = launch { watch.run(isOnNetwork) }
        runCurrent()
        watch.touched()
        runCurrent()
        assertTrue(radio.isAwake)
        isOnNetwork.value = false
        runCurrent()
        assertFalse(radio.isAwake)
        watch.touched()
        runCurrent()
        assertFalse(radio.isAwake)
        isOnNetwork.value = true
        runCurrent()
        watch.touched()
        runCurrent()
        assertTrue(radio.isAwake)
        watching.cancel()
        runCurrent()
        assertFalse(radio.isAwake)
    }
}
