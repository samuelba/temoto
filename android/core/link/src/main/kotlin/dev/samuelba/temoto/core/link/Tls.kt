package dev.samuelba.temoto.core.link

import android.annotation.SuppressLint
import java.net.Socket
import java.security.KeyStore
import java.security.MessageDigest
import java.security.cert.CertificateException
import java.security.cert.X509Certificate
import javax.net.ssl.KeyManagerFactory
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLSocket
import javax.net.ssl.X509TrustManager

/** SHA-256 of a certificate as lowercase hexadecimal, by which a paired desktop is known. */
internal fun X509Certificate.fingerprint(): String =
    MessageDigest.getInstance("SHA-256").digest(encoded).joinToString("") { "%02x".format(it) }

/**
 * Accepts the one desktop with this fingerprint, or any when there is none yet; the caller must then
 * confirm the desktop before trusting the connection.
 */
@SuppressLint("CustomX509TrustManager")
internal class DesktopTrust(private val expected: String?) : X509TrustManager {

    override fun checkServerTrusted(chain: Array<out X509Certificate>?, authType: String?) {
        val shown = chain?.firstOrNull()?.fingerprint() ?: throw CertificateException("no certificate was shown")
        if (expected != null && shown != expected) throw CertificateException("this is another desktop")
    }

    override fun checkClientTrusted(chain: Array<out X509Certificate>?, authType: String?) =
        throw CertificateException("the phone is never the server")

    override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()
}

/** Starts TLS 1.3 on [socket], showing the certificate in [identity]. */
internal fun startTls(socket: Socket, identity: KeyStore, desktop: String?): SSLSocket {
    val keys = KeyManagerFactory.getInstance(KeyManagerFactory.getDefaultAlgorithm())
        .apply { init(identity, null) }
    val context = SSLContext.getInstance("TLSv1.3")
        .apply { init(keys.keyManagers, arrayOf(DesktopTrust(desktop)), null) }
    val tls = context.socketFactory.createSocket(socket, "temoto", 0, true) as SSLSocket
    try {
        tls.useClientMode = true
        tls.enabledProtocols = arrayOf("TLSv1.3")
        tls.startHandshake()
    } catch (e: Exception) {
        runCatching { tls.close() }
        throw e
    }
    return tls
}
