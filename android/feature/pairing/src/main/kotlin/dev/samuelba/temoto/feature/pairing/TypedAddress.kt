package dev.samuelba.temoto.feature.pairing

import dev.samuelba.temoto.core.model.Address

private const val USUAL_PORT = 47810
private const val IPV6 = """[0-9A-Fa-f:.]*:[0-9A-Fa-f:.]*:[0-9A-Fa-f:.]*(?:%\w+)?"""
private val BARE_IPV6 = Regex(IPV6)
private val WITH_PORT = Regex("""(?:\[($IPV6)]|([A-Za-z0-9.-]+))(?::(\d{1,5}))?""")

/** Reads what a user typed: `host`, `host:port`, or an IPv6 address, in brackets if a port follows. */
internal fun typedAddress(text: String): Address? {
    val typed = text.trim()
    if (BARE_IPV6.matches(typed)) return Address(typed, USUAL_PORT)
    val (ipv6, host, port) = WITH_PORT.matchEntire(typed)?.destructured ?: return null
    return Address(ipv6.ifEmpty { host }, port.ifEmpty { "$USUAL_PORT" }.toInt()).takeIf { it.port in 1..65_535 }
}
