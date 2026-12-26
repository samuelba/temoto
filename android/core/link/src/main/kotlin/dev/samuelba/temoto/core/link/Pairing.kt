package dev.samuelba.temoto.core.link

import java.net.URI
import java.security.MessageDigest

/** The desktop's side of this is in `crates/temoto-link/src/pairing.rs`, which also says why it is safe. */
internal object Pairing {

    /** What the phone sends before it learns the desktop's nonce. */
    fun commitment(phone: String, desktop: String, phoneNonce: String): String =
        hash("temoto pairing commitment 1", phone, desktop, phoneNonce).toHex()

    /** The six digits both screens show. */
    fun digits(phone: String, desktop: String, phoneNonce: String, desktopNonce: String): String =
        hash("temoto pairing digits 1", phone, desktop, phoneNonce, desktopNonce)
            .take(8)
            .fold(0UL) { number, byte -> number shl 8 or byte.toUByte().toULong() }
            .rem(1_000_000UL)
            .toString()
            .padStart(6, '0')

    private fun hash(purpose: String, vararg parts: String): ByteArray =
        MessageDigest.getInstance("SHA-256").run {
            update(purpose.toByteArray())
            parts.forEach { update(it.fromHex()) }
            digest()
        }
}

/** What the QR code on the desktop's screen says. Not a data class, so that the secret is never printed. */
internal class Offer(val desktop: String, val secret: String, val port: Int, val addresses: List<String>) {

    companion object {
        private const val VERSION = "1"

        /** Reads a scanned code, or returns null when it is not one of Temoto's. */
        fun parse(text: String): Offer? {
            val uri = runCatching { URI(text) }.getOrNull() ?: return null
            if (uri.scheme != "temoto" || uri.host != "pair") return null
            val fields = uri.rawQuery.orEmpty().split('&')
                .map { it.substringBefore('=') to it.substringAfter('=', "") }
                .groupBy({ it.first }, { it.second })
            fun field(name: String) = fields[name]?.singleOrNull()
            if (field("v") != VERSION) return null
            return Offer(
                desktop = field("desktop")?.takeIf { it.isHex(bytes = 32) } ?: return null,
                secret = field("secret")?.takeIf { it.isHex(bytes = 16) } ?: return null,
                port = field("port")?.toIntOrNull()?.takeIf { it in 1..65_535 } ?: return null,
                addresses = fields["at"].orEmpty().filter(::isAddress),
            )
        }

        /** Only numbers, so that a forged code cannot make the phone look up a name. */
        private fun isAddress(text: String) = IPV4.matches(text) || IPV6.matches(text)

        private const val OCTET = """(25[0-5]|2[0-4]\d|1?\d?\d)"""
        private val IPV4 = Regex("""$OCTET(\.$OCTET){3}""")
        private val IPV6 = Regex("""[0-9a-fA-F:.]*:[0-9a-fA-F:.]*""")
    }
}
