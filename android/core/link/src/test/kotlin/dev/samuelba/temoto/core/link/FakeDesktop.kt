package dev.samuelba.temoto.core.link

import dev.samuelba.temoto.core.link.wire.Frame
import dev.samuelba.temoto.core.link.wire.FrameReader
import dev.samuelba.temoto.core.link.wire.FromDesktop
import dev.samuelba.temoto.core.link.wire.FromPhone
import dev.samuelba.temoto.core.link.wire.PROTOCOL_VERSION
import dev.samuelba.temoto.core.link.wire.WireJson
import dev.samuelba.temoto.core.link.wire.writeMessage
import dev.samuelba.temoto.core.model.Address
import org.junit.rules.TemporaryFolder
import java.io.DataOutputStream
import java.io.File
import java.security.KeyStore
import java.security.cert.X509Certificate
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import javax.net.ssl.KeyManagerFactory
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLServerSocket
import javax.net.ssl.SSLSocket
import javax.net.ssl.X509TrustManager
import kotlin.concurrent.thread

private val PASSWORD = CharArray(0)

/** A new certificate, made by the JDK's own tool. */
internal fun TemporaryFolder.identity(name: String): KeyStore {
    val file = File(root, "$name-${System.nanoTime()}.p12")
    val keytool = File(System.getProperty("java.home"), "bin/keytool").path
    val made = ProcessBuilder(
        keytool, "-genkeypair", "-alias", "own", "-keyalg", "EC", "-groupname", "secp256r1", "-dname", "CN=$name",
        "-keystore", file.path, "-storetype", "PKCS12", "-storepass", "123456",
    ).redirectErrorStream(true).start()
    check(made.waitFor() == 0) { made.inputStream.reader().readText() }
    val stored = KeyStore.getInstance("PKCS12").apply { file.inputStream().use { load(it, "123456".toCharArray()) } }
    // As in Android's keystore, the key needs no password.
    return KeyStore.getInstance("PKCS12").apply {
        load(null, PASSWORD)
        setKeyEntry("own", stored.getKey("own", "123456".toCharArray()), PASSWORD, stored.getCertificateChain("own"))
    }
}

internal fun KeyStore.fingerprint() = (getCertificate("own") as X509Certificate).fingerprint()

internal class TestCard(private val identity: KeyStore) : PhoneCard {
    var isForgotten = false
        private set

    override fun forget() {
        isForgotten = true
    }

    override fun identity() = identity
    override fun fingerprint() = identity.fingerprint()
    override fun hello() = FromPhone.Hello(PROTOCOL_VERSION, "0", "Test", 400, 800)
}

/** Listens on this computer and answers one phone after the other as [talk] says. */
internal class FakeDesktop(identity: KeyStore, private val talk: Peer.() -> Unit) : AutoCloseable {

    val fingerprint = identity.fingerprint()
    private val server: SSLServerSocket
    val address get() = Address("127.0.0.1", server.localPort)

    init {
        val keys = KeyManagerFactory.getInstance(KeyManagerFactory.getDefaultAlgorithm()).apply { init(identity, PASSWORD) }
        val context = SSLContext.getInstance("TLSv1.3").apply { init(keys.keyManagers, arrayOf(Anyone), null) }
        server = context.serverSocketFactory.createServerSocket(0) as SSLServerSocket
        server.needClientAuth = true
        thread(isDaemon = true) {
            while (!server.isClosed) {
                val socket = runCatching { server.accept() }.getOrNull() ?: return@thread
                thread(isDaemon = true) { runCatching { Peer(socket as SSLSocket).use { it.talk() } } }
            }
        }
    }

    override fun close() = server.close()

    private object Anyone : X509TrustManager {
        override fun checkClientTrusted(chain: Array<out X509Certificate>?, authType: String?) = Unit
        override fun checkServerTrusted(chain: Array<out X509Certificate>?, authType: String?) = Unit
        override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()
    }
}

/** The desktop's end of one connection. */
internal class Peer(private val socket: SSLSocket) : AutoCloseable by socket {

    private val frames = FrameReader(socket.inputStream)
    val phone by lazy { (socket.session.peerCertificates.first() as X509Certificate).fingerprint() }

    fun say(message: FromDesktop) =
        socket.outputStream.writeMessage(WireJson.encodeToString(FromDesktop.serializer(), message).toByteArray())

    fun show(id: String, png: ByteArray) = DataOutputStream(socket.outputStream).run {
        writeInt(1 + 16 + png.size)
        writeByte(2)
        write(id.fromHex())
        write(png)
        flush()
    }

    fun hear(): FromPhone {
        while (true) {
            val message = hearAnything()
            if (message != FromPhone.Alive) return message
        }
    }

    fun hearAnything(): FromPhone {
        val json = (frames.read() as Frame.Message).json.decodeToString()
        return WireJson.decodeFromString(FromPhone.serializer(), json)
    }

    fun welcome() = say(FromDesktop.Welcome(PROTOCOL_VERSION, "0", "desk"))
}

/** Passes on what happened in the thread of a [Peer]. */
internal class Heard<T : Any> {
    private val all = LinkedBlockingQueue<T>()
    fun add(one: T) = all.put(one)
    fun next(): T = checkNotNull(all.poll(10, TimeUnit.SECONDS)) { "nothing was heard in time" }
    fun isEmpty() = all.isEmpty()
}
