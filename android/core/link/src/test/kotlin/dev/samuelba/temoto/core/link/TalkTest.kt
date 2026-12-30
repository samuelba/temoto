package dev.samuelba.temoto.core.link

import dev.samuelba.temoto.core.link.wire.FromPhone
import dev.samuelba.temoto.core.link.wire.WireGesture
import dev.samuelba.temoto.core.link.wire.WirePointerButton
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class TalkTest {

    @Test
    fun `movement that waits leaves room for the button that goes up`() {
        val outbox = Outbox()
        val move = FromPhone.Touched(1, WireGesture.Move(1f, 0f))
        assertTrue((1..10).all { outbox.add(move) })
        assertTrue((1..100).any { !outbox.add(move) })
        assertFalse(outbox.add(FromPhone.Touched(1, WireGesture.Scroll(1f, 0f))))
        assertTrue(outbox.add(FromPhone.Touched(1, WireGesture.Press(WirePointerButton.LEFT))))
        assertTrue(outbox.add(FromPhone.Touched(1, WireGesture.Release)))
    }

    @Test
    fun `what only keeps the link busy never waits behind anything, nor twice`() {
        val outbox = Outbox()
        assertTrue(outbox.addIfNothingWaits(FromPhone.Alive))
        assertFalse(outbox.addIfNothingWaits(FromPhone.Alive))
        assertEquals(FromPhone.Alive, outbox.next(withinSeconds = 1))
        assertTrue(outbox.add(FromPhone.Touched(1, WireGesture.Release)))
        assertFalse(outbox.addIfNothingWaits(FromPhone.Alive))
    }
}
