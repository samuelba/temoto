package dev.samuelba.temoto.core.link

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.io.DataInputStream
import java.net.InetAddress
import java.net.Socket
import javax.net.ssl.KeyManagerFactory
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLException
import javax.net.ssl.SSLServerSocket
import kotlin.concurrent.thread
import kotlin.random.Random

@RunWith(AndroidJUnit4::class)
class TlsTest {

    private fun wrapped(host: String, port: Int): StreamSocket {
        val plain = Socket(host, port)
        return StreamSocket(plain.getInputStream(), plain.getOutputStream(), plain::close)
    }

    private fun echo(socket: Socket, size: Int) {
        val sent = Random.nextBytes(size)
        val heard = ByteArray(size)
        val writer = thread { runCatching { socket.getOutputStream().write(sent) } }
        DataInputStream(socket.getInputStream()).readFully(heard)
        writer.join()
        assertArrayEquals(sent, heard)
    }

    private fun withServer(block: (Int) -> Unit) {
        val keys = KeyManagerFactory.getInstance(KeyManagerFactory.getDefaultAlgorithm())
            .apply { init(PhoneIdentity.load(), null) }
        val context = SSLContext.getInstance("TLSv1.3").apply { init(keys.keyManagers, null, null) }
        val server = context.serverSocketFactory
            .createServerSocket(0, 1, InetAddress.getByName(LOOPBACK)) as SSLServerSocket
        val serving = thread {
            runCatching {
                server.accept().use { it.getInputStream().copyTo(it.getOutputStream()) }
            }
        }
        server.use { block(it.localPort) }
        serving.join(5_000)
    }

    @Test
    fun tlsRunsOverPlainStreams() = withServer { port ->
        startTls(wrapped(LOOPBACK, port), PhoneIdentity.load(), PhoneIdentity.fingerprint()).use {
            assertEquals("TLSv1.3", it.session.protocol)
            listOf(1, 512, 16_384, 100_000).forEach { size -> echo(it, size) }
        }
    }

    @Test
    fun anotherDesktopIsRefused() = withServer { port ->
        assertThrows(SSLException::class.java) {
            startTls(wrapped(LOOPBACK, port), PhoneIdentity.load(), "0".repeat(64))
        }
    }

    /** Runs only with `-e desktop HOST:PORT`, against the `tcp_echo` example of temoto-link. */
    @Test
    fun theRustDesktopUnderstandsUs() {
        val address = InstrumentationRegistry.getArguments().getString("desktop")
        assumeTrue("no desktop given", address != null)
        val (host, port) = checkNotNull(address).split(':')
        startTls(wrapped(host, port.toInt()), PhoneIdentity.load(), desktop = null).use {
            listOf(1, 512, 16_384, 1_000_000).forEach { size -> echo(it, size) }
        }
    }

    private companion object {
        const val LOOPBACK = "127.0.0.1"
    }
}
