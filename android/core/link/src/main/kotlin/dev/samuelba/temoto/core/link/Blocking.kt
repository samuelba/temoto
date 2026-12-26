package dev.samuelba.temoto.core.link

import kotlinx.coroutines.suspendCancellableCoroutine
import kotlin.coroutines.resumeWithException
import kotlin.concurrent.thread

/**
 * Runs [work], which waits on a stream, on a thread of its own. Streams do not notice that a coroutine
 * is cancelled, so then [stop] must close what is waited on. Nobody waits for the thread, because a
 * USB stream may take its time to notice even that. What [work] opened is closed if it comes too late.
 */
internal suspend fun <T> blocking(stop: () -> Unit, work: () -> T): T =
    suspendCancellableCoroutine { continuation ->
        val worker = thread(name = "temoto-link", isDaemon = true) {
            runCatching(work).fold(
                onSuccess = { made ->
                    continuation.resume(made) { _, unused, _ -> (unused as? AutoCloseable)?.close() }
                },
                onFailure = continuation::resumeWithException,
            )
        }
        continuation.invokeOnCancellation {
            stop()
            worker.interrupt()
        }
    }
