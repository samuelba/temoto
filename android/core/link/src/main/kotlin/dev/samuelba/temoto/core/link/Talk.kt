package dev.samuelba.temoto.core.link

import dev.samuelba.temoto.core.link.wire.Frame
import dev.samuelba.temoto.core.link.wire.FromPhone
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import java.io.IOException
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import kotlin.time.Duration
import kotlin.time.Duration.Companion.seconds

/** What is said with a desktop that let this phone in. */
internal class Talk(private val wire: DesktopWire) {

    private val outbox = LinkedBlockingQueue<FromPhone>(WAITING)

    /** Returns false when too much is waiting already. */
    fun say(message: FromPhone): Boolean = outbox.offer(message)

    /** Hears the desktop until the connection ends, which is always an exception. */
    suspend fun run(patience: Duration = PATIENCE, onFrame: (Frame) -> Unit): Nothing = coroutineScope {
        launch { blocking(wire::close) { while (true) onFrame(wire.hear()) } }
        launch {
            blocking(wire::close) {
                while (true) wire.say(outbox.poll(ALIVE_EVERY_SECONDS, TimeUnit.SECONDS) ?: FromPhone.Alive)
            }
        }
        while (wire.silence < patience) delay(patience / 15)
        throw IOException("the desktop fell silent")
    }

    private companion object {
        const val WAITING = 64
        const val ALIVE_EVERY_SECONDS = 5L
        val PATIENCE = 15.seconds
    }
}
