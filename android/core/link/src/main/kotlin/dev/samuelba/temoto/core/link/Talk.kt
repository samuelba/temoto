package dev.samuelba.temoto.core.link

import dev.samuelba.temoto.core.link.wire.Frame
import dev.samuelba.temoto.core.link.wire.FromPhone
import dev.samuelba.temoto.core.link.wire.WireGesture
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import java.io.IOException
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import kotlin.time.Duration
import kotlin.time.Duration.Companion.seconds

/** What waits to be said. */
internal class Outbox {
    private val waiting = LinkedBlockingQueue<FromPhone>(MOST)

    /** Returns false when too much is waiting already, which for the movement of a pointer is much less. */
    fun add(message: FromPhone): Boolean =
        !(message.isMovement() && waiting.size >= MOST_MOVEMENT) && waiting.offer(message)

    /** For what is only said to keep the link busy, which must never be in the way. */
    fun addIfNothingWaits(message: FromPhone): Boolean = waiting.isEmpty() && waiting.offer(message)

    fun next(withinSeconds: Long): FromPhone? = waiting.poll(withinSeconds, TimeUnit.SECONDS)

    private fun FromPhone.isMovement() =
        this is FromPhone.Touched && (gesture is WireGesture.Move || gesture is WireGesture.Scroll)

    private companion object {
        const val MOST = 64
        const val MOST_MOVEMENT = 16
    }
}

/** What is said with a desktop that let this phone in. */
internal class Talk(private val wire: DesktopWire) {

    private val outbox = Outbox()

    /** Returns false when too much is waiting already. */
    fun say(message: FromPhone): Boolean = outbox.add(message)

    /** Says something small, unless it says something anyway. */
    fun stayBusy() {
        outbox.addIfNothingWaits(FromPhone.Alive)
    }

    /** Hears the desktop until the connection ends, which is always an exception. */
    suspend fun run(patience: Duration = PATIENCE, onFrame: (Frame) -> Unit): Nothing = coroutineScope {
        launch { blocking(wire::close) { while (true) onFrame(wire.hear()) } }
        launch {
            blocking(wire::close) {
                while (true) wire.say(outbox.next(ALIVE_EVERY_SECONDS) ?: FromPhone.Alive)
            }
        }
        while (wire.silence < patience) delay(patience / 15)
        throw IOException("the desktop fell silent")
    }

    private companion object {
        const val ALIVE_EVERY_SECONDS = 5L
        val PATIENCE = 15.seconds
    }
}
