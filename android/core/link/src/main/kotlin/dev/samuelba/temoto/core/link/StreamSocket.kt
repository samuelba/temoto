package dev.samuelba.temoto.core.link

import java.io.InputStream
import java.io.OutputStream
import java.net.InetAddress
import java.net.Socket
import java.net.SocketAddress

/** Lets TLS, which Android only offers on sockets, run over any pair of streams. */
internal class StreamSocket(
    private val input: InputStream,
    private val output: OutputStream,
    private val onClose: () -> Unit,
) : Socket() {

    @Volatile
    private var closed = false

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
