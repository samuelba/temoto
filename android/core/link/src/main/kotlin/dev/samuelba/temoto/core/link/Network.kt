package dev.samuelba.temoto.core.link

import dev.samuelba.temoto.core.model.Address
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import java.io.IOException
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.Socket
import kotlin.time.Duration

private const val CONNECT_MILLIS = 4_000

internal suspend fun connect(address: Address): StreamSocket {
    val socket = Socket()
    return blocking(stop = { runCatching(socket::close) }) {
        try {
            socket.connect(InetSocketAddress(InetAddress.getByName(address.host), address.port), CONNECT_MILLIS)
            socket.tcpNoDelay = true
            StreamSocket(socket.getInputStream(), socket.getOutputStream(), onClose = socket::close)
        } catch (e: Exception) {
            socket.close()
            throw e
        }
    }
}

/** Tries all [addresses] side by side as they come, and returns the first that works. */
@OptIn(ExperimentalCoroutinesApi::class)
internal suspend fun <T : AutoCloseable> race(
    addresses: Flow<Address>,
    within: Duration,
    attempt: suspend (Address) -> T,
): T? = coroutineScope {
    val first = CompletableDeferred<T>()
    val attempts = launch {
        val tried = mutableSetOf<Address>()
        addresses.collect { address ->
            if (!tried.add(address)) return@collect
            launch {
                val made = try {
                    attempt(address)
                } catch (e: CancellationException) {
                    throw e
                } catch (_: Exception) {
                    return@launch
                }
                if (!first.complete(made)) made.close()
            }
        }
    }
    try {
        withTimeoutOrNull(within) { first.join() }
        ensureActive()
        if (first.completeExceptionally(IOException("too late"))) null else first.getCompleted()
    } catch (e: CancellationException) {
        if (!first.completeExceptionally(e)) first.getCompleted().close()
        throw e
    } finally {
        attempts.cancel()
    }
}
