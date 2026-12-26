package dev.samuelba.temoto.core.link

import java.io.FilterInputStream
import java.io.InputStream
import java.io.OutputStream
import java.net.InetAddress
import java.net.Socket
import java.net.SocketAddress
import kotlin.time.Duration
import kotlin.time.Duration.Companion.nanoseconds

/** Lets TLS, which Android only offers on sockets, run over any pair of streams, and notes when it last heard. */
internal class StreamSocket(
    input: InputStream,
    private val output: OutputStream,
    private val onClose: () -> Unit,
) : Socket() {

    private val input = object : FilterInputStream(input) {
        override fun read(): Int = super.read().also { heard() }
        override fun read(target: ByteArray, offset: Int, length: Int): Int =
            super.read(target, offset, length).also { heard() }
    }

    @Volatile
    private var closed = false

    @Volatile
    private var heardAt = System.nanoTime()

    val silence: Duration get() = (System.nanoTime() - heardAt).nanoseconds

    private fun heard() {
        heardAt = System.nanoTime()
    }

    override fun getInputStream(): InputStream = input
    override fun getOutputStream(): OutputStream = output

    override fun isConnected() = true
    override fun isBound() = true
    override fun isClosed() = closed
    override fun getInetAddress(): InetAddress = InetAddress.getLoopbackAddress()
    override fun getPort() = 0

    override fun connect(endpoint: SocketAddress?, timeout: Int) = Unit
    override fun setSoTimeout(timeout: Int) = Unit
    override fun getSoTimeout() = 0
    override fun setTcpNoDelay(on: Boolean) = Unit
    override fun getTcpNoDelay() = true

    @Synchronized
    override fun close() {
        if (closed) return
        closed = true
        onClose()
    }
}
