package dev.samuelba.temoto.core.link

import dev.samuelba.temoto.core.link.wire.FromDesktop
import dev.samuelba.temoto.core.link.wire.FromPhone
import dev.samuelba.temoto.core.link.wire.WireRefusal
import dev.samuelba.temoto.core.model.Address
import dev.samuelba.temoto.core.model.PairedDesktop
import dev.samuelba.temoto.core.model.Way
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.TimeoutCancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.asFlow
import kotlinx.coroutines.flow.emitAll
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.transform
import kotlinx.coroutines.withTimeout
import java.io.IOException
import java.security.KeyStore
import javax.inject.Inject
import kotlin.time.Duration.Companion.milliseconds
import kotlin.time.Duration.Companion.seconds

/** Who this phone says it is. */
internal interface PhoneCard {
    /** Blocks. */
    fun identity(): KeyStore

    /** Blocks. */
    fun fingerprint(): String
    fun hello(): FromPhone.Hello

    /** Becomes somebody that no desktop knows. Blocks. */
    fun forget()
}

/** A desktop that let this phone in. */
internal class Connection(val wire: DesktopWire, val way: Way, val welcome: FromDesktop.Welcome, val address: Address?)

/** Finds the ways to a desktop: the cable if there is one, or else the network. */
internal class Connector @Inject constructor(
    private val usb: Cable,
    private val discovery: Discovery,
    private val card: PhoneCard,
) {

    /** Starts TLS with the desktop of this fingerprint, or with any. */
    suspend fun secure(socket: StreamSocket, fingerprint: String?): DesktopWire = try {
        withTimeout(TLS_WITHIN) {
            blocking(stop = socket::close) { DesktopWire(startTls(socket, card.identity(), fingerprint), socket) }
        }
    } catch (e: TimeoutCancellationException) {
        socket.close()
        throw IOException("the desktop did not answer", e)
    } catch (e: Exception) {
        socket.close()
        throw e
    }

    /** Connects to the paired desktop. Throws when it cannot be reached, or when it refuses. */
    suspend fun open(desktop: PairedDesktop): Connection = overUsb(desktop) ?: overNetwork(desktop)

    fun isUsbPlugged(): Boolean = usb.isPlugged()

    /** Waits until the paired desktop can be used over the cable. */
    suspend fun awaitUsb(desktop: PairedDesktop): Connection {
        while (true) {
            delay(LOOK_FOR_USB)
            if (!usb.isPlugged()) continue
            try {
                overUsb(desktop)?.let { return it }
            } catch (_: RefusedException) {
                // The connection in use goes on.
            }
            delay(USB_AGAIN)
        }
    }

    private suspend fun overUsb(desktop: PairedDesktop): Connection? = try {
        usb.open()?.let { greet(secure(it, desktop.fingerprint), Way.USB, address = null) }
    } catch (e: CancellationException) {
        throw e
    } catch (e: RefusedException) {
        throw e
    } catch (_: Exception) {
        // The cable may lead to another desktop, or Temoto may have stopped there.
        null
    }

    private suspend fun overNetwork(desktop: PairedDesktop): Connection {
        val (wire, address) = race(addresses(desktop), REACHED_WITHIN) { address ->
            Reached(secure(connect(address), desktop.fingerprint), address)
        } ?: throw IOException("the desktop is not on this network")
        return greet(wire, Way.NETWORK, address)
    }

    /** Where it was before, and where it announces itself now. */
    private fun addresses(desktop: PairedDesktop): Flow<Address> = flow {
        emitAll(desktop.addresses.asFlow())
        emitAll(
            discovery.desktops().transform { all ->
                all.filter { desktop.fingerprint.startsWith(it.id) }.flatMap { it.addresses }.forEach { emit(it) }
            },
        )
    }

    private suspend fun greet(wire: DesktopWire, way: Way, address: Address?): Connection {
        val welcome = answer(wire) { Handshake(wire, card.fingerprint()).greet(card.hello()) }
        if (welcome == null) {
            wire.close()
            throw RefusedException(WireRefusal.NOT_PAIRED)
        }
        return Connection(wire, way, welcome, address)
    }

    /** Runs one step of the handshake, and closes [wire] when it fails. */
    suspend fun <T> answer(wire: DesktopWire, step: () -> T): T = try {
        withTimeout(ANSWER_WITHIN) { blocking(wire::close, step) }
    } catch (e: TimeoutCancellationException) {
        wire.close()
        throw IOException("the desktop did not answer", e)
    } catch (e: Exception) {
        wire.close()
        throw e
    }

    private data class Reached(val wire: DesktopWire, val address: Address) : AutoCloseable by wire

    private companion object {
        val TLS_WITHIN = 5.seconds
        val ANSWER_WITHIN = 5.seconds
        val REACHED_WITHIN = 8.seconds
        val LOOK_FOR_USB = 1_000.milliseconds
        val USB_AGAIN = 10.seconds
    }
}
