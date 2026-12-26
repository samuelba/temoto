package dev.samuelba.temoto.core.link

import dev.samuelba.temoto.core.link.wire.Frame
import dev.samuelba.temoto.core.link.wire.FrameReader
import dev.samuelba.temoto.core.link.wire.FromDesktop
import dev.samuelba.temoto.core.link.wire.FromPhone
import dev.samuelba.temoto.core.link.wire.WireJson
import dev.samuelba.temoto.core.link.wire.WireRefusal
import dev.samuelba.temoto.core.link.wire.writeMessage
import java.io.IOException
import java.security.SecureRandom
import java.security.cert.X509Certificate
import javax.net.ssl.SSLSocket
import kotlin.concurrent.thread

internal class RefusedException(val reason: WireRefusal) : IOException("the desktop refused: $reason")

/** Messages over TLS, encrypted by [socket] and carried by [carrier]. One thread may read while another writes. */
internal class DesktopWire(private val socket: SSLSocket, private val carrier: StreamSocket) : AutoCloseable {

    private val frames = FrameReader(socket.inputStream)

    val desktop: String = (socket.session.peerCertificates.first() as X509Certificate).fingerprint()

    @Synchronized
    fun say(message: FromPhone) =
        socket.outputStream.writeMessage(WireJson.encodeToString(FromPhone.serializer(), message).toByteArray())

    fun hear(): Frame = frames.read()

    /** The next message while no pictures are expected. */
    fun hearMessage(): FromDesktop = when (val frame = hear()) {
        is Frame.Message -> frame.decode()
        is Frame.Blob -> throw IOException("a picture came at the wrong time")
    }

    /** How long nothing at all has come from the desktop. */
    val silence get() = carrier.silence

    /** Says goodbye if that works at once: over USB the desktop does not notice otherwise. Never blocks. */
    override fun close() {
        val goodbye = thread(name = "temoto-close", isDaemon = true) { runCatching { socket.close() } }
        thread(name = "temoto-close", isDaemon = true) {
            goodbye.join(GOODBYE_MILLIS)
            carrier.close()
        }
    }

    private companion object {
        const val GOODBYE_MILLIS = 300L
    }
}

internal fun Frame.Message.decode(): FromDesktop =
    WireJson.decodeFromString(FromDesktop.serializer(), json.decodeToString())

/** Greets the desktop and pairs with it if need be. Everything blocks. */
internal class Handshake(private val wire: DesktopWire, private val phone: String) {

    /** Returns null when the desktop wants to pair first. */
    fun greet(hello: FromPhone.Hello): FromDesktop.Welcome? {
        wire.say(hello)
        return when (val answer = wire.hearMessage()) {
            FromDesktop.PairFirst -> null
            else -> answer.welcome()
        }
    }

    fun pairWithSecret(secret: String): FromDesktop.Welcome {
        wire.say(FromPhone.PairWithSecret(secret))
        return welcome()
    }

    /**
     * Returns the digits to show. The desktop may only be trusted once the user confirmed on the phone
     * that both screens show the same, and [welcome] returned.
     */
    fun pairWithCode(): String {
        val ours = ByteArray(32).also(SecureRandom()::nextBytes).toHex()
        wire.say(FromPhone.PairWithCode(Pairing.commitment(phone, wire.desktop, ours)))
        val theirs = when (val answer = wire.hearMessage()) {
            is FromDesktop.PairNonce -> answer.nonce
            else -> throw answer.unexpected()
        }
        if (!theirs.isHex(bytes = 32)) throw IOException("the desktop's nonce makes no sense")
        wire.say(FromPhone.PairReveal(ours))
        return Pairing.digits(phone, wire.desktop, ours, theirs)
    }

    fun welcome(): FromDesktop.Welcome = wire.hearMessage().welcome()

    private fun FromDesktop.welcome() = this as? FromDesktop.Welcome ?: throw unexpected()

    private fun FromDesktop.unexpected(): IOException =
        if (this is FromDesktop.Refused) RefusedException(reason) else IOException("unexpected answer: $this")
}
